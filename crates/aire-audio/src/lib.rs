//! Lock-free real-time audio I/O powered by CPAL and `rtrb` SPSC ring buffers.
//!
//! Real-time callbacks strictly avoid heap allocations, mutexes, blocking I/O, and logging.

pub mod vmic;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use aire_analyzer::amp_to_meter_db;
use aire_dsp::{DspChain, ProcessSpec, RtChainSnapshot, SignalChainParams};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use thiserror::Error;

const MAX_RT_BLOCK: usize = 4096;
const RING_CAPACITY: usize = 16_384;
const CMD_CAPACITY: usize = 32;
const FFT_RING_CAPACITY: usize = 16_384;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("no audio input device available")]
    NoInputDevice,
    #[error("no audio output device available")]
    NoOutputDevice,
    #[error("device not found: {0}")]
    DeviceNotFound(String),
    #[error("failed to query device configuration: {0}")]
    DeviceConfig(String),
    #[error("unsupported sample format: {0:?}")]
    UnsupportedFormat(SampleFormat),
    #[error("failed to build audio stream: {0}")]
    BuildStream(String),
    #[error("failed to start audio stream: {0}")]
    PlayStream(String),
}

/// Lightweight description of a system audio device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

/// Lock-free commands sent from the UI thread to the real-time DSP thread.
/// Every variant is `Copy`/stack-only so nothing is ever freed on the audio thread.
#[derive(Debug, Clone, Copy)]
#[allow(clippy::large_enum_variant)]
pub enum DspCommand {
    UpdateChain(RtChainSnapshot),
    SetMonitoring(bool),
    ResetDsp,
}

/// Atomic telemetry written by the audio callback and polled by the UI.
#[derive(Debug)]
pub struct AudioTelemetryAtomics {
    pub in_peak_db: AtomicU32,
    pub in_rms_db: AtomicU32,
    pub out_peak_db: AtomicU32,
    pub out_rms_db: AtomicU32,
    pub cpu_percent: AtomicU32,
    pub comp_gr_db: AtomicU32,
    pub actual_block_frames: AtomicU32,
    pub ring_fill_samples: AtomicU32,
    pub stream_error: AtomicBool,
    pub active: AtomicBool,
    pub monitoring: AtomicBool,
}

impl Default for AudioTelemetryAtomics {
    fn default() -> Self {
        Self {
            in_peak_db: AtomicU32::new((-60.0_f32).to_bits()),
            in_rms_db: AtomicU32::new((-60.0_f32).to_bits()),
            out_peak_db: AtomicU32::new((-60.0_f32).to_bits()),
            out_rms_db: AtomicU32::new((-60.0_f32).to_bits()),
            cpu_percent: AtomicU32::new(0.0_f32.to_bits()),
            comp_gr_db: AtomicU32::new(0.0_f32.to_bits()),
            actual_block_frames: AtomicU32::new(0),
            ring_fill_samples: AtomicU32::new(0),
            stream_error: AtomicBool::new(false),
            active: AtomicBool::new(false),
            monitoring: AtomicBool::new(true),
        }
    }
}

/// Enumerate available input devices via the default CPAL host.
pub fn list_input_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().map(|d| d.to_string());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        let name = dev.to_string();
        let is_default = default_name.as_deref() == Some(name.as_str());
        out.push(AudioDeviceInfo { name, is_default });
    }
    out
}

/// Enumerate available output devices via the default CPAL host.
pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_output_device().map(|d| d.to_string());
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        let name = dev.to_string();
        let is_default = default_name.as_deref() == Some(name.as_str());
        out.push(AudioDeviceInfo { name, is_default });
    }
    out
}

/// Active audio runtime telemetry read on the UI thread.
#[derive(Debug, Clone, Copy)]
pub struct AudioMetricsSnapshot {
    pub in_peak_db: f32,
    pub in_rms_db: f32,
    pub out_peak_db: f32,
    pub out_rms_db: f32,
    pub cpu_percent: f32,
    pub comp_gr_db: f32,
    pub actual_block_frames: u32,
    pub ring_fill_samples: u32,
    pub stream_error: bool,
    pub active: bool,
}

