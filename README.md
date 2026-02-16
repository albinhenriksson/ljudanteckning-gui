# ljudanteckning-gui (skeleton)

<p align="center">
  <img src="docs/screenshots/ljudanteckning-gui.png" alt="ljudanteckning-gui screenshot" width="900">
</p>


Rust GUI skeleton for the **ljudanteckning** CLI (Python).  
Goals: queue many files, run the CLI, stream logs/progress, show GPU telemetry.

## Quick start

```bash
cargo run -p ljudanteckning-gui
```

Enable NVML telemetry panel (recommended on NVIDIA systems):

```bash
cargo run -p ljudanteckning-gui --features nvml
```

## What this skeleton includes

- Egui app with:
  - file/folder picker
  - queue (many files)
  - start / cancel
  - streaming stdout/stderr log view
  - optional NVML GPU panel (feature `nvml`)
- Backend module that spawns `ljudanteckning` as an external process per file
- INI config helper (read/write) shared in `ljudanteckning-core`

## Next obvious upgrades

- Emit machine-readable JSON events from the Python CLI and parse them here
- Per-chunk progress bars and ETA
- Persistent history (SQLite) + "re-run failed"
- Better discovery rules + subtitle detection
