## Что сделано

<!-- Коротко: что изменено и зачем -->

## Чеклист

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] Соблюдены real-time инварианты в `aire-dsp` и CPAL callbacks (без аллокаций, блокировок и логов)
