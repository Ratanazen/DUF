# Arch Linux & macOS DFU System Inspector (Rust GUI)

A native, strictly **read-only** Rust desktop GUI (`eframe` / `egui`) that displays full Arch Linux host diagnostics, Apple Silicon Mac target info (`Macmini9,1`), live USB/DFU detection, storage (`lsblk`), and official Apple recovery guidance.

## Build & Run

```bash
cd "/home/reny/DUF mac/arch-macos-gui"

# Run unit tests
cargo test

# Build & launch native GUI
cargo run --release
```

> **Safety Notice**: This GUI is strictly read-only. It never formats disks, never runs destructive restore commands, and does not support Activation Lock bypass.
