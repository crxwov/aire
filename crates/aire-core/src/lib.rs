//! Application state controller, command dispatch, Undo/Redo, A/B, and telemetry.

use std::time::{Duration, Instant};

use aire_analyzer::{DEFAULT_FFT_SIZE, LevelMeter, MeterReading, SPECTRUM_BINS, SpectrumAnalyzer};
use aire_audio::{AudioDeviceInfo, AudioEngine};
use aire_config::{AppConfig, Preset, builtin_presets};
use aire_dsp::{EqBandParams, MAX_EQ_BANDS, ProcessorId, SignalChainParams};

const MAX_UNDO_HISTORY: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveView {
    #[default]
    Studio,
    Profiles,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AbSlot {
    #[default]
    A,
    B,
}

/// Honest runtime engine status. `Live` is only reported when CPAL streams are active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineStatus {
    Live,
    Demo,
    Idle,
    Error(String),
}

impl EngineStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::Demo => "Demo",
            Self::Idle => "Idle",
            Self::Error(_) => "Error",
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Self::Live)
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo)
    }
}

/// Unified telemetry consumed by the UI regardless of Live vs Demo source.
#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub spectrum_db: Vec<f32>,
    pub in_meter: MeterReading,
    pub out_meter: MeterReading,
    pub comp_gr_db: f32,
    pub cpu_percent: f32,
    pub latency_ms: f32,
    pub sample_rate: u32,
    pub buffer_size: u32,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            spectrum_db: vec![-60.0; SPECTRUM_BINS],
            in_meter: MeterReading::default(),
            out_meter: MeterReading::default(),
            comp_gr_db: 0.0,
            cpu_percent: 0.0,
            latency_ms: 0.0,
            sample_rate: 48_000,
            buffer_size: 128,
        }
    }
}

/// Isolated synthetic demo signal source (never masquerades as Live audio).
#[derive(Debug)]
struct DemoSignalSource {
    phase: f32,
    bins: Vec<f32>,
}

impl Default for DemoSignalSource {
    fn default() -> Self {
        Self {
            phase: 0.0,
            bins: vec![-60.0; SPECTRUM_BINS],
        }
    }
}

impl DemoSignalSource {
    fn step(&mut self, dt_sec: f32) -> (f32, f32, f32, f32) {
        self.phase += dt_sec * 1.35;
        let t = self.phase;

        for (i, bin) in self.bins.iter_mut().enumerate() {
            let x = i as f32 / (SPECTRUM_BINS - 1) as f32;
            // Vocal-like harmonic envelope peaking around 120–600 Hz and rolling off smoothly.
            let body = (-((x - 0.28) / 0.14).powi(2)).exp() * 34.0;
            let presence = (-((x - 0.56) / 0.16).powi(2)).exp() * 14.0;
            let sub_roll = ((x - 0.04) * 5.5).clamp(0.0, 1.0);
            let comb = ((x * 58.0 + t * 0.4).sin() * 0.5 + 0.5)
                * ((x * 137.0 - t * 0.25).cos() * 0.5 + 0.5);
            let spike = ((x * 23.0 + (t * 0.9).sin() * 0.8).sin()).powi(6) * 14.0;
            let breath = (t * 1.7 + x * 4.0).sin() * 2.2;
            let floor = -58.0 + (1.0 - x) * 10.0;
            let target = floor
                + (body + presence + spike * (1.0 - x * 0.55) + comb * 9.0 + breath) * sub_roll;
            let clamped = target.clamp(-58.0, 9.0);
            *bin += (clamped - *bin) * (dt_sec * 9.0).clamp(0.08, 0.5);
        }

        let voice_mod = (t * 2.1).sin() * 0.5 + (t * 5.3).sin() * 0.2 + 0.5;
        let in_peak = -16.0 + voice_mod * 11.5;
        let in_rms = in_peak - 8.5;
        let out_peak = (in_peak + 3.0).min(-1.0);
        let out_rms = (in_rms + 3.0).min(-8.0);
        (in_peak, in_rms, out_peak, out_rms)
    }
}

