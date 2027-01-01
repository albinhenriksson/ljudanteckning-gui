use anyhow::{Context, Result};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::events::{JobEvent, JobId, JobStage, JobStatus};
use crossbeam_channel::Sender;
use ljudanteckning_core::{JobPlan, MediaTarget};

/// How often a running job is checked for exit and cancellation.
const POLL: Duration = Duration::from_millis(50);
/// How long a canceled job gets to exit before it is killed.
const GRACE: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub struct JobHandle {
    pub id: JobId,
    cancel: Arc<AtomicBool>,
}

impl JobHandle {
    /// Ask the job to stop. `JobStatus::Canceled` is sent once the process is gone.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug)]
pub struct Runner {
    next_id: u64,
    program: PathBuf,
}

impl Default for Runner {
    fn default() -> Self {
        Self::new()
    }
}

impl Runner {
    pub fn new() -> Self {
        Self::with_program("ljudanteckning")
    }

    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self { next_id: 1, program: program.into() }
    }

    pub fn spawn_job(&mut self, plan: JobPlan, tx: Sender<JobEvent>) -> Result<JobHandle> {
        let id = JobId(self.next_id);
        self.next_id += 1;

        tx.send(JobEvent::Status { id, status: JobStatus::Queued }).ok();

        let mut cmd = Command::new(&self.program);
        cmd.arg("run").arg("--nocli");

        if let Some(cfg) = plan.config_path.as_ref() {
            cmd.arg("--config").arg(cfg);
        }

        if let Some(gpus) = plan.gpus.to_cli_arg() {
            cmd.arg("--gpus").arg(gpus);
        }

        if let Some(jobs) = plan.jobs {
            cmd.arg("--jobs").arg(jobs.to_string());
        }

        if let Some(lang) = plan.language.as_ref() {
            cmd.arg("--language").arg(lang);
        }

        if plan.retranscribe {
            cmd.arg("--retranscribe");
        }

        match &plan.target {
            MediaTarget::File(p) | MediaTarget::Dir(p) => {
                cmd.arg(p);
            }
        }

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        // The command starts ffmpeg and one worker per GPU. Its own process group lets
        // us stop all of them, not just the parent.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);

        let mut child =
            cmd.spawn().with_context(|| format!("could not start `{}`", self.program.display()))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_seen = cancel.clone();

        tx.send(JobEvent::Status { id, status: JobStatus::Running }).ok();

        let tx_out = tx.clone();
        if let Some(out) = stdout {
            thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(stage) = stage_from_line(&line) {
                        let _ = tx_out.send(JobEvent::Stage { id, stage });
                    }
                    let _ = tx_out.send(JobEvent::Log { id, line });
                }
            });
        }
        let tx_err = tx.clone();
        if let Some(err) = stderr {
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_err.send(JobEvent::Log { id, line: format!("[stderr] {line}") });
                }
            });
        }

        thread::spawn(move || {
            let status = match wait_or_cancel(&mut child, &cancel_seen) {
                Ok(None) => JobStatus::Canceled,
                Ok(Some(exit)) if exit.success() => JobStatus::Done,
                Ok(Some(exit)) => {
                    let message = format!("process exited with: {exit}");
                    let _ = tx.send(JobEvent::Error { id, message });
                    JobStatus::Failed
                }
                Err(e) => {
                    let message = format!("wait failed: {e}");
                    let _ = tx.send(JobEvent::Error { id, message });
                    JobStatus::Failed
                }
            };
            let _ = tx.send(JobEvent::Status { id, status });
        });

        Ok(JobHandle { id, cancel })
    }
}

