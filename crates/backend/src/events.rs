use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(pub u64);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFile {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Failed,
    Canceled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStage {
    Discovering,
    Chunking,
    Transcribing,
    Exporting,
}

impl JobStage {
    pub fn label(self) -> &'static str {
        match self {
            JobStage::Discovering => "Discovering",
            JobStage::Chunking => "Chunking",
            JobStage::Transcribing => "Transcribing",
            JobStage::Exporting => "Exporting",
        }
    }
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s: &str = match self {
            JobStatus::Queued => "Queued",
            JobStatus::Running => "Running",
            JobStatus::Done => "Done",
            JobStatus::Failed => "Failed",
            JobStatus::Canceled => "Canceled",
        };
        f.write_str(s)
    }
}

impl std::fmt::Display for JobStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobEvent {
    Status { id: JobId, status: JobStatus },
    Stage { id: JobId, stage: JobStage }, // <- add this
    Log { id: JobId, line: String },
    Progress { id: JobId, current: u64, total: Option<u64> },
    Error { id: JobId, message: String },
}