/// Top-level application controller shared between the UI and audio engine.
pub struct AppCore {
    pub config: AppConfig,
    pub active_view: ActiveView,
    pub selected_processor: ProcessorId,
    pub selected_eq_band: usize,
    pub input_devices: Vec<AudioDeviceInfo>,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub engine_status: EngineStatus,
    pub telemetry: TelemetrySnapshot,
    pub status_toast: Option<(String, Instant)>,

    slot_a: SignalChainParams,
    slot_b: SignalChainParams,
    pub active_slot: AbSlot,
    undo_stack: Vec<SignalChainParams>,
    redo_stack: Vec<SignalChainParams>,

    engine: Option<AudioEngine>,
    analyzer: SpectrumAnalyzer,
    fft_scratch: Vec<f32>,
    in_meter: LevelMeter,
    out_meter: LevelMeter,
    demo_source: DemoSignalSource,
    dirty_config: bool,
    last_save: Instant,
    last_tick: Instant,
}

impl std::fmt::Debug for AppCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppCore")
            .field("active_view", &self.active_view)
            .field("selected_processor", &self.selected_processor)
            .field("engine_status", &self.engine_status)
            .finish()
    }
}

impl AppCore {
    pub fn new(mut config: AppConfig) -> Self {
        config.validate();
        let initial_chain = config.chain.clone();
        let selected_eq_band = initial_chain
            .eq
            .bands
            .iter()
            .position(|b| b.active && (b.freq_hz - 280.0).abs() < 40.0)
            .unwrap_or(0);
        let sr = config.audio.sample_rate;
        let bs = config.audio.buffer_size;

        let mut core = Self {
            config,
            active_view: ActiveView::Studio,
            selected_processor: ProcessorId::Equalizer,
            selected_eq_band,
            input_devices: Vec::new(),
            output_devices: Vec::new(),
            engine_status: EngineStatus::Idle,
            telemetry: TelemetrySnapshot {
                sample_rate: sr,
                buffer_size: bs,
                latency_ms: Self::calc_latency_ms(bs, sr),
                ..TelemetrySnapshot::default()
            },
            status_toast: None,
            slot_a: initial_chain.clone(),
            slot_b: initial_chain,
            active_slot: AbSlot::A,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            engine: None,
            analyzer: SpectrumAnalyzer::new(sr, DEFAULT_FFT_SIZE),
            fft_scratch: Vec::with_capacity(4096),
            in_meter: LevelMeter::default(),
            out_meter: LevelMeter::default(),
            demo_source: DemoSignalSource::default(),
            dirty_config: false,
            last_save: Instant::now(),
            last_tick: Instant::now(),
        };

        core.refresh_devices();
        if core.config.audio.auto_start {
            core.start_audio();
        } else if core.config.ui.demo_mode {
            core.engine_status = EngineStatus::Demo;
        }
        core
    }

    fn calc_latency_ms(buffer_size: u32, sample_rate: u32) -> f32 {
        (buffer_size as f32 * 2.0 / sample_rate.max(8_000) as f32) * 1000.0
    }

    pub fn refresh_devices(&mut self) {
        self.input_devices = aire_audio::list_input_devices();
        self.output_devices = aire_audio::list_output_devices();

        if aire_platform::virtual_mic_status() == aire_platform::VirtualMicStatus::Ready {
            self.output_devices.insert(
                0,
                AudioDeviceInfo {
                    name: aire_platform::NATIVE_VIRTUAL_MIC_DEVICE_NAME.to_string(),
                    is_default: true,
                },
            );
        }

        if self.config.audio.input_device.is_none()
            && let Some(def) = self
                .input_devices
                .iter()
                .find(|d| d.is_default)
                .or_else(|| self.input_devices.first())
        {
            self.config.audio.input_device = Some(def.name.clone());
        }

        if self.config.audio.output_device.is_none() {
            // Prefer virtual cable (VB-CABLE) automatically if present so Discord/OBS routing is effortless.
            if let Some(vc) = self
                .output_devices
                .iter()
                .find(|d| aire_platform::is_virtual_cable_device(&d.name))
                .or_else(|| self.output_devices.iter().find(|d| d.is_default))
                .or_else(|| self.output_devices.first())
            {
                self.config.audio.output_device = Some(vc.name.clone());
            }
        }
    }

