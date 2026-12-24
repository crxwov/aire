<div align="center">

<img src="assets/icons/aire.png" alt="aire." width="84" height="84" />

# aire.

**студийная обработка микрофона в реальном времени на rust**

*by deytt. · полностью локально · без телеметрии и подписок*

<p>
  <a href="https://github.com/crxwov/aire/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/crxwov/aire/ci.yml?branch=main&style=flat-square&label=ci&color=141414" alt="CI" /></a>
  <a href="https://github.com/crxwov/aire/releases"><img src="https://img.shields.io/badge/release-v0.1.4-FF3B30?style=flat-square" alt="Release v0.1.4" /></a>
  <img src="https://img.shields.io/badge/windows-10%2F11%20x64-141414?style=flat-square" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/rust-edition%202024-141414?style=flat-square" alt="Rust edition 2024" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-525252?style=flat-square" alt="GPL-3.0-or-later" /></a>
</p>

<p>
  <a href="#быстрый-старт">Быстрый старт</a> ·
  <a href="#signal-chain">Signal Chain</a> ·
  <a href="#архитектура">Архитектура</a> ·
  <a href="#сборка">Сборка</a> ·
  <a href="#дорожная-карта">Дорожная карта</a>
</p>

</div>

---

## Почему aire.

**aire.** — нативное open-source приложение для обработки голоса с минимальной задержкой и минималистичным интерфейсом в духе *deytt. × Nothing × Apple Pro Apps*.

- **Lock-free аудиопоток** — UI (`egui` + `wgpu`) и DSP общаются через SPSC-кольца `rtrb` без аллокаций, мьютексов и щелчков даже при просадках интерфейса
- **Локально на 100%** — без аккаунтов, облака, рекламы и телеметрии; конфиг и пресеты лежат на диске в обычном TOML
- **Свой DSP на чистом Rust** — `aire-dsp` (`#![forbid(unsafe_code)]`) не зависит от GUI, ОС и аудиобэкенда
- **Кроссплатформенный фундамент** — сейчас приоритет Windows 10/11 (WASAPI), архитектура заложена под Linux (PipeWire) и macOS (CoreAudio)

## Signal Chain

```mermaid
flowchart LR
    MIC["Микрофон"] --> DN["Denoise"]
    DN --> GT["Gate"]
    GT --> EQ["EQ (32 полосы)"]
    EQ --> CP["Compressor"]
    CP --> DS["De-esser"]
    DS --> LM["Limiter"]
    LM --> OUT["CABLE Input"]
    LM --> VM["Voice Mirror"]
```

Порядок всех **6 модулей** меняется перетаскиванием прямо в нижней панели:

| Модуль | Назначение |
|---|---|
| **Denoise** | Адаптивное подавление шума и фильтр низкочастотного гула |
| **Gate** | Шумовой гейт: `Threshold`, `Range`, `Attack`, `Hold`, `Release` |
| **Equalizer** | Параметрический EQ до 32 полос (RBJ biquad `f64`), `Bell` / `Shelf` / `Pass` / `Notch`, динамический режим, `Solo`, живой спектр `rustfft` |
| **Compressor** | Компрессор с soft knee: `Threshold`, `Ratio`, `Attack`, `Release`, `Makeup` и индикатор GR |
| **De-esser** | Полосовой детектор сибилянтов (`2.5–12 kHz`) с регулируемым ослаблением |
| **Limiter** | Brickwall-лимитер: `Ceiling`, `Release`, `Drive` |

В Studio доступны `Undo / Redo`, `A / B`, двойной клик для добавления полосы или сброса значения, колесо мыши для `Q`, `Delete` для удаления, правый клик для типа фильтра и пресеты (`Clean vocal`, `Broadcast`, `Warm podcast`, `Flat` + пользовательские).

## Быстрый старт

