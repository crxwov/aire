//! Spectral analysis (`rustfft`) and peak/RMS level meters for `aire.`.

use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

pub const DEFAULT_FFT_SIZE: usize = 2048;
pub const SPECTRUM_BINS: usize = 256;
pub const MIN_FREQ_HZ: f32 = 20.0;
pub const MAX_FREQ_HZ: f32 = 20_000.0;

/// Snapshot of a single peak/RMS/peak-hold meter channel (all values in dBFS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterReading {
    pub peak_db: f32,
    pub rms_db: f32,
    pub peak_hold_db: f32,
}

impl Default for MeterReading {
    fn default() -> Self {
        Self {
            peak_db: -60.0,
            rms_db: -60.0,
            peak_hold_db: -60.0,
        }
    }
}

/// Smooths raw peak/RMS readings with fast attack and controlled release / peak-hold decay.
#[derive(Debug, Clone, Default)]
pub struct LevelMeter {
    reading: MeterReading,
    hold_frames: u32,
}

impl LevelMeter {
    pub fn reading(&self) -> MeterReading {
        self.reading
    }

    pub fn update(&mut self, raw_peak_db: f32, raw_rms_db: f32, dt_sec: f32) {
        let dt = dt_sec.clamp(0.001, 0.25);
        let decay = dt * 28.0; // ~28 dB/s release

        if raw_peak_db >= self.reading.peak_db {
            self.reading.peak_db = raw_peak_db.clamp(-60.0, 6.0);
        } else {
            self.reading.peak_db = (self.reading.peak_db - decay).max(raw_peak_db.max(-60.0));
        }

        if raw_rms_db >= self.reading.rms_db {
            self.reading.rms_db = raw_rms_db.clamp(-60.0, 6.0);
        } else {
            self.reading.rms_db = (self.reading.rms_db - decay * 0.75).max(raw_rms_db.max(-60.0));
        }

        if self.reading.peak_db >= self.reading.peak_hold_db {
            self.reading.peak_hold_db = self.reading.peak_db;
            self.hold_frames = 35;
        } else if self.hold_frames > 0 {
            self.hold_frames -= 1;
        } else {
            self.reading.peak_hold_db = (self.reading.peak_hold_db - decay * 0.45).max(-60.0);
        }
    }

    pub fn reset(&mut self) {
        self.reading = MeterReading::default();
        self.hold_frames = 0;
    }
}

/// Real-time-friendly FFT spectrum analyzer executed on the UI/analysis thread.
pub struct SpectrumAnalyzer {
    fft: Arc<dyn Fft<f32>>,
    fft_size: usize,
    sample_rate: f32,
    window: Vec<f32>,
    ring: Vec<f32>,
    write_pos: usize,
    fft_buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    magnitudes_db: Vec<f32>,
}

