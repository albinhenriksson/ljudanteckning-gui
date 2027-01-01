# ljudanteckning-gui

A desktop window for [ljudanteckning](https://github.com/albinhenriksson/ljudanteckning), which
transcribes audio and video on several NVIDIA cards at once. Written in Rust with egui.

Queue files or whole folders, choose cards and language, and follow the log and the GPU load while it
works.

<p align="center">
  <img src="docs/screenshots/ljudanteckning-gui.png" alt="The window: queue and settings on the left, GPU load below them, jobs and log on the right." width="900">
</p>

## How it works

The window does no transcribing of its own. It starts the `ljudanteckning` command as a child process,
reads its output on separate threads and sends it to the interface over a channel, so the window
stays responsive while the cards are busy.

| Crate | Does |
|---|---|
| [`crates/core`](crates/core) | shared types, settings, the job plan |
| [`crates/backend`](crates/backend) | finds media files, runs the jobs, emits events |
| [`crates/gui`](crates/gui) | the egui window and the GPU readings |

## Build and run

Install [ljudanteckning](https://github.com/albinhenriksson/ljudanteckning) first and check that the
command is in your `PATH`. Then:

```bash
rustup toolchain install 1.93
cargo +1.93 run -p ljudanteckning-gui                   # without GPU readings
cargo +1.93 run -p ljudanteckning-gui --features nvml   # with them
```

The version matters for now: a dependency of the file dialog doesn't compile on the newest Rust.

Settings that aren't in the window are read from the same `ljudanteckning.ini` as the command uses.

## Status

A working prototype. What's missing:

- **Cancel** clears the job from the window, but the process keeps running.
- Files are run one at a time. Each one gets all the cards you chose.
- Progress is the command's own log. The stage shown next to a job doesn't update yet.

MIT licence.