/// Wait for the process. Returns `None` if it was canceled.
fn wait_or_cancel(
    child: &mut Child,
    cancel: &AtomicBool,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    loop {
        if let Some(exit) = child.try_wait()? {
            return Ok(Some(exit));
        }
        if cancel.load(Ordering::Relaxed) {
            stop(child)?;
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

#[cfg(unix)]
fn stop(child: &mut Child) -> std::io::Result<()> {
    let group = child.id() as libc::pid_t;
    // SAFETY: killpg and waitid only touch the values passed to them. The group is ours, created
    // in `spawn_job`, and its leader isn't reaped until the end, so the id can't be reused.
    unsafe { libc::killpg(group, libc::SIGTERM) };
    let deadline = Instant::now() + GRACE;
    while !has_exited(group) && Instant::now() < deadline {
        thread::sleep(POLL);
    }
    unsafe { libc::killpg(group, libc::SIGKILL) };
    child.wait()?;
    Ok(())
}

/// Has the process exited? Leaves it unreaped.
#[cfg(unix)]
fn has_exited(pid: libc::pid_t) -> bool {
    let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, flags) != 0 || info.si_pid() != 0
    }
}

#[cfg(not(unix))]
fn stop(child: &mut Child) -> std::io::Result<()> {
    child.kill()?;
    child.wait()?;
    Ok(())
}

/// The command logs what it is doing. Translate that to a stage.
fn stage_from_line(line: &str) -> Option<JobStage> {
    if line.contains("Chunking stage:") {
        Some(JobStage::Chunking)
    } else if line.contains("Chunks queued for transcription:") {
        Some(JobStage::Transcribing)
    } else if line.contains("Transcription stage:") {
        Some(JobStage::Exporting)
    } else {
        None
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crossbeam_channel::{unbounded, Receiver};
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in for the real command.
    fn script(name: &str, body: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ljudanteckning-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ljudanteckning");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn final_status(rx: &Receiver<JobEvent>) -> JobStatus {
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).expect("no final status") {
                JobEvent::Status { status: JobStatus::Queued | JobStatus::Running, .. } => {}
                JobEvent::Status { status, .. } => return status,
                _ => {}
            }
        }
    }

    fn alive(pid: i32) -> bool {
        // A zombie still has a /proc entry, so look at the state.
        fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'))
    }

    #[test]
    fn reports_success_and_failure() {
        for (name, code, expected) in [("ok", 0, JobStatus::Done), ("bad", 2, JobStatus::Failed)] {
            let (tx, rx) = unbounded();
            let mut runner = Runner::with_program(script(name, &format!("exit {code}")));
            runner.spawn_job(JobPlan::default(), tx).unwrap();
            assert_eq!(final_status(&rx), expected);
        }
    }

    #[test]
    fn cancel_stops_the_command_and_its_workers() {
        let program = script("cancel", "sleep 60 &\necho worker $!\nwait");
        let (tx, rx) = unbounded();
        let job = Runner::with_program(program).spawn_job(JobPlan::default(), tx).unwrap();

        let worker: i32 = loop {
            if let JobEvent::Log { line, .. } = rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                if let Some(pid) = line.strip_prefix("worker ") {
                    break pid.parse().unwrap();
                }
            }
        };
        assert!(alive(worker));

        job.cancel();
        assert_eq!(final_status(&rx), JobStatus::Canceled);
        thread::sleep(Duration::from_millis(200));
        assert!(!alive(worker), "the worker outlived the job");
    }

    #[test]
    fn cancel_kills_a_command_that_ignores_sigterm() {
        let program = script("stubborn", "trap '' TERM\necho ready\nwhile :; do sleep 1; done");
        let (tx, rx) = unbounded();
        let job = Runner::with_program(program).spawn_job(JobPlan::default(), tx).unwrap();
        while !matches!(rx.recv_timeout(Duration::from_secs(10)).unwrap(),
            JobEvent::Log { line, .. } if line == "ready")
        {}

        job.cancel();
        assert_eq!(final_status(&rx), JobStatus::Canceled);
    }

    #[test]
    fn reads_the_stage_from_the_log() {
        let line = |s: &str| stage_from_line(&format!("[16:45:40] INFO     {s}"));
        assert_eq!(line("Chunking stage: 600s chunks @ 16000 Hz, 1 ch"), Some(JobStage::Chunking));
        assert_eq!(line("Chunks queued for transcription: 55"), Some(JobStage::Transcribing));
        assert_eq!(line("Transcription stage: OK"), Some(JobStage::Exporting));
        assert_eq!(line("Model: medium"), None);
    }
}
