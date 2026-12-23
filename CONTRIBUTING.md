# Contributing to aire.

Thank you for helping build `aire.`.

## Rules

1. Keep `aire-dsp` independent from GUI, OS, and audio backend crates.
2. Respect real-time audio invariants in `crates/aire-dsp` and CPAL callbacks:
   - No heap allocation or deallocation
   - No locks, mutexes, or blocking I/O
   - No logging, networking, or thread spawning
3. Avoid `unsafe` unless strictly required and documented with safety invariants.
4. Do not use `unwrap()` or `expect()` on runtime errors in production code.
5. Keep UI code modular inside `crates/aire-ui/src/`.

## Before Opening a PR

```powershell
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
