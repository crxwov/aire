# AGENTS.md — aire. Engineering Rules

## Identity
- Product: `aire.` (`aire. by deytt.`), local-first open-source real-time microphone processor.
- Language: Rust stable, edition 2024.
- License: GPL-3.0-or-later.

## Architecture Invariants
1. `aire-dsp` must have zero dependencies on GUI, OS, or audio-backend crates.
2. No cyclic crate dependencies:
   - `aire-dsp` -> (no workspace deps)
   - `aire-analyzer` -> `aire-dsp` (optional) or standalone
   - `aire-platform` -> (no workspace deps)
   - `aire-config` -> `aire-dsp`, `aire-platform`
   - `aire-audio` -> `aire-dsp`, `aire-analyzer`, `aire-config`
   - `aire-core` -> `aire-dsp`, `aire-analyzer`, `aire-config`, `aire-audio`, `aire-platform`
   - `aire-ui` -> `aire-core`, `aire-dsp`, `aire-config`, `aire-analyzer`, `aire-platform`
   - `aire-app` -> `aire-ui`, `aire-core`, `aire-config`, `aire-platform`
3. Unified `AudioProcessor` trait (`prepare`, `process`, `reset`, `latency_samples`, `is_bypassed`, `set_bypassed`).
4. Internal sample format is `f32`; supported sample rates are `44100`, `48000`, `88200`, `96000` Hz.
5. Mono-first processing with arbitrary block sizes up to prepared capacity.
6. Real-time audio callbacks MUST NOT allocate, free, lock mutexes, block, do file/network I/O, log, or spawn threads.
7. No global mutable state.
8. `#![forbid(unsafe_code)]` in `aire-dsp` and no unjustified `unsafe` anywhere else.
9. No `unwrap()` / `expect()` in production runtime error paths.
10. Keep Demo Mode strictly isolated from Live audio state; never show `Live` without active audio streams.

## Quality Gates
Always run before finishing changes:
- `cargo fmt --all -- --check`
- `cargo check --workspace`
- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