    pub fn start_audio(&mut self) {
        self.stop_audio_silent();
        match AudioEngine::start(
            self.config.audio.input_device.as_deref(),
            self.config.audio.output_device.as_deref(),
            self.config.audio.monitor_device.as_deref(),
            self.config.audio.sample_rate,
            self.config.audio.buffer_size,
            self.config.chain.clone(),
            self.config.audio.monitoring_enabled,
        ) {
            Ok(engine) => {
                self.analyzer.set_sample_rate(engine.sample_rate);
                self.telemetry.sample_rate = engine.sample_rate;
                self.telemetry.buffer_size = engine.buffer_size;
                self.telemetry.latency_ms =
                    Self::calc_latency_ms(engine.buffer_size, engine.sample_rate);
                self.engine = Some(engine);
                self.engine_status = EngineStatus::Live;
                self.notify("Audio engine started");
            }
            Err(first_err) => {
                tracing::warn!(%first_err, "failed to start saved audio devices, retrying defaults");
                match AudioEngine::start(
                    None,
                    None,
                    self.config.audio.monitor_device.as_deref(),
                    self.config.audio.sample_rate,
                    self.config.audio.buffer_size,
                    self.config.chain.clone(),
                    self.config.audio.monitoring_enabled,
                ) {
                    Ok(engine) => {
                        self.config.audio.input_device = Some(engine.input_name.clone());
                        self.config.audio.output_device = Some(engine.output_name.clone());
                        self.analyzer.set_sample_rate(engine.sample_rate);
                        self.telemetry.sample_rate = engine.sample_rate;
                        self.telemetry.buffer_size = engine.buffer_size;
                        self.telemetry.latency_ms =
                            Self::calc_latency_ms(engine.buffer_size, engine.sample_rate);
                        self.engine = Some(engine);
                        self.engine_status = EngineStatus::Live;
                        self.mark_dirty();
                        self.notify("Audio started on default devices");
                    }
                    Err(err) => {
                        tracing::warn!(%err, "failed to start default audio engine");
                        self.engine = None;
                        self.engine_status = EngineStatus::Error(err.to_string());
                        self.notify(format!("Audio error: {err}"));
                    }
                }
            }
        }
    }

    pub fn stop_audio(&mut self) {
        self.stop_audio_silent();
        self.engine_status = if self.config.ui.demo_mode {
            EngineStatus::Demo
        } else {
            EngineStatus::Idle
        };
        self.in_meter.reset();
        self.out_meter.reset();
        self.analyzer.reset();
        self.notify("Audio engine stopped");
    }

    fn stop_audio_silent(&mut self) {
        self.engine = None;
    }

    pub fn toggle_audio(&mut self) {
        if self.engine.is_some() {
            self.stop_audio();
        } else {
            self.start_audio();
        }
    }

    pub fn set_demo_mode(&mut self, enabled: bool) {
        self.config.ui.demo_mode = enabled;
        self.mark_dirty();
        if self.engine.is_none() {
            self.engine_status = if enabled {
                EngineStatus::Demo
            } else {
                EngineStatus::Idle
            };
        }
    }

    pub fn set_monitoring(&mut self, enabled: bool) {
        self.config.audio.monitoring_enabled = enabled;
        if let Some(engine) = &mut self.engine {
            engine.set_monitoring(enabled);
        }
        self.mark_dirty();
    }

    pub fn set_input_device(&mut self, name: String) {
        if self.config.audio.input_device.as_deref() == Some(name.as_str()) {
            return;
        }
        self.config.audio.input_device = Some(name);
        self.mark_dirty();
        if self.engine.is_some() {
            self.start_audio();
        }
    }

    pub fn set_output_device(&mut self, name: String) {
        if self.config.audio.output_device.as_deref() == Some(name.as_str()) {
            return;
        }
        self.config.audio.output_device = Some(name);
        self.mark_dirty();
        if self.engine.is_some() {
            self.start_audio();
        }
    }

    pub fn set_monitor_device(&mut self, name: Option<String>) {
        if self.config.audio.monitor_device == name {
            return;
        }
        self.config.audio.monitor_device = name;
        self.mark_dirty();
        if self.engine.is_some() {
            self.start_audio();
        }
    }

    pub fn all_presets(&self) -> Vec<Preset> {
        let mut presets = builtin_presets();
        presets.extend(self.config.user_presets.iter().cloned());
        presets
    }