/// Active real-time audio engine owning input, primary output, and optional Voice Mirror streams.
pub struct AudioEngine {
    _input_stream: Stream,
    _output_stream: Stream,
    _monitor_stream: Option<Stream>,
    _vmic_bridge: Option<vmic::VmicBridge>,
    cmd_tx: Producer<DspCommand>,
    fft_rx: Consumer<f32>,
    telemetry: Arc<AudioTelemetryAtomics>,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub input_name: String,
    pub output_name: String,
    pub monitor_name: Option<String>,
}

impl std::fmt::Debug for AudioEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioEngine")
            .field("sample_rate", &self.sample_rate)
            .field("buffer_size", &self.buffer_size)
            .field("input_name", &self.input_name)
            .field("output_name", &self.output_name)
            .finish()
    }
}

impl AudioEngine {
    /// Start live capture -> DSP -> output routing (+ optional Voice Mirror headphones loop).
    pub fn start(
        input_device_name: Option<&str>,
        output_device_name: Option<&str>,
        monitor_device_name: Option<&str>,
        preferred_sample_rate: u32,
        preferred_buffer_size: u32,
        initial_chain: SignalChainParams,
        monitoring_enabled: bool,
    ) -> Result<Self, AudioError> {
        let host = cpal::default_host();

        let input_device = resolve_input_device(&host, input_device_name)?;
        let output_device = resolve_output_device(&host, output_device_name)?;
        let input_name = input_device.to_string();
        let output_name = output_device.to_string();

        let in_default = input_device
            .default_input_config()
            .map_err(|e| AudioError::DeviceConfig(e.to_string()))?;
        let out_default = output_device
            .default_output_config()
            .map_err(|e| AudioError::DeviceConfig(e.to_string()))?;

        let sample_rate = preferred_sample_rate
            .max(8_000)
            .min(out_default.sample_rate().max(in_default.sample_rate()));
        let use_sr = if out_default.sample_rate() == sample_rate {
            sample_rate
        } else {
            out_default.sample_rate()
        };

        let in_channels = in_default.channels().max(1);
        let out_channels = out_default.channels().max(1);
        let buffer_size = preferred_buffer_size.clamp(64, 2048);

        let in_config_fixed = StreamConfig {
            channels: in_channels,
            sample_rate: in_default.sample_rate(),
            buffer_size: BufferSize::Fixed(buffer_size),
        };
        let out_config_fixed = StreamConfig {
            channels: out_channels,
            sample_rate: use_sr,
            buffer_size: BufferSize::Fixed(buffer_size),
        };
        let in_config_default = StreamConfig {
            channels: in_channels,
            sample_rate: in_default.sample_rate(),
            buffer_size: BufferSize::Default,
        };
        let out_config_default = StreamConfig {
            channels: out_channels,
            sample_rate: use_sr,
            buffer_size: BufferSize::Default,
        };

        let (in_tx, in_rx) = RingBuffer::<f32>::new(RING_CAPACITY);
        let (cmd_tx, cmd_rx) = RingBuffer::<DspCommand>::new(CMD_CAPACITY);
        let (fft_tx, fft_rx) = RingBuffer::<f32>::new(FFT_RING_CAPACITY);
        let (mirror_tx, mirror_rx) = RingBuffer::<f32>::new(RING_CAPACITY);

        let (vmic_bridge, vmic_tx) = match vmic::VmicBridge::try_start(use_sr) {
            Some((bridge, tx)) => (Some(bridge), Some(tx)),
            None => (None, None),
        };

        let telemetry = Arc::new(AudioTelemetryAtomics::default());
        telemetry
            .monitoring
            .store(monitoring_enabled, Ordering::Relaxed);
        telemetry.active.store(true, Ordering::Relaxed);

        let in_format = in_default.sample_format();
        let out_format = out_default.sample_format();
        let in_ratio = in_default.sample_rate() as f32 / use_sr as f32;

        let input_stream = match build_input_stream(
            &input_device,
            &in_config_fixed,
            in_format,
            in_tx,
            Arc::clone(&telemetry),
        ) {
            Ok(s) => s,
            Err(_) => {
                // Device rejected BufferSize::Fixed; create a fresh ring and retry with Default.
                let (in_tx_fb, in_rx_fb) = RingBuffer::<f32>::new(RING_CAPACITY);
                let _ = in_rx;
                return Self::start_with_configs(
                    input_device,
                    output_device,
                    input_name,
                    output_name,
                    monitor_device_name,
                    &host,
                    in_config_default,
                    out_config_default,
                    in_format,
                    out_format,
                    use_sr,
                    buffer_size,
                    in_ratio,
                    in_tx_fb,
                    in_rx_fb,
                    initial_chain,
                    monitoring_enabled,
                );
            }
        };

        let mut chain = DspChain::new();
        chain.prepare(ProcessSpec {
            sample_rate: use_sr,
            max_block_size: MAX_RT_BLOCK,
            channels: 1,
        });
        chain.apply_params(&initial_chain);

        let output_stream = match build_output_stream(
            &output_device,
            &out_config_fixed,
            out_format,
            in_rx,
            cmd_rx,
            fft_tx,
            mirror_tx,
            vmic_tx,
            chain,
            Arc::clone(&telemetry),
            in_ratio,
        ) {
            Ok(s) => s,
            Err(_) => {
                let (in_tx_fb, in_rx_fb) = RingBuffer::<f32>::new(RING_CAPACITY);
                return Self::start_with_configs(
                    input_device,
                    output_device,
                    input_name,
                    output_name,
                    monitor_device_name,
                    &host,
                    in_config_default,
                    out_config_default,
                    in_format,
                    out_format,
                    use_sr,
                    buffer_size,
                    in_ratio,
                    in_tx_fb,
                    in_rx_fb,
                    initial_chain,
                    monitoring_enabled,
                );
            }
        };

        // Optional Voice Mirror stream: sends processed voice to user's headphones/speakers
        // independently of the primary output (e.g. VB-CABLE).
        let (monitor_stream, monitor_name) =
            match resolve_monitor_device(&host, monitor_device_name, &output_name) {
                Some(mon_dev) => {
                    let m_name = mon_dev.to_string();
                    match mon_dev.default_output_config() {
                        Ok(mon_default) => {
                            let mon_config = StreamConfig {
                                channels: mon_default.channels().max(1),
                                sample_rate: mon_default.sample_rate(),
                                buffer_size: BufferSize::Default,
                            };
                            let mon_ratio = use_sr as f32 / mon_default.sample_rate() as f32;
                            match build_monitor_stream(
                                &mon_dev,
                                &mon_config,
                                mon_default.sample_format(),
                                mirror_rx,
                                Arc::clone(&telemetry),
                                mon_ratio,
                            ) {
                                Ok(s) => match s.play() {
                                    Ok(()) => (Some(s), Some(m_name)),
                                    Err(_) => (None, None),
                                },
                                Err(_) => (None, None),
                            }
                        }
                        Err(_) => (None, None),
                    }
                }
                None => (None, None),
            };

        input_stream
            .play()
            .map_err(|e| AudioError::PlayStream(e.to_string()))?;
        output_stream
            .play()
            .map_err(|e| AudioError::PlayStream(e.to_string()))?;

        Ok(Self {
            _input_stream: input_stream,
            _output_stream: output_stream,
            _monitor_stream: monitor_stream,
            _vmic_bridge: vmic_bridge,
            cmd_tx,
            fft_rx,
            telemetry,
            sample_rate: use_sr,
            buffer_size,
            input_name,
            output_name,
            monitor_name,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn start_with_configs(
        input_device: cpal::Device,
        output_device: cpal::Device,
        input_name: String,
        output_name: String,
        monitor_device_name: Option<&str>,
        host: &cpal::Host,
        in_config: StreamConfig,
        out_config: StreamConfig,
        in_format: SampleFormat,
        out_format: SampleFormat,
        use_sr: u32,
        buffer_size: u32,
        in_ratio: f32,
        in_tx: Producer<f32>,
        in_rx: Consumer<f32>,
        initial_chain: SignalChainParams,
        monitoring_enabled: bool,
    ) -> Result<Self, AudioError> {
        let (cmd_tx, cmd_rx) = RingBuffer::<DspCommand>::new(CMD_CAPACITY);
        let (fft_tx, fft_rx) = RingBuffer::<f32>::new(FFT_RING_CAPACITY);
        let (mirror_tx, mirror_rx) = RingBuffer::<f32>::new(RING_CAPACITY);
        let (vmic_bridge, vmic_tx) = match vmic::VmicBridge::try_start(use_sr) {
            Some((bridge, tx)) => (Some(bridge), Some(tx)),
            None => (None, None),
        };
        let telemetry = Arc::new(AudioTelemetryAtomics::default());
        telemetry
            .monitoring
            .store(monitoring_enabled, Ordering::Relaxed);
        telemetry.active.store(true, Ordering::Relaxed);
        let input_stream = build_input_stream(
            &input_device,
            &in_config,
            in_format,
            in_tx,
            Arc::clone(&telemetry),
        )?;
        let mut chain = DspChain::new();
        chain.prepare(ProcessSpec {
            sample_rate: use_sr,
            max_block_size: MAX_RT_BLOCK,
            channels: 1,
        });
        chain.apply_params(&initial_chain);
        let output_stream = build_output_stream(
            &output_device,
            &out_config,
            out_format,
            in_rx,
            cmd_rx,
            fft_tx,
            mirror_tx,
            vmic_tx,
            chain,
            Arc::clone(&telemetry),
            in_ratio,
        )?;
        let (monitor_stream, monitor_name) =
            match resolve_monitor_device(host, monitor_device_name, &output_name) {
                Some(mon_dev) => {
                    let m_name = mon_dev.to_string();
                    match mon_dev.default_output_config() {
                        Ok(mon_default) => {
                            let mon_config = StreamConfig {
                                channels: mon_default.channels().max(1),
                                sample_rate: mon_default.sample_rate(),
                                buffer_size: BufferSize::Default,
                            };
                            let mon_ratio = use_sr as f32 / mon_default.sample_rate() as f32;
                            match build_monitor_stream(
                                &mon_dev,
                                &mon_config,
                                mon_default.sample_format(),
                                mirror_rx,
                                Arc::clone(&telemetry),
                                mon_ratio,
                            ) {
                                Ok(s) => match s.play() {
                                    Ok(()) => (Some(s), Some(m_name)),
                                    Err(_) => (None, None),
                                },
                                Err(_) => (None, None),
                            }
                        }
                        Err(_) => (None, None),
                    }
                }
                None => (None, None),
            };
        input_stream
            .play()
            .map_err(|e| AudioError::PlayStream(e.to_string()))?;
        output_stream
            .play()
            .map_err(|e| AudioError::PlayStream(e.to_string()))?;
        Ok(Self {
            _input_stream: input_stream,
            _output_stream: output_stream,
            _monitor_stream: monitor_stream,
            _vmic_bridge: vmic_bridge,
            cmd_tx,
            fft_rx,
            telemetry,
            sample_rate: use_sr,
            buffer_size,
            input_name,
            output_name,
            monitor_name,
        })
    }

    pub fn send_chain_update(&mut self, params: &SignalChainParams) {
        let snap = RtChainSnapshot::from_params(params);
        let _ = self.cmd_tx.push(DspCommand::UpdateChain(snap));
    }

    pub fn set_monitoring(&mut self, enabled: bool) {
        self.telemetry.monitoring.store(enabled, Ordering::Relaxed);
        let _ = self.cmd_tx.push(DspCommand::SetMonitoring(enabled));
    }

    pub fn reset_dsp(&mut self) {
        let _ = self.cmd_tx.push(DspCommand::ResetDsp);
    }

    /// Drain available processed mono samples for FFT spectrum analysis.
    pub fn drain_fft_samples(&mut self, out: &mut Vec<f32>) {
        let avail = self.fft_rx.slots();
        for _ in 0..avail {
            if let Ok(s) = self.fft_rx.pop() {
                out.push(s);
            } else {
                break;
            }
        }
    }

    pub fn metrics(&self) -> AudioMetricsSnapshot {
        AudioMetricsSnapshot {
            in_peak_db: f32::from_bits(self.telemetry.in_peak_db.load(Ordering::Relaxed)),
            in_rms_db: f32::from_bits(self.telemetry.in_rms_db.load(Ordering::Relaxed)),
            out_peak_db: f32::from_bits(self.telemetry.out_peak_db.load(Ordering::Relaxed)),
            out_rms_db: f32::from_bits(self.telemetry.out_rms_db.load(Ordering::Relaxed)),
            cpu_percent: f32::from_bits(self.telemetry.cpu_percent.load(Ordering::Relaxed)),
            comp_gr_db: f32::from_bits(self.telemetry.comp_gr_db.load(Ordering::Relaxed)),
            actual_block_frames: self.telemetry.actual_block_frames.load(Ordering::Relaxed),
            ring_fill_samples: self.telemetry.ring_fill_samples.load(Ordering::Relaxed),
            stream_error: self.telemetry.stream_error.load(Ordering::Relaxed),
            active: self.telemetry.active.load(Ordering::Relaxed),
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.telemetry.active.store(false, Ordering::Relaxed);
    }
}

fn resolve_input_device(host: &cpal::Host, name: Option<&str>) -> Result<cpal::Device, AudioError> {
    if let Some(target) = name
        && let Ok(devices) = host.input_devices()
    {
        for dev in devices {
            if dev.to_string() == target {
                return Ok(dev);
            }
        }
    }
    host.default_input_device().ok_or(AudioError::NoInputDevice)
}

fn resolve_output_device(
    host: &cpal::Host,
    name: Option<&str>,
) -> Result<cpal::Device, AudioError> {
    if let Some(target) = name
        && let Ok(devices) = host.output_devices()
    {
        for dev in devices {
            if dev.to_string() == target {
                return Ok(dev);
            }
        }
    }
    host.default_output_device()
        .ok_or(AudioError::NoOutputDevice)
}

fn resolve_monitor_device(
    host: &cpal::Host,
    preferred_name: Option<&str>,
    primary_output_name: &str,
) -> Option<cpal::Device> {
    if let Some(target) = preferred_name
        && let Ok(devices) = host.output_devices()
    {
        for dev in devices {
            let name = dev.to_string();
            if name == target && name != primary_output_name {
                return Some(dev);
            }
        }
    }
    if let Some(def) = host.default_output_device()
        && def.to_string() != primary_output_name
    {
        return Some(def);
    }
    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            let name = dev.to_string();
            let lower = name.to_ascii_lowercase();
            if name != primary_output_name
                && !lower.contains("cable input")
                && !lower.contains("vb-audio")
            {
                return Some(dev);
            }
        }
    }
    None
}

fn build_input_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    mut tx: Producer<f32>,
    telemetry: Arc<AudioTelemetryAtomics>,
) -> Result<Stream, AudioError> {
    let channels = config.channels.max(1) as usize;
    let err_flag = Arc::clone(&telemetry);
    let err_fn = move |err: cpal::Error| {
        // Windows WASAPI emits non-fatal Xrun (DATA_DISCONTINUITY) on initial buffers.
        if matches!(err.kind(), cpal::ErrorKind::Xrun) {
            return;
        }
        err_flag.stream_error.store(true, Ordering::Relaxed);
        err_flag.active.store(false, Ordering::Relaxed);
    };
    let cfg = *config;
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            cfg,
            move |data: &[f32], _| {
                let inv = 1.0 / channels as f32;
                for frame in data.chunks_exact(channels) {
                    let mut sum = 0.0_f32;
                    for &s in frame {
                        sum += s;
                    }
                    let _ = tx.push(sum * inv);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            cfg,
            move |data: &[i16], _| {
                let inv = 1.0 / (channels as f32 * i16::MAX as f32);
                for frame in data.chunks_exact(channels) {
                    let mut sum = 0.0_f32;
                    for &s in frame {
                        sum += s as f32;
                    }
                    let _ = tx.push(sum * inv);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            cfg,
            move |data: &[i32], _| {
                let inv = 1.0 / (channels as f32 * i32::MAX as f32);
                for frame in data.chunks_exact(channels) {
                    let mut sum = 0.0_f32;
                    for &s in frame {
                        sum += s as f32;
                    }
                    let _ = tx.push(sum * inv);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            cfg,
            move |data: &[u16], _| {
                let inv = 1.0 / (channels as f32 * 32_768.0);
                for frame in data.chunks_exact(channels) {
                    let mut sum = 0.0_f32;
                    for &s in frame {
                        sum += s as f32 - 32_768.0;
                    }
                    let _ = tx.push(sum * inv);
                }
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::UnsupportedFormat(other)),
    };
    stream.map_err(|e| AudioError::BuildStream(e.to_string()))
}

struct OutputState {
    in_rx: Consumer<f32>,
    cmd_rx: Consumer<DspCommand>,
    fft_tx: Producer<f32>,
    mirror_tx: Producer<f32>,
    vmic_tx: Option<Producer<f32>>,
    chain: DspChain,
    telemetry: Arc<AudioTelemetryAtomics>,
    mono_buf: Box<[f32; MAX_RT_BLOCK]>,
    in_ratio: f32,
    resample_phase: f32,
    prev_in_sample: f32,
    last_in_sample: f32,
    sample_rate: u32,
}

impl OutputState {
    fn drain_commands(&mut self) {
        while let Ok(cmd) = self.cmd_rx.pop() {
            match cmd {
                DspCommand::UpdateChain(snap) => self.chain.apply_rt_snapshot(&snap),
                DspCommand::SetMonitoring(enabled) => {
                    self.telemetry.monitoring.store(enabled, Ordering::Relaxed);
                }
                DspCommand::ResetDsp => self.chain.reset(),
            }
        }
    }

    fn process_frames(&mut self, frames: usize) {
        let start = Instant::now();
        self.drain_commands();

        let n = frames.min(MAX_RT_BLOCK);
        let fill = self.in_rx.slots();
        let target_fill = (n * 2).clamp(256, 1024);

        // Hard trim extreme overflow so latency can never creep up to hundreds of ms.
        if fill > target_fill * 4 {
            let drop_count = fill - target_fill * 2;
            for _ in 0..drop_count {
                let _ = self.in_rx.pop();
            }
        }

        // Gentle clock-drift governor (±0.25%) keeps input ring near `target_fill`.
        let fill_after = self.in_rx.slots();
        let err = fill_after as f32 - target_fill as f32;
        let drift_corr = (err * 0.000_004).clamp(-0.0025, 0.0025);
        let step = (self.in_ratio + drift_corr).clamp(0.25, 4.0);

        let mut in_peak = 0.0_f32;
        let mut in_sq = 0.0_f32;

        // Pull mono samples with linear interpolation for clean 44.1 <-> 48 kHz conversion.
        for i in 0..n {
            let sample = if (step - 1.0).abs() < 0.000_05 {
                let s = self.in_rx.pop().unwrap_or(self.last_in_sample);
                self.prev_in_sample = self.last_in_sample;
                self.last_in_sample = s;
                s
            } else {
                self.resample_phase += step;
                while self.resample_phase >= 1.0 {
                    self.resample_phase -= 1.0;
                    self.prev_in_sample = self.last_in_sample;
                    self.last_in_sample = self.in_rx.pop().unwrap_or(self.last_in_sample);
                }
                self.prev_in_sample
                    + (self.last_in_sample - self.prev_in_sample) * self.resample_phase
            };
            let abs = sample.abs();
            if abs > in_peak {
                in_peak = abs;
            }
            in_sq += sample * sample;
            self.mono_buf[i] = sample;
        }

        self.telemetry
            .actual_block_frames
            .store(n as u32, Ordering::Relaxed);
        self.telemetry
            .ring_fill_samples
            .store(fill_after as u32, Ordering::Relaxed);

        self.chain.process_block(&mut self.mono_buf[..n]);

        let mut out_peak = 0.0_f32;
        let mut out_sq = 0.0_f32;
        for i in 0..n {
            let s = self.mono_buf[i];
            let abs = s.abs();
            if abs > out_peak {
                out_peak = abs;
            }
            out_sq += s * s;
            let _ = self.fft_tx.push(s);
            let _ = self.mirror_tx.push(s);
            if let Some(vmic_tx) = &mut self.vmic_tx {
                let _ = vmic_tx.push(s);
            }
        }

        let inv_n = if n > 0 { 1.0 / n as f32 } else { 0.0 };
        let in_rms = (in_sq * inv_n).sqrt();
        let out_rms = (out_sq * inv_n).sqrt();

        let elapsed_sec = start.elapsed().as_secs_f32();
        let budget_sec = (n.max(1) as f32) / self.sample_rate.max(8_000) as f32;
        let cpu = ((elapsed_sec / budget_sec) * 100.0).clamp(0.0, 100.0);

        self.telemetry
            .in_peak_db
            .store(amp_to_meter_db(in_peak).to_bits(), Ordering::Relaxed);
        self.telemetry
            .in_rms_db
            .store(amp_to_meter_db(in_rms).to_bits(), Ordering::Relaxed);
        self.telemetry
            .out_peak_db
            .store(amp_to_meter_db(out_peak).to_bits(), Ordering::Relaxed);
        self.telemetry
            .out_rms_db
            .store(amp_to_meter_db(out_rms).to_bits(), Ordering::Relaxed);
        self.telemetry
            .cpu_percent
            .store(cpu.to_bits(), Ordering::Relaxed);
        self.telemetry.comp_gr_db.store(
            self.chain.compressor.last_gain_reduction_db().to_bits(),
            Ordering::Relaxed,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn build_output_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    in_rx: Consumer<f32>,
    cmd_rx: Consumer<DspCommand>,
    fft_tx: Producer<f32>,
    mirror_tx: Producer<f32>,
    vmic_tx: Option<Producer<f32>>,
    chain: DspChain,
    telemetry: Arc<AudioTelemetryAtomics>,
    in_ratio: f32,
) -> Result<Stream, AudioError> {
    let channels = config.channels.max(1) as usize;
    let err_flag = Arc::clone(&telemetry);
    let err_fn = move |err: cpal::Error| {
        if matches!(err.kind(), cpal::ErrorKind::Xrun) {
            return;
        }
        err_flag.stream_error.store(true, Ordering::Relaxed);
        err_flag.active.store(false, Ordering::Relaxed);
    };

    let mut state = OutputState {
        in_rx,
        cmd_rx,
        fft_tx,
        mirror_tx,
        vmic_tx,
        chain,
        telemetry,
        mono_buf: Box::new([0.0; MAX_RT_BLOCK]),
        in_ratio,
        resample_phase: 0.0,
        prev_in_sample: 0.0,
        last_in_sample: 0.0,
        sample_rate: config.sample_rate,
    };

    // Primary output (e.g. VB-CABLE Input) ALWAYS carries the processed voice.
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream(
            *config,
            move |data: &mut [f32], _| {
                let frames = data.len() / channels;
                let mut offset = 0;
                while offset < frames {
                    let chunk = (frames - offset).min(MAX_RT_BLOCK);
                    state.process_frames(chunk);
                    for i in 0..chunk {
                        let s = state.mono_buf[i];
                        let base = (offset + i) * channels;
                        for ch in 0..channels {
                            data[base + ch] = s;
                        }
                    }
                    offset += chunk;
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            *config,
            move |data: &mut [i16], _| {
                let frames = data.len() / channels;
                let mut offset = 0;
                while offset < frames {
                    let chunk = (frames - offset).min(MAX_RT_BLOCK);
                    state.process_frames(chunk);
                    for i in 0..chunk {
                        let s = (state.mono_buf[i].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        let base = (offset + i) * channels;
                        for ch in 0..channels {
                            data[base + ch] = s;
                        }
                    }
                    offset += chunk;
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_output_stream(
            *config,
            move |data: &mut [i32], _| {
                let frames = data.len() / channels;
                let mut offset = 0;
                while offset < frames {
                    let chunk = (frames - offset).min(MAX_RT_BLOCK);
                    state.process_frames(chunk);
                    for i in 0..chunk {
                        let s = (state.mono_buf[i].clamp(-1.0, 1.0) * i32::MAX as f32) as i32;
                        let base = (offset + i) * channels;
                        for ch in 0..channels {
                            data[base + ch] = s;
                        }
                    }
                    offset += chunk;
                }
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::UnsupportedFormat(other)),
    };

    stream.map_err(|e| AudioError::BuildStream(e.to_string()))
}

fn build_monitor_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    mut rx: Consumer<f32>,
    telemetry: Arc<AudioTelemetryAtomics>,
    ratio: f32,
) -> Result<Stream, AudioError> {
    let channels = config.channels.max(1) as usize;
    let err_fn = move |_err: cpal::Error| {
        // Voice Mirror is optional; never kill the primary mic pipeline on monitor device issues.
    };
    let mut phase = 0.0_f32;
    let mut last = 0.0_f32;

    let stream = match format {
        SampleFormat::F32 => device.build_output_stream(
            *config,
            move |data: &mut [f32], _| {
                let enabled = telemetry.monitoring.load(Ordering::Relaxed);
                for frame in data.chunks_exact_mut(channels) {
                    let s = next_monitor_sample(&mut rx, ratio, &mut phase, &mut last, enabled);
                    for out in frame {
                        *out = s;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            *config,
            move |data: &mut [i16], _| {
                let enabled = telemetry.monitoring.load(Ordering::Relaxed);
                for frame in data.chunks_exact_mut(channels) {
                    let s = (next_monitor_sample(&mut rx, ratio, &mut phase, &mut last, enabled)
                        .clamp(-1.0, 1.0)
                        * i16::MAX as f32) as i16;
                    for out in frame {
                        *out = s;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_output_stream(
            *config,
            move |data: &mut [i32], _| {
                let enabled = telemetry.monitoring.load(Ordering::Relaxed);
                for frame in data.chunks_exact_mut(channels) {
                    let s = (next_monitor_sample(&mut rx, ratio, &mut phase, &mut last, enabled)
                        .clamp(-1.0, 1.0)
                        * i32::MAX as f32) as i32;
                    for out in frame {
                        *out = s;
                    }
                }
            },
            err_fn,
            None,
        ),
        other => return Err(AudioError::UnsupportedFormat(other)),
    };

    stream.map_err(|e| AudioError::BuildStream(e.to_string()))
}

#[inline]
fn next_monitor_sample(
    rx: &mut Consumer<f32>,
    ratio: f32,
    phase: &mut f32,
    last: &mut f32,
    enabled: bool,
) -> f32 {
    let sample = if (ratio - 1.0).abs() < 0.001 {
        rx.pop().unwrap_or(0.0)
    } else {
        *phase += ratio;
        while *phase >= 1.0 {
            *phase -= 1.0;
            *last = rx.pop().unwrap_or(*last);
        }
        *last
    };
    if enabled { sample } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires real local audio devices"]
    fn live_engine_survives_initial_wasapi_discontinuity() {
        let mut engine = AudioEngine::start(
            None,
            None,
            None,
            48_000,
            128,
            SignalChainParams::default(),
            false,
        )
        .expect("should start default audio engine");
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let m = engine.metrics();
        assert!(
            m.active && !m.stream_error,
            "engine died unexpectedly: {m:?} (in={}, out={}, mon={:?})",
            engine.input_name,
            engine.output_name,
            engine.monitor_name
        );
        let mut buf = Vec::new();
        engine.drain_fft_samples(&mut buf);
        assert!(
            !buf.is_empty(),
            "expected live FFT samples from output callback"
        );
    }
}
