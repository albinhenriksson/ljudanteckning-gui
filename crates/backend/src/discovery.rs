use anyhow::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::events::MediaFile;

#[derive(Debug, Clone)]
pub struct DiscoverResult {
    pub files: Vec<MediaFile>,
    pub skipped: u64,
}

fn build_exclude_globs(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for pat in patterns {
        if let Ok(g) = Glob::new(pat) {
            b.add(g);
        }
    }
    Ok(b.build()?)
}

fn looks_like_media(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|x| x.to_str()) else { return false };
    let ext = ext.to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "wav"
            | "mp3"
            | "m4a"
            | "m4b"
            | "aac"
            | "flac"
            | "ogg"
            | "opus"
            | "wma"
            | "aiff"
            | "aif"
            | "alac"
            | "ape"
            | "wv"
            | "tta"
            | "mkv"
            | "mp4"
            | "m4v"
            | "mov"
            | "avi"
            | "webm"
            | "ts"
            | "m2ts"
            | "mts"
            | "wmv"
            | "flv"
            | "mpeg"
            | "mpg"
            | "3gp"
            | "ogv"
            | "vob"
            | "mxf"
            | "rm"
            | "rmvb"
            | "asf"
    )
}

pub fn discover_media_files(root: &Path, exclude_globs: &[String]) -> Result<DiscoverResult> {
    let excludes = build_exclude_globs(exclude_globs)?;
    let mut files = Vec::new();
    let mut skipped = 0u64;

    for entry in WalkDir::new(root).follow_links(false).into_iter().filter_map(|e| e.ok()) {
        let p = entry.path();

        if entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if name == ".transkriptor" || name == ".ljudanteckning" {
                skipped += 1;
                continue;
            }
            continue;
        }

        if excludes.is_match(p) {
            skipped += 1;
            continue;
        }

        if looks_like_media(p) {
            files.push(MediaFile { path: PathBuf::from(p) });
        } else {
            skipped += 1;
        }
    }

    Ok(DiscoverResult { files, skipped })
}