    pub fn apply_preset_by_name(&mut self, name: &str) {
        if let Some(preset) = self.all_presets().into_iter().find(|p| p.name == name) {
            self.push_undo_snapshot();
            self.config.chain = preset.chain;
            self.config.active_preset = preset.name;
            self.selected_eq_band = self
                .selected_eq_band
                .min(self.config.chain.eq.bands.len().saturating_sub(1));
            self.sync_chain();
        }
    }

    pub fn cycle_preset(&mut self, delta: isize) {
        let presets = self.all_presets();
        if presets.is_empty() {
            return;
        }
        let idx = presets
            .iter()
            .position(|p| p.name == self.config.active_preset)
            .unwrap_or(0) as isize;
        let next = (idx + delta).rem_euclid(presets.len() as isize) as usize;
        let name = presets[next].name.clone();
        self.apply_preset_by_name(&name);
    }

    pub fn save_user_preset(&mut self, name: String, description: String) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let preset = Preset {
            name: trimmed.to_string(),
            description,
            chain: self.config.chain.clone(),
        };
        if let Some(existing) = self
            .config
            .user_presets
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(trimmed))
        {
            *existing = preset;
        } else {
            self.config.user_presets.push(preset);
        }
        self.config.active_preset = trimmed.to_string();
        self.mark_dirty();
        self.notify(format!("Saved preset \"{trimmed}\""));
    }

    pub fn delete_user_preset(&mut self, name: &str) {
        self.config.user_presets.retain(|p| p.name != name);
        self.mark_dirty();
    }

    pub fn push_undo_snapshot(&mut self) {
        if self.undo_stack.last() != Some(&self.config.chain) {
            self.undo_stack.push(self.config.chain.clone());
            if self.undo_stack.len() > MAX_UNDO_HISTORY {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.config.chain.clone());
            self.config.chain = prev;
            self.selected_eq_band = self
                .selected_eq_band
                .min(self.config.chain.eq.bands.len().saturating_sub(1));
            self.sync_chain();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.config.chain.clone());
            self.config.chain = next;
            self.selected_eq_band = self
                .selected_eq_band
                .min(self.config.chain.eq.bands.len().saturating_sub(1));
            self.sync_chain();
        }
    }

    pub fn toggle_ab(&mut self) {
        match self.active_slot {
            AbSlot::A => {
                self.slot_a = self.config.chain.clone();
                self.config.chain = self.slot_b.clone();
                self.active_slot = AbSlot::B;
            }
            AbSlot::B => {
                self.slot_b = self.config.chain.clone();
                self.config.chain = self.slot_a.clone();
                self.active_slot = AbSlot::A;
            }
        }
        self.selected_eq_band = self
            .selected_eq_band
            .min(self.config.chain.eq.bands.len().saturating_sub(1));
        self.sync_chain();
    }

    pub fn add_eq_band(&mut self, freq_hz: f32, gain_db: f32) {
        if self.config.chain.eq.bands.len() >= MAX_EQ_BANDS {
            self.notify("Maximum 32 EQ bands reached");
            return;
        }
        self.push_undo_snapshot();
        self.config.chain.eq.bands.push(
            EqBandParams {
                active: true,
                enabled: true,
                freq_hz,
                gain_db,
                ..EqBandParams::default()
            }
            .clamped(),
        );
        self.selected_eq_band = self.config.chain.eq.bands.len() - 1;
        self.sync_chain();
    }

    pub fn remove_selected_eq_band(&mut self) {
        if self.config.chain.eq.bands.len() <= 1 {
            return;
        }
        if self.selected_eq_band < self.config.chain.eq.bands.len() {
            self.push_undo_snapshot();
            self.config.chain.eq.bands.remove(self.selected_eq_band);
            self.selected_eq_band = self
                .selected_eq_band
                .min(self.config.chain.eq.bands.len() - 1);
            self.sync_chain();
        }
    }

    pub fn reorder_processor(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx == to_idx || from_idx >= 6 || to_idx >= 6 {
            return;
        }
        self.push_undo_snapshot();
        let mut order = self.config.chain.order;
        let item = order[from_idx];
        if from_idx < to_idx {
            for i in from_idx..to_idx {
                order[i] = order[i + 1];
            }
        } else {
            for i in (to_idx + 1..=from_idx).rev() {
                order[i] = order[i - 1];
            }
        }
        order[to_idx] = item;
        self.config.chain.order = order;
        self.sync_chain();
    }

    pub fn sync_chain(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.send_chain_update(&self.config.chain);
        }
        self.mark_dirty();
    }

    pub fn mark_dirty(&mut self) {
        self.dirty_config = true;
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    /// Periodic UI tick: updates telemetry (Live or Demo), handles disconnect, debounces saves.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        self.last_tick = now;

        if let Some((_, shown_at)) = &self.status_toast
            && now.duration_since(*shown_at) > Duration::from_secs(4)
        {
            self.status_toast = None;
        }

        if let Some(engine) = &mut self.engine {
            let m = engine.metrics();
            if m.stream_error || !m.active {
                self.engine = None;
                self.engine_status = EngineStatus::Error("Audio device disconnected".to_string());
                self.notify("Audio device disconnected");
                return;
            }
            self.fft_scratch.clear();
            engine.drain_fft_samples(&mut self.fft_scratch);
            if !self.fft_scratch.is_empty() {
                self.analyzer.push_samples(&self.fft_scratch);
            }
            let bins = self.analyzer.compute(0.35);
            self.telemetry.spectrum_db.copy_from_slice(bins);
            self.in_meter.update(m.in_peak_db, m.in_rms_db, dt);
            self.out_meter.update(m.out_peak_db, m.out_rms_db, dt);
            self.telemetry.in_meter = self.in_meter.reading();
            self.telemetry.out_meter = self.out_meter.reading();
            self.telemetry.comp_gr_db = m.comp_gr_db;
            self.telemetry.cpu_percent = self.telemetry.cpu_percent * 0.85 + m.cpu_percent * 0.15;
            self.telemetry.sample_rate = engine.sample_rate;
            if m.actual_block_frames > 0 {
                self.telemetry.buffer_size = m.actual_block_frames;
                let total_samples = m.actual_block_frames + m.ring_fill_samples;
                self.telemetry.latency_ms =
                    (total_samples as f32 / engine.sample_rate.max(8_000) as f32) * 1000.0;
            } else {
                self.telemetry.buffer_size = engine.buffer_size;
                self.telemetry.latency_ms =
                    Self::calc_latency_ms(engine.buffer_size, engine.sample_rate);
            }
        } else if self.config.ui.demo_mode {
            self.engine_status = EngineStatus::Demo;
            let (in_p, in_r, out_p, out_r) = self.demo_source.step(dt);
            self.telemetry
                .spectrum_db
                .copy_from_slice(&self.demo_source.bins);
            self.in_meter.update(in_p, in_r, dt);
            self.out_meter.update(out_p, out_r, dt);
            self.telemetry.in_meter = self.in_meter.reading();
            self.telemetry.out_meter = self.out_meter.reading();
            self.telemetry.comp_gr_db = -3.2;
            self.telemetry.cpu_percent = 3.0;
            self.telemetry.sample_rate = self.config.audio.sample_rate;
            self.telemetry.buffer_size = self.config.audio.buffer_size;
            self.telemetry.latency_ms =
                Self::calc_latency_ms(self.config.audio.buffer_size, self.config.audio.sample_rate);
        } else {
            self.in_meter.update(-60.0, -60.0, dt);
            self.out_meter.update(-60.0, -60.0, dt);
            self.telemetry.in_meter = self.in_meter.reading();
            self.telemetry.out_meter = self.out_meter.reading();
            self.telemetry.spectrum_db.fill(-60.0);
            self.telemetry.comp_gr_db = 0.0;
            self.telemetry.cpu_percent = 0.0;
        }

        if self.dirty_config && now.duration_since(self.last_save) > Duration::from_millis(600) {
            if let Err(err) = self.config.save_default() {
                tracing::warn!(%err, "failed to persist config");
            }
            self.dirty_config = false;
            self.last_save = now;
        }
    }

    pub fn flush_config(&mut self) {
        if self.dirty_config {
            let _ = self.config.save_default();
            self.dirty_config = false;
        }
    }
}
