use anyhow::{Context, Result};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::events::{JobEvent, JobId, JobStatus};
use crossbeam_channel::Sender;
use ljudanteckning_core::{JobPlan, MediaTarget};

#[derive(Debug)]
pub struct JobHandle {
    pub id: JobId,
    child: Arc<Mutex<Option<Child>>>,
}

impl JobHandle {
    pub fn cancel(&self) -> Result<()> {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Runner {
    next_id: u64,
}

impl Runner {
    pub fn new() -> Self {
        Self { next_id: 1 }
    }

    pub fn spawn_job(&mut self, plan: JobPlan, tx: Sender<JobEvent>) -> Result<JobHandle> {
        let id = JobId(self.next_id);
        self.next_id += 1;

        tx.send(JobEvent::Status { id, status: JobStatus::Queued }).ok();

        let mut cmd = Command::new("ljudanteckning");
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

        let mut child = cmd.spawn().context("spawning `ljudanteckning`")?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let child_arc: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(Some(child)));
        let child_arc_for_join = child_arc.clone();

        tx.send(JobEvent::Status { id, status: JobStatus::Running }).ok();

        let tx_out = tx.clone();
        if let Some(out) = stdout {
            thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().flatten() {
                    let _ = tx_out.send(JobEvent::Log { id, line });
                }
            });
        }
        let tx_err = tx.clone();
        if let Some(err) = stderr {
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().flatten() {
                    let _ = tx_err.send(JobEvent::Log { id, line: format!("[stderr] {line}") });
                }
            });
        }

        thread::spawn(move || {
            let mut status = JobStatus::Failed;
            if let Some(mut child) = child_arc_for_join.lock().unwrap().take() {
                match child.wait() {
                    Ok(exit) if exit.success() => status = JobStatus::Done,

                    Ok(exit) => {
                        let _ = tx.send(JobEvent::Error {
                            id,
                            message: format!("process exited with: {exit}"),
                        });
                    }
                    Err(e) => {
                        let _ =
                            tx.send(JobEvent::Error { id, message: format!("wait failed: {e}") });
                    }
                }
            } else {
                status = JobStatus::Canceled;
            }

            let _ = tx.send(JobEvent::Status { id, status });
        });

        Ok(JobHandle { id, child: child_arc })
    }
}
