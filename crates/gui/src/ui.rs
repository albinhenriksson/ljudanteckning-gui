use crossbeam_channel::{Receiver, Sender};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use ljudanteckning_backend::events::JobStage;
use ljudanteckning_backend::{discover_media_files, JobEvent, JobHandle, JobId, JobStatus, Runner};

use egui::RichText;
use ljudanteckning_core::{GpuSelection, JobPlan, MediaTarget};

use crate::telemetry;

#[derive(Debug, Clone)]
struct UiJob {
    file: PathBuf,
    status: JobStatus,
    stage: Option<JobStage>,
    last_error: Option<String>,
}

pub struct App {
    runner: Runner,
    tx: Sender<JobEvent>,
    rx: Receiver<JobEvent>,
    running: Option<JobHandle>,

    queue: VecDeque<PathBuf>,
    jobs: HashMap<JobId, UiJob>,
    log: VecDeque<String>,

    gpus_text: String,
    jobs_count: Option<u32>,
    language: String,
    retranscribe: bool,

    exclude_globs: String,
    last_pick_dir: Option<PathBuf>,

    last_gpu_poll: f64,
    gpus: Vec<telemetry::GpuRow>,
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        Self {
            runner: Runner::new(),
            tx,
            rx,
            running: None,
            queue: VecDeque::new(),
            jobs: HashMap::new(),
            log: VecDeque::new(),
            gpus_text: "0".to_string(),
            jobs_count: Some(1),
            language: "".to_string(),
            retranscribe: false,
            exclude_globs: "*.srt,*.vtt,*.ass,*.ssa,*.txt,*.nfo,*.jpg,*.png,*.gif".to_string(),
            last_pick_dir: None,
            last_gpu_poll: 0.0,
            gpus: vec![],
        }
    }

    fn push_log(&mut self, line: impl Into<String>) {
        self.log.push_back(line.into());
        while self.log.len() > 2000 {
            self.log.pop_front();
        }
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                JobEvent::Status { id, status } => {
                    let ended =
                        matches!(status, JobStatus::Done | JobStatus::Failed | JobStatus::Canceled);
                    if let Some(j) = self.jobs.get_mut(&id) {
                        j.status = status;
                        if ended {
                            j.stage = None;
                        }
                    }
                    self.push_log(format!("[job {id:?}] status -> {status:?}"));
                    if ended {
                        self.running = None;
                    }
                }
                JobEvent::Stage { id, stage } => {
                    if let Some(job) = self.jobs.get_mut(&id) {
                        job.stage = Some(stage);
                    }
                    self.push_log(format!("[job {id:?}] stage -> {stage}"));
                }
                JobEvent::Log { id, line } => {
                    self.push_log(format!("[job {id:?}] {line}"));
                }
                JobEvent::Progress { id, current, total } => {
                    self.push_log(format!(
                        "[job {id:?}] progress {current}/{}",
                        total.map(|t| t.to_string()).unwrap_or("?".into())
                    ));
                }
                JobEvent::Error { id, message } => {
                    if let Some(j) = self.jobs.get_mut(&id) {
                        j.last_error = Some(message.clone());
                    }
                    self.push_log(format!("[job {id:?}] ERROR: {message}"));
                }
            }
        }
    }

    fn parse_gpu_selection(&self) -> GpuSelection {
        let s = self.gpus_text.trim();
        if s.is_empty() {
            return GpuSelection::Auto;
        }
        let ids: Vec<u32> = s
            .split(',')
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .filter_map(|x| x.parse::<u32>().ok())
            .collect();
        if ids.is_empty() {
            GpuSelection::Auto
        } else {
            GpuSelection::Explicit(ids)
        }
    }

    fn start_next_if_idle(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(next) = self.queue.pop_front() else { return };

        let plan = JobPlan {
            target: MediaTarget::File(next.clone()),
            config_path: None,
            gpus: self.parse_gpu_selection(),
            jobs: self.jobs_count,
            language: if self.language.trim().is_empty() {
                None
            } else {
                Some(self.language.trim().to_string())
            },
            retranscribe: self.retranscribe,
        };

        match self.runner.spawn_job(plan, self.tx.clone()) {
            Ok(handle) => {
                self.jobs.insert(
                    handle.id,
                    UiJob {
                        file: next,
                        status: JobStatus::Running,
                        stage: Some(JobStage::Discovering),
                        last_error: None,
                    },
                );
                self.running = Some(handle);
            }
            Err(e) => self.push_log(format!("Failed to spawn job: {e:#}")),
        }
    }

    fn cancel_running(&mut self) {
        // `running` is cleared when the process is gone, so the next job waits for that.
        if let Some(h) = &self.running {
            h.cancel();
            self.push_log("Canceling the running job...");
        }
    }

    fn add_files(&mut self, files: Vec<PathBuf>) {
        for f in files {
            self.queue.push_back(f);
        }
        self.push_log(format!("Queued {} file(s).", self.queue.len()));
    }

    fn discover_from_dir(&mut self, dir: &Path) {
        let exclude = self
            .exclude_globs
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>();

        match discover_media_files(dir, &exclude) {
            Ok(r) => {
                self.push_log(format!(
                    "Discovery: {} file(s), {} skipped.",
                    r.files.len(),
                    r.skipped
                ));
                self.add_files(r.files.into_iter().map(|m| m.path).collect());
            }
            Err(e) => self.push_log(format!("Discovery failed: {e:#}")),
        }
    }

    fn poll_gpus(&mut self, now_sec: f64) {
        if now_sec - self.last_gpu_poll < 0.5 {
            return;
        }
        self.last_gpu_poll = now_sec;
        if let Ok(rows) = telemetry::read_gpus() {
            self.gpus = rows;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.start_next_if_idle();
        self.poll_gpus(ctx.input(|i| i.time));

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new("ljudanteckning").strong());
                ui.label(RichText::new("Queue + run the Python CLI").weak());
            });
        });

        egui::SidePanel::left("left").resizable(true).show(ctx, |ui| {
            ui.heading("Queue");
            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("Add files…").clicked() {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        self.add_files(files);
                    }
                }
                if ui.button("Add folder…").clicked() {
                    let mut dlg = rfd::FileDialog::new();
                    if let Some(dir) = self.last_pick_dir.as_ref() {
                        dlg = dlg.set_directory(dir);
                    }
                    if let Some(dir) = dlg.pick_folder() {
                        self.last_pick_dir = Some(dir.clone());
                        self.discover_from_dir(&dir);
                    }
                }
            });

            ui.add_space(8.0);
            ui.label("Exclude globs (comma-separated):");
            ui.add(
                egui::TextEdit::singleline(&mut self.exclude_globs).hint_text("*.srt,*.vtt,..."),
            );

            ui.add_space(8.0);
            ui.separator();
            ui.heading("Run settings");

            ui.label("GPUs (comma-separated, empty=auto):");
            ui.add(egui::TextEdit::singleline(&mut self.gpus_text).hint_text("0,1,2"));

            ui.label("Workers/jobs:");
            ui.horizontal(|ui| {
                let mut tmp = self.jobs_count.unwrap_or(1) as i32;
                if ui.add(egui::DragValue::new(&mut tmp).clamp_range(1..=128)).changed() {
                    self.jobs_count = Some(tmp.max(1) as u32);
                }
                if ui.button("auto").clicked() {
                    self.jobs_count = None;
                }
            });

            ui.label("Language (optional, e.g. en, sv):");
            ui.add(egui::TextEdit::singleline(&mut self.language).hint_text("auto"));

            ui.checkbox(&mut self.retranscribe, "Retranscribe even if outputs exist");

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.cancel_running();
                }
                ui.label(format!("Queued: {}", self.queue.len()));
            });

            ui.add_space(8.0);
            ui.separator();
            ui.heading("GPU telemetry");
            #[cfg(not(feature = "nvml"))]
            {
                ui.label("Build with --features nvml to enable telemetry.");
            }
            #[cfg(feature = "nvml")]
            {
                for g in &self.gpus {
                    ui.group(|ui| {
                        ui.label(format!("#{}  {}", g.index, g.name));
                        ui.label(format!(
                            "util: {}%  vram: {}/{} MB  temp: {}°C  power: {}/{} W",
                            g.util.map(|x| x.to_string()).unwrap_or("?".into()),
                            g.mem_used_mb.map(|x| x.to_string()).unwrap_or("?".into()),
                            g.mem_total_mb.map(|x| x.to_string()).unwrap_or("?".into()),
                            g.temp_c.map(|x| x.to_string()).unwrap_or("?".into()),
                            g.power_w.map(|x| x.to_string()).unwrap_or("?".into()),
                            g.power_limit_w.map(|x| x.to_string()).unwrap_or("?".into()),
                        ));
                    });
                }
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Jobs");
            ui.separator();

            egui::ScrollArea::vertical().id_source("jobs_scroll").max_height(220.0).show(
                ui,
                |ui| {
                    for (id, j) in self.jobs.iter() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{id:?}"));
                            ui.label(j.status.to_string());
                            ui.add_space(8.0);
                            ui.label(j.file.display().to_string());
                            if let Some(stage) = j.stage {
                                ui.label(format!("({stage})"));
                            }
                        });
                        if let Some(err) = &j.last_error {
                            ui.colored_label(egui::Color32::RED, err);
                        }
                        ui.separator();
                    }
                },
            );

            ui.add_space(8.0);
            ui.heading("Log");
            ui.separator();

            egui::ScrollArea::vertical()
                .id_source("log_scroll")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.monospace(line);
                    }
                });
        });

        ctx.request_repaint();
    }
}
