use anyhow::{Context, Result};
use ini::Ini;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum SettingsSource {
    None,
    File(PathBuf),
}

#[derive(Debug, Clone)]
pub struct IniSettings {
    pub source: SettingsSource,

    pub root: PathBuf,
    pub verbosity: u8,

    pub exclude: Vec<String>,
    pub workdir_name: String,

    pub chunk_seconds: u32,
    pub sample_rate: u32,
    pub channels: u8,

    pub model: String,
    pub device: String,
    pub compute_type: Option<String>,
    pub language: Option<String>,
    pub vad: bool,
    pub beam_size: u32,

    pub gpus: Option<Vec<u32>>,
    pub jobs: u32,

    pub write_srt: bool,
    pub write_vtt: bool,
    pub write_json: bool,
    pub write_txt: bool,
    pub cleanup: String,
}

impl Default for IniSettings {
    fn default() -> Self {
        Self {
            source: SettingsSource::None,
            root: PathBuf::from("."),
            verbosity: 1,
            exclude: vec![],
            workdir_name: ".ljudanteckning".to_string(),
            chunk_seconds: 600,
            sample_rate: 16000,
            channels: 1,
            model: "medium".to_string(),
            device: "cuda".to_string(),
            compute_type: None,
            language: None,
            vad: true,
            beam_size: 5,
            gpus: None,
            jobs: 0,
            write_srt: true,
            write_vtt: true,
            write_json: true,
            write_txt: true,
            cleanup: "json".to_string(),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct IniSettingsBuilder {
    ini_path: Option<PathBuf>,
}

impl IniSettingsBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_ini(mut self, path: impl Into<PathBuf>) -> Self {
        self.ini_path = Some(path.into());
        self
    }

    pub fn load(self) -> Result<IniSettings> {
        let Some(path) = self.ini_path else {
            return Ok(IniSettings::default());
        };

        IniSettings::from_path(&path)
    }
}

impl IniSettings {
    pub fn from_path(path: &Path) -> Result<Self> {
        let ini = Ini::load_from_file(path)
            .with_context(|| format!("reading INI: {}", path.display()))?;
        let mut s = IniSettings::default();
        s.source = SettingsSource::File(path.to_path_buf());

        let get = |section: &str, key: &str| -> Option<String> {
            ini.section(Some(section)).and_then(|sec| sec.get(key)).map(|x| x.to_string())
        };

        if let Some(v) = get("ljudanteckning", "verbosity").and_then(|x| x.parse::<u8>().ok()) {
            s.verbosity = v;
        }
        if let Some(v) = get("ljudanteckning", "root") {
            s.root = PathBuf::from(v);
        }
        if let Some(v) = get("ljudanteckning", "exclude") {
            s.exclude = v
                .split(',')
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())
                .collect();
        }

        if let Some(v) = get("temp", "workdir_name") {
            s.workdir_name = v;
        }

        if let Some(v) = get("ffmpeg", "chunk_seconds").and_then(|x| x.parse().ok()) {
            s.chunk_seconds = v;
        }
        if let Some(v) = get("ffmpeg", "sample_rate").and_then(|x| x.parse().ok()) {
            s.sample_rate = v;
        }
        if let Some(v) = get("ffmpeg", "channels").and_then(|x| x.parse().ok()) {
            s.channels = v;
        }

        if let Some(v) = get("whisper", "model") {
            s.model = v;
        }
        if let Some(v) = get("whisper", "device") {
            s.device = v;
        }
        s.compute_type = get("whisper", "compute_type").filter(|x| !x.trim().is_empty());
        s.language = get("whisper", "language").filter(|x| !x.trim().is_empty());
        if let Some(v) = get("whisper", "vad").and_then(|x| x.parse().ok()) {
            s.vad = v;
        }
        if let Some(v) = get("whisper", "beam_size").and_then(|x| x.parse().ok()) {
            s.beam_size = v;
        }

        if let Some(v) = get("gpu", "gpus") {
            let ids: Vec<u32> = v
                .split(',')
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
                .filter_map(|x| x.parse::<u32>().ok())
                .collect();
            if !ids.is_empty() {
                s.gpus = Some(ids);
            }
        }
        if let Some(v) = get("gpu", "jobs").and_then(|x| x.parse().ok()) {
            s.jobs = v;
        }

        for (k, field) in [
            ("write_srt", &mut s.write_srt),
            ("write_vtt", &mut s.write_vtt),
            ("write_json", &mut s.write_json),
            ("write_txt", &mut s.write_txt),
        ] {
            if let Some(v) = get("output", k).and_then(|x| x.parse().ok()) {
                *field = v;
            }
        }
        if let Some(v) = get("output", "cleanup") {
            s.cleanup = v;
        }

        Ok(s)
    }

    pub fn write_default(path: &Path) -> Result<()> {
        let s = IniSettings::default();
        let mut ini = Ini::new();

        ini.with_section(Some("ljudanteckning"))
            .set("verbosity", s.verbosity.to_string())
            .set("root", s.root.display().to_string())
            .set("exclude", s.exclude.join(","));

        ini.with_section(Some("temp")).set("workdir_name", s.workdir_name);

        ini.with_section(Some("ffmpeg"))
            .set("chunk_seconds", s.chunk_seconds.to_string())
            .set("sample_rate", s.sample_rate.to_string())
            .set("channels", s.channels.to_string());

        ini.with_section(Some("whisper"))
            .set("model", s.model)
            .set("device", s.device)
            .set("compute_type", s.compute_type.unwrap_or_default())
            .set("language", s.language.unwrap_or_default())
            .set("vad", s.vad.to_string())
            .set("beam_size", s.beam_size.to_string());

        ini.with_section(Some("gpu"))
            .set(
                "gpus",
                s.gpus
                    .unwrap_or_default()
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
            )
            .set("jobs", s.jobs.to_string());

        ini.with_section(Some("output"))
            .set("write_srt", s.write_srt.to_string())
            .set("write_vtt", s.write_vtt.to_string())
            .set("write_json", s.write_json.to_string())
            .set("write_txt", s.write_txt.to_string())
            .set("cleanup", s.cleanup);

        ini.write_to_file(path).with_context(|| format!("writing INI: {}", path.display()))?;
        Ok(())
    }
}