1. Скачай `aire-0.1.4-x64.msi` из [Releases](https://github.com/crxwov/aire/releases) и при желании сверь `.sha256` (установщик пока без publisher-подписи).
2. Установи `aire.` в `C:\Program Files\aire\`.
3. Для маршрутизации в Discord / OBS / Telegram поставь **[VB-CABLE](https://vb-audio.com/Cable/)**:
   - в `aire.` выбери свой микрофон на входе и `CABLE Input (VB-Audio Virtual Cable)` на выходе;
   - в Discord / OBS / Telegram выбери `CABLE Output (VB-Audio Virtual Cable)` как микрофон.
4. Нажми иконку **наушников** справа сверху (**Voice Mirror**), чтобы слышать себя без отключения выхода на `CABLE Input` (`Settings → Voice Mirror device`).

> При запуске включается реальный **Live**-захват микрофона; если аудиодвижок остановлен, в `Settings` можно включить `Demo` (помечается оранжевым индикатором). Собственный драйвер `AireVirtualMic.sys` в `drivers/windows/aire-virtual-mic/` пока экспериментальный — детали в [`docs/DRIVER_SIGNING.md`](docs/DRIVER_SIGNING.md).

## Архитектура

Потоки, real-time инварианты и границы зависимостей описаны в [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

<details>
<summary>Структура workspace (8 крейтов)</summary>

```text
aire/
├── crates/
│   ├── aire-app/       # Точка входа, tracing, окно eframe/wgpu
│   ├── aire-ui/        # Дизайн-система, векторные иконки, Studio / Profiles / Settings
│   ├── aire-core/      # Состояние, пресеты, Undo/Redo, A/B, телеметрия
│   ├── aire-audio/     # CPAL (WASAPI), lock-free rtrb буферы, Voice Mirror
│   ├── aire-dsp/       # Независимый real-time DSP (#![forbid(unsafe_code)])
│   ├── aire-analyzer/  # Спектр (rustfft 2048 Hann) и peak/RMS/hold измерители
│   ├── aire-config/    # Версионируемый TOML-конфиг, валидация, миграции, пресеты
│   └── aire-platform/  # Пути ОС, детекция VB-CABLE, стаб виртуального микрофона
├── assets/
│   ├── fonts/          # Inter и JetBrains Mono (OFL)
│   └── icons/          # aire.ico / aire.png
├── drivers/windows/    # Экспериментальный WDK-драйвер AireVirtualMic
├── installer/windows/  # WiX v6 x64 MSI-установщик
└── docs/               # ARCHITECTURE.md, DRIVER_SIGNING.md, ROADMAP.md
```

</details>

## Сборка

Нужны **Rust stable** (edition 2024) и **Visual Studio 2022 Build Tools (C++ / Windows SDK)**. Для MSI дополнительно нужен **.NET SDK** (WiX v6 подтянется через NuGet).

```powershell
# Проверка перед коммитом
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Dev-запуск
cargo run -p aire-app

# Релиз и MSI
cargo build --release -p aire-app
powershell -NoProfile -ExecutionPolicy Bypass -File installer\windows\Build-Msi.ps1 -ProductVersion 0.1.4
```

<details>
<summary>Тест на реальных аудиоустройствах</summary>

```powershell
cargo test -p aire-audio -- --ignored --nocapture
```

</details>

## Дорожная карта

- [x] Каркас на 8 крейтов и независимый `aire-dsp`
- [x] Интерфейс `egui` + `wgpu` (`Inter` + `JetBrains Mono`)
- [x] CPAL (WASAPI) + обработка `ErrorKind::Xrun` и `Voice Mirror`
- [x] Спектр `rustfft`, IN/OUT измерители с peak-hold
- [x] EQ до 32 полос (`dynamic`, `solo`, `Undo/Redo`, `A/B`)
- [x] Denoise, Gate, Compressor, De-esser, Limiter + drag-and-drop цепочка
- [x] WiX v6 x64 MSI с GPL-3.0 EULA
- [ ] Системный трей и фоновый режим
- [ ] Импорт/экспорт профилей
- [ ] Собственный виртуальный микрофон (Windows / PipeWire / CoreAudio)
- [ ] Нейросетевое шумоподавление (RNNoise / DeepFilterNet)

Полный план — в [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Лицензия

**GPL-3.0-or-later** — см. [`LICENSE`](LICENSE). Гайд для PR — [`CONTRIBUTING.md`](CONTRIBUTING.md).
Встроенные шрифты `Inter` и `JetBrains Mono` распространяются под SIL OFL (`assets/fonts/`).
