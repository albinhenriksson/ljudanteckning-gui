use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum MediaTarget {
    File(PathBuf),
    Dir(PathBuf),
}

impl MediaTarget {
    pub fn as_path(&self) -> &Path {
        match self {
            Self::File(p) | Self::Dir(p) => p.as_path(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub exclude_globs: Vec<String>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self { exclude_globs: vec![] }
    }
}

#[derive(Debug, Clone)]
pub enum GpuSelection {
    Auto,
    Explicit(Vec<u32>),
}

impl GpuSelection {
    pub fn to_cli_arg(&self) -> Option<String> {
        match self {
            Self::Auto => None,
            Self::Explicit(ids) if ids.is_empty() => None,
            Self::Explicit(ids) => {
                Some(ids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct JobPlan {
    pub target: MediaTarget,
    pub config_path: Option<PathBuf>,
    pub gpus: GpuSelection,
    pub jobs: Option<u32>,
    pub language: Option<String>,
    pub retranscribe: bool,
}

impl Default for JobPlan {
    fn default() -> Self {
        Self {
            target: MediaTarget::Dir(PathBuf::from(".")),
            config_path: None,
            gpus: GpuSelection::Auto,
            jobs: None,
            language: None,
            retranscribe: false,
        }
    }
}
