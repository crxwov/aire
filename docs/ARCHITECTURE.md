# aire. Architecture

## Crate Responsibilities

| Crate | Purpose | Workspace Dependencies |
|---|---|---|
| `aire-dsp` | Pure real-time DSP library: `AudioProcessor`, `Gain`, `ParametricEq` (32 bands, RBJ biquads, dynamic EQ, solo), `Denoise`, `Gate`, `Compressor`, `DeEsser`, `Limiter`, `DspChain` | none |
| `aire-analyzer` | `rustfft` spectrum analyzer (2048-pt Hann window, log-spaced 20–20 kHz bins) and peak/RMS/peak-hold meters | none |
| `aire-platform` | OS metadata, config dir helper, VB-CABLE / virtual cable detection, virtual microphone status stub | none |
| `aire-config` | Versioned TOML `AppConfig`, `ChainState` serialization, validation, clamping, built-in presets | `aire-dsp`, `aire-platform` |
| `aire-audio` | CPAL device enumeration, lock-free WASAPI input/output streams via `rtrb`, `rubato` resampling, disconnect detection | `aire-dsp`, `aire-analyzer`, `aire-config` |
| `aire-core` | `AppCore` state machine, Undo/Redo, A/B slots, presets, isolated `DemoSignalSource`, `TelemetrySnapshot` | `aire-dsp`, `aire-analyzer`, `aire-config`, `aire-audio`, `aire-platform` |
| `aire-ui` | Custom `egui` design system (`#F6F6F6` / `#FFFFFF` / `#141414` / `#FF3B30`), vector icons, interactive EQ/dynamics graphs, drag-and-drop chain | `aire-core`, `aire-dsp`, `aire-config`, `aire-analyzer`, `aire-platform` |
| `aire-app` | Binary entry point, `tracing` init, config load, `eframe`/`wgpu` native window | `aire-ui`, `aire-core`, `aire-config`, `aire-platform` |

## Threading Model

1. **UI / Main thread**: `eframe` + `wgpu` rendering, user input, debounced config persistence, `SpectrumAnalyzer` FFT consumption from `fft_ring`.
2. **CPAL Input thread**: folds input channels to mono `f32`, pushes samples into lock-free `rtrb` `input_ring`. Zero allocation, zero locks, zero logging.
3. **CPAL Output thread**: drains lock-free `rtrb` `cmd_rx` parameter updates, pops from `input_ring` (with pre-allocated `rubato` resampling when rates differ), runs `DspChain::process_block`, writes atomic IN/OUT meters and CPU load, pushes samples to `fft_ring`, and writes mono output to all output channels.

## Future Routing & Out-of-Process Engine

Because all interaction between `aire-core` and `aire-audio` goes through serializable `DspCommand` messages and lock-free telemetry snapshots, the audio engine can be moved into a separate daemon process (IPC shared memory / ring buffer) without rewriting `aire-dsp` or `aire-ui`.

## Real-Time Constraints

- Internal format: `f32`, mono-first (extensible to multi-channel).
- Sample rates: `44100`, `48000`, `88200`, `96000` Hz.
- Arbitrary block size `<= max_block_size` with zero heap allocations.
- No mutexes, blocking calls, file/network I/O, logging, or thread creation inside callbacks.
- Device disconnect / stream errors set atomic flags so `AppCore` cleanly exits `Live` mode and reports the error without panicking.
