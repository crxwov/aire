<div align="center">

<img src="assets/icons/aire.png" alt="aire." width="88" height="88" />

# aire<span style="color:#FF3B30">.</span>

**студийная обработка микрофона в реальном времени на rust.**

*by deytt. · полностью локально · без аккаунтов, телеметрии и подписок*

<p>
  <a href="https://github.com/crxwov/aire/releases"><img src="https://img.shields.io/badge/release-v0.1.4-FF3B30?style=flat-square" alt="Release v0.1.4" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-141414?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/rust-edition%202024-141414?style=flat-square" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/license-GPL--3.0--or--later-858585?style=flat-square" alt="GPL-3.0-or-later" />
  <img src="https://img.shields.io/badge/telemetry-none-2B2B2B?style=flat-square" alt="No Telemetry" />
</p>

</div>

---

## Что это

**aire.** — нативное open-source desktop-приложение для обработки голоса с микрофона в реальном времени с минимальной задержкой и минималистичным интерфейсом в духе *deytt. × Nothing × Apple Pro Apps*.

- **Независимый аудиопоток.** UI на `egui` + `wgpu` и DSP-движок общаются через lock-free SPSC кольцевые буферы (`rtrb`) — без аллокаций, блокировок и щелчков даже при просадке интерфейса.
- **Локально на 100%.** Никаких облаков, логинов, рекламы и обязательных обновлений. Конфиг и пресеты хранятся у тебя на диске в обычном TOML.
- **Свой DSP на чистом Rust.** Крейт `aire-dsp` не зависит ни от GUI, ни от ОС, ни от аудиобэкенда — его можно переиспользовать отдельно.
- **Кроссплатформенный фундамент.** Сейчас приоритет — **Windows 10/11 (WASAPI)**, архитектура заложена под **Linux (PipeWire)** и **macOS (CoreAudio)**.

---

## Цепочка обработки (Signal Chain)

```mermaid
flowchart LR
    MIC["Физический микрофон"] --> DN["Denoise"]
    DN --> GT["Gate"]
    GT --> EQ["Equalizer<br/>(до 32 полос)"]
    EQ --> CP["Compressor"]
    CP --> DS["De-esser"]
    DS --> LM["Limiter"]
    LM --> OUT["CABLE Input<br/>(Discord / OBS / Telegram)"]
    LM --> VM["Voice Mirror<br/>(наушники)"]
```

Порядок всех **6 модулей** меняется перетаскиванием (`drag-and-drop`) прямо в нижней панели:

| Модуль | Что делает |
|---|---|
| **Denoise** | Адаптивное подавление шумового пола + фильтр низкочастотного гула |
| **Gate** | Шумовой гейт с настройкой `Threshold`, `Range`, `Attack`, `Hold`, `Release` |
| **Equalizer** | Параметрический EQ до **32 полос** (RBJ biquad в `f64`), типы `Bell`, `Low Shelf`, `High Shelf`, `High Pass`, `Low Pass`, `Notch`, динамический режим, `Solo`, живой спектр `rustfft` |
| **Compressor** | Компрессор с мягким коленом (`soft knee`), `Threshold`, `Ratio`, `Attack`, `Release`, `Makeup` и индикатором GR |
| **De-esser** | Полосовой детектор сибилянтов (`2.5–12 kHz`) с регулируемым ослаблением |
| **Limiter** | Brickwall-лимитер с жёстким потолком `Ceiling`, `Release` и `Drive` |

Дополнительно в Studio: **Undo / Redo**, сравнение **A / B**, двойной клик по графику для добавления полосы, колесо мыши для `Q`, `Delete` для удаления, правый клик — контекстное меню типа фильтра, двойной клик по числовому полю — сброс, и встроенные пресеты (`Clean vocal`, `Broadcast`, `Warm podcast`, `Flat`) + сохранение своих.

---

## Быстрый старт (Windows 10/11)

