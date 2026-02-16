# ljudanteckning-gui

A Rust GUI for **ljudanteckning** — GPU-parallel media transcription (Whisper) that turns audio + video into searchable text and subtitles.

<p align="center">
  <img src="docs/screenshots/ljudanteckning-gui.png" alt="ljudanteckning-gui screenshot" width="900">
</p>

## What it is

This repo contains the **GUI** (Rust) side of the project:

- Queue multiple files/folders
- Track progress per file + per stage (scan → chunk → transcribe → export)
- Optional GPU telemetry (NVML)

## Status

Actively evolving prototype. Workspace layout:

- `crates/core` — shared types, settings (INI), job planning
- `crates/backend` — job runner, scanning, progress/events
- `crates/gui` — eframe/egui UI

## Requirements

- Rust toolchain (stable)
- FFmpeg (`ffmpeg` + `ffprobe`) in `PATH`

### Optional (recommended)

- NVIDIA GPU + driver (`nvidia-smi` works)
- NVML telemetry (enable feature flag)

## Build & run

### GUI (no GPU info)

```bash
cargo run -p ljudanteckning-gui
```

### GUI with GPU info (NVML telemetry)

```bash
cargo run -p ljudanteckning-gui --features nvml
```

### Config

A sample config is provided:

```bash
cp --update=none ljudanteckning.example.ini ljudanteckning.ini
```
