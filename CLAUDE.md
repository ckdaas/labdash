# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
cargo build           # Debug build
cargo build --release # Optimized binary → target/release/labdash
cargo run             # Build and run (debug)
cargo run --release   # Build and run (optimized)
cargo check           # Fast type-check without producing a binary
cargo clippy          # Lint
cargo fmt             # Format code
```

There are no tests defined in this project.

## Architecture

**LabDash** is a minimal Rust TUI application that displays real-time disk usage. All code lives in a single file: `src/main.rs` (~189 lines).

### Data flow

1. `gather_disks()` queries the system via `sysinfo` and returns `Vec<DiskInfo>`
2. `draw(frame, disks)` renders the list of disks using `ratatui` widgets
3. `main()` owns the event loop: polls for keyboard events with a 5-second timeout, auto-refreshes on timeout, handles `q`/`Esc` (quit) and `r` (manual refresh)

### Key design points

- **Terminal lifecycle** — `enable_raw_mode` + `EnterAlternateScreen` on startup; `LeaveAlternateScreen` + `disable_raw_mode` on exit (even on error via the `execute!` macro pattern).
- **Layout** — `ratatui` constraint-based vertical layout; each disk occupies 3 rows (label, gauge, spacer) inside a padded outer `Block`.
- **Color coding** — `bar_color(ratio)` returns green/yellow/red at <70% / 70–90% / ≥90% usage.
- **Dependencies** — `crossterm` for raw-mode I/O and events, `ratatui` for rendering, `sysinfo` for disk data.
