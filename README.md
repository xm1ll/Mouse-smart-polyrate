# Mouse Smart PolyRate

Windows app that switches a gaming mouse's polling rate automatically: 8000 Hz while a game runs, 1000 Hz otherwise. It lives in the tray and uses about 12 MB of memory when idle.

## Install

1. Download `Mouse-smart-polyrate-windows-x64.zip` from the [latest release](../../releases/latest).
2. Unzip it to any folder. Keep the three `.exe` files together.
3. Run `mouse-smart-polyrate-bg.exe`. The tray icon appears and the launcher window opens.
4. Pick the games you play: **Games** tab → add a folder with games, then **Add to profiles**.

Windows may show a SmartScreen warning because the build is not code-signed. Choose *More info → Run anyway* if you trust the source.

## Supported mice

| Model | Status |
|---|---|
| Lamzu Maya X, 8K receiver | verified (read and write) |
| Lamzu Maya X, wired and 1K receiver | not verified |
| WLmouse Ying | not verified |
| WLmouse Beast X 4K | not verified (read and write refused until verified) |

"Not verified" means the USB IDs and protocol come from the community catalogue and have not been tested on that device. The app shows the status in **Settings → Supported mice**.

## Build from source

Requires the Rust toolchain (stable) and the MSVC build tools.

```powershell
git clone https://github.com/xm1ll/Mouse-smart-polyrate
cd Mouse-smart-polyrate
cargo test
cargo build --release
```

The binaries land in `target\release\`:

- `mouse-smart-polyrate-bg.exe` — background process (tray, device monitor)
- `mouse-smart-polyrate-gui.exe` — launcher window
- `mouse-smart-polyrate.exe` — command line (`probe`, `set-test`, `run`, `games`)

Build without the HID backend (protocol and logic only): `cargo build --no-default-features`.

## Documentation

- [docs/ADDING_A_MOUSE.md](docs/ADDING_A_MOUSE.md) — how to add a mouse model, and the verification rules.
- `config/mouse-smart-polyrate.example.toml` — configuration example.

### Architecture

- `src/hardware/` — HID transports, CompX and Beast X 4K protocol codecs, device managers, model registry.
- `src/core/` — process monitor, profile selection, polling controller (debounce, dedupe, states).
- `src/discovery/` — Steam, Epic and folder-based game discovery.
- `src/engine.rs`, `src/tray.rs`, `src/ipc.rs` — background monitor, tray, status file shared with the window.
- `src/gui.rs` — launcher window (egui), Russian and English UI.

The background process writes `%APPDATA%\MouseSmartPolyRate\status.txt` once a second. The window reads it. Settings are in `config.toml` in the same folder.

## Safety

The app never writes to a mouse model unless it is verified in the registry. It does not change firmware, DFU, or other settings.

## Credits

Protocol information for WLmouse Beast X 4K and WLmouse Ying, and the Lamzu CompX framing, comes from the [OpenMouse protocol project](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0). Thanks to its contributors.

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE). See `LICENSE`.
