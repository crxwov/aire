# aire. by deytt.

Open-source, local-first, cross-platform desktop microphone processor written in Rust.

- **No accounts, telemetry, ads, subscriptions, or cloud dependencies.**
- **Independent real-time audio thread** separated from the `egui` + `wgpu` UI via lock-free SPSC ring buffers (`rtrb`).
- **Windows 10/11 first**, designed for Linux (PipeWire) and macOS (CoreAudio).

## Signal Chain (v0.1.0)

`Denoise -> Gate -> Equalizer (up to 32 biquad bands, dynamic EQ, solo) -> Compressor -> De-esser -> Limiter`

Reorderable via drag-and-drop in the Studio UI. Works out of the box with **VB-CABLE** on Windows (`CABLE Input` as aire output, `CABLE Output` as Discord/OBS/Telegram microphone) until the native virtual microphone driver lands.

## Workspace Layout

```text
aire/
├── crates/
│   ├── aire-app/       # Binary entry point, logging, eframe window
│   ├── aire-ui/        # Design system, vector icons, Studio/Profiles/Settings UI
│   ├── aire-core/      # AppCore state, presets, Undo/Redo, A/B, Demo/Live telemetry
│   ├── aire-audio/     # CPAL device I/O, lock-free SPSC rings, rubato resampling
│   ├── aire-dsp/       # Pure real-time DSP library (zero GUI/OS/audio-backend deps)
│   ├── aire-analyzer/  # RustFFT spectrum analyzer and peak/RMS level meters
│   ├── aire-config/    # Versioned TOML configuration and built-in presets
│   └── aire-platform/  # OS paths, virtual cable detection, virtual mic stub
├── assets/
│   ├── fonts/          # Bundled OFL fonts (Inter, JetBrains Mono)
│   ├── icons/          # Product icon (aire.ico / aire.png)
│   └── presets/
├── docs/
│   ├── ARCHITECTURE.md
│   └── ROADMAP.md
├── installer/windows/  # WiX v6 x64 MSI packaging
└── tests/
```

## Build & Verify

```powershell
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p aire-app
```

## License

GPL-3.0-or-later. See `LICENSE`.
