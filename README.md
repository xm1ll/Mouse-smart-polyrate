# LAMZU SMART RATE

Windows app that switches a Lamzu mouse's polling rate depending on the running game.

## Build and run

    cargo test
    cargo run --features hid -- gui
    cargo build --release          # target\release\lamzu-smart-rate-gui.exe (no console)

Without `--features hid` (on by default) only the protocol, core and config code builds.

## Command line

- `probe` — read the current polling rate and battery (read-only)
- `set-test [hold_s]` — set 1000 Hz, optionally hold, then restore the starting rate
- `run <config> [seconds]` — run the automatic controller in the console
- `games` — list detected games
- `gui` — open the launcher window

## Layout

- `src/hardware/` — HID transport, CompX protocol codec, device manager, model registry
- `src/core/` — process monitor, profile selection, polling controller (debounce, dedupe)
- `src/discovery/` — Steam, Epic and user-folder game discovery
- `src/gui.rs`, `src/tray.rs`, `src/engine.rs` — launcher window, tray icon, background monitor
- `src/i18n.rs` — Russian source text with an English table
- `config/lamzu-smart-rate.example.toml` — example configuration

Adding a mouse model: see `docs/ADDING_A_MOUSE.md`.