impl std::fmt::Debug for SpectrumAnalyzer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpectrumAnalyzer")
            .field("fft_size", &self.fft_size)
            .field("sample_rate", &self.sample_rate)
            .field("bins", &self.magnitudes_db.len())
            .finish()
    }
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32, fft_size: usize) -> Self {
        let size = fft_size.max(256).next_power_of_two();
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(size);
        let scratch_len = fft.get_inplace_scratch_len();
        let window: Vec<f32> = (0..size)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (size - 1) as f32).cos()))
            .collect();
        Self {
            fft,
            fft_size: size,
            sample_rate: sample_rate.max(8_000) as f32,
            window,
            ring: vec![0.0; size],
            write_pos: 0,
            fft_buf: vec![Complex::new(0.0, 0.0); size],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            magnitudes_db: vec![-60.0; SPECTRUM_BINS],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(8_000) as f32;
    }

    pub fn push_samples(&mut self, samples: &[f32]) {
        let n = self.fft_size;
        for &s in samples {
            self.ring[self.write_pos] = if s.is_finite() { s } else { 0.0 };
            self.write_pos = (self.write_pos + 1) % n;
        }
    }

    /// Run FFT on the latest ring window and update log-spaced display bins (dBFS).
    pub fn compute(&mut self, smoothing: f32) -> &[f32] {
        let n = self.fft_size;
        let window_sum: f32 = self.window.iter().sum::<f32>().max(1.0);
        let scale = 2.0 / window_sum;

        for i in 0..n {
            let idx = (self.write_pos + i) % n;
            self.fft_buf[i] = Complex::new(self.ring[idx] * self.window[i], 0.0);
        }

        self.fft
            .process_with_scratch(&mut self.fft_buf, &mut self.scratch);

        let nyquist_bin = n / 2;
        let log_min = MIN_FREQ_HZ.ln();
        let log_max = MAX_FREQ_HZ.ln();
        let alpha = smoothing.clamp(0.05, 0.95);

        for out_idx in 0..self.magnitudes_db.len() {
            let t0 = out_idx as f32 / self.magnitudes_db.len() as f32;
            let t1 = (out_idx + 1) as f32 / self.magnitudes_db.len() as f32;
            let f0 = (log_min + t0 * (log_max - log_min)).exp();
            let f1 = (log_min + t1 * (log_max - log_min)).exp();

            let b0 = ((f0 * n as f32 / self.sample_rate) as usize).clamp(1, nyquist_bin - 1);
            let b1 =
                ((f1 * n as f32 / self.sample_rate).ceil() as usize).clamp(b0 + 1, nyquist_bin);

            let mut max_mag = 0.0_f32;
            for c in &self.fft_buf[b0..b1] {
                let mag = c.norm() * scale;
                if mag > max_mag {
                    max_mag = mag;
                }
            }

            let db = if max_mag <= 1e-6 {
                -60.0
            } else {
                (20.0 * max_mag.log10()).clamp(-60.0, 12.0)
            };

            let prev = self.magnitudes_db[out_idx];
            // Faster attack, smoother decay for pleasing visual response.
            let k = if db > prev { 0.65 } else { alpha };
            self.magnitudes_db[out_idx] = prev + (db - prev) * k;
        }

        &self.magnitudes_db
    }

    pub fn bins(&self) -> &[f32] {
        &self.magnitudes_db
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_pos = 0;
        self.magnitudes_db.fill(-60.0);
    }
}

/// Convert linear amplitude to clamped dBFS for meters.
#[inline]
pub fn amp_to_meter_db(amp: f32) -> f32 {
    if amp <= 1e-6 || !amp.is_finite() {
        -60.0
    } else {
        (20.0 * amp.log10()).clamp(-60.0, 6.0)
    }
}

/// Map a normalized bin index `[0, 1]` to logarithmic frequency `20..20000 Hz`.
#[inline]
pub fn norm_to_freq(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let log_min = MIN_FREQ_HZ.ln();
    let log_max = MAX_FREQ_HZ.ln();
    (log_min + t * (log_max - log_min)).exp()
}

/// Map a frequency in Hz to normalized logarithmic coordinate `[0, 1]`.
#[inline]
pub fn freq_to_norm(freq_hz: f32) -> f32 {
    let f = freq_hz.clamp(MIN_FREQ_HZ, MAX_FREQ_HZ);
    let log_min = MIN_FREQ_HZ.ln();
    let log_max = MAX_FREQ_HZ.ln();
    ((f.ln() - log_min) / (log_max - log_min)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_detects_1khz_sine_peak() {
        let sr = 48_000;
        let mut analyzer = SpectrumAnalyzer::new(sr, 2048);
        let samples: Vec<f32> = (0..4096)
            .map(|i| 0.5 * (2.0 * PI * 1000.0 * i as f32 / sr as f32).sin())
            .collect();
        analyzer.push_samples(&samples);
        for _ in 0..6 {
            analyzer.compute(0.95);
        }
        let bins = analyzer.bins();
        let (peak_idx, &peak_db) = bins
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let peak_freq = norm_to_freq(peak_idx as f32 / bins.len() as f32);
        assert!(
            (peak_freq - 1000.0).abs() < 120.0,
            "expected peak near 1000 Hz, got {peak_freq:.1} Hz ({peak_db:.1} dB)"
        );
        assert!(peak_db > -12.0);
    }

    #[test]
    fn meter_peak_hold_and_freq_roundtrip() {
        let mut meter = LevelMeter::default();
        meter.update(-6.0, -12.0, 0.016);
        assert!(meter.reading().peak_db >= -6.1);
        assert!(meter.reading().peak_hold_db >= -6.1);

        let f = 280.0;
        let back = norm_to_freq(freq_to_norm(f));
        assert!((back - f).abs() < 0.5);
    }
}