1. Скачай `aire-0.1.4-x64.msi` из раздела [Releases](https://github.com/crxwov/aire/releases) (рядом лежит `.sha256` для проверки целостности).
   > Установщик пока без publisher-подписи, поэтому Windows может показать предупреждение — сверь SHA-256 перед запуском.
2. Поставь `aire.` (ставится в `C:\Program Files\aire\`).
3. Для стабильной маршрутизации в Discord / OBS / Telegram сейчас рекомендуется **[VB-CABLE](https://vb-audio.com/Cable/)**:
   - в **aire.** выбери свой микрофон на входе и **`CABLE Input (VB-Audio Virtual Cable)`** на выходе;
   - в **Discord / OBS / Telegram** выбери **`CABLE Output (VB-Audio Virtual Cable)`** как устройство ввода (микрофон).
   > Собственный kernel-драйвер `AireVirtualMic.sys` уже есть в `drivers/windows/aire-virtual-mic/`, но он **экспериментальный** (тестировать в VM с Driver Verifier, для обычных пользователей требуется WHQL-подпись Microsoft — см. [`docs/DRIVER_SIGNING.md`](docs/DRIVER_SIGNING.md)).
4. **Voice Mirror (послушать себя):** нажми иконку **наушников** в правом верхнем углу — обработанный голос пойдёт в твои наушники/колонки, **не глуша** выход на `CABLE Input`. Выбрать устройство для прослушки можно в `Settings → Voice Mirror device`.

> При первом запуске включается реальный **Live**-захват микрофона. Если аудиодвижок остановлен, можно включить `Demo` в `Settings` — он честно помечается оранжевым индикатором `Demo`.

---

## Архитектура

```text
aire/
├── crates/
│   ├── aire-app/       # Точка входа, tracing, окно eframe/wgpu
│   ├── aire-ui/        # Дизайн-система, векторные иконки, Studio / Profiles / Settings
│   ├── aire-core/      # Состояние, пресеты, Undo/Redo, A/B, телеметрия
│   ├── aire-audio/     # CPAL (WASAPI), lock-free rtrb буферы, Voice Mirror
│   ├── aire-dsp/       # Независимая real-time DSP-библиотека (#![forbid(unsafe_code)])
│   ├── aire-analyzer/  # Спектр (rustfft 2048 Hann) и peak/RMS/hold измерители
│   ├── aire-config/    # Версионируемый TOML-конфиг, валидация, миграции, пресеты
│   └── aire-platform/  # Пути ОС, детекция VB-CABLE, стаб виртуального микрофона
├── assets/
│   ├── fonts/          # Inter и JetBrains Mono (OFL)
│   └── icons/          # aire.ico / aire.png
├── docs/
│   ├── ARCHITECTURE.md
│   └── ROADMAP.md
└── installer/windows/  # WiX v6 x64 MSI-установщик
```

Подробности про модель потоков, инварианты real-time обработки и направление зависимостей — в [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

---

## Сборка из исходников

Нужны: **Rust stable** (edition 2024), **Visual Studio 2022 Build Tools (C++ / Windows SDK)** для MSVC. Для сборки MSI — **.NET SDK** и WiX v6 (скачается через NuGet автоматически).

```powershell
# Проверка форматирования, линтера и тестов
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Запуск в dev-режиме
cargo run -p aire-app

# Релизная сборка + Windows x64 MSI
cargo build --release -p aire-app
powershell -NoProfile -ExecutionPolicy Bypass -File installer\windows\Build-Msi.ps1 -ProductVersion 0.1.4
```

Живой тест на реальных аудиоустройствах машины:

```powershell
cargo test -p aire-audio -- --ignored --nocapture
```

---

## Дорожная карта

- [x] Каркас на 8 крейтов и независимый `aire-dsp`
- [x] Студийный интерфейс (`egui` + `wgpu`, `Inter` + `JetBrains Mono`)
- [x] Захват и вывод звука через CPAL (WASAPI) + обработка `ErrorKind::Xrun`
- [x] Спектроанализатор `rustfft` и IN/OUT измерители с peak-hold
- [x] Параметрический EQ (32 полосы, dynamic EQ, solo, Undo/Redo, A/B)
- [x] Denoise, Gate, Compressor, De-esser, Limiter
- [x] Перетаскиваемая цепочка обработки (`Signal chain`)
- [x] Voice Mirror (прослушка себя в наушниках)
- [x] WiX v6 MSI-установщик с GPL-3.0 EULA
- [ ] Системный трей и фоновый режим
- [ ] Импорт/экспорт пользовательских профилей
- [ ] Собственный виртуальный микрофон `aire microphone` (Windows / PipeWire / CoreAudio)
- [ ] Нейросетевое шумоподавление (RNNoise / DeepFilterNet)
- [ ] Поддержка сторонних плагинов

Полный список — в [`docs/ROADMAP.md`](docs/ROADMAP.md).

---

## Лицензия

Проект распространяется под лицензией **GPL-3.0-or-later**. Подробности — в [`LICENSE`](LICENSE).
Встроенные шрифты `Inter` и `JetBrains Mono` распространяются под SIL OFL (см. `assets/fonts/`).
