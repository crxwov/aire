use crate::biquad::{BiquadCoeffs, BiquadState, FilterType};
use crate::processor::{AudioProcessor, ProcessSpec, db_to_linear, linear_to_db, sanitize_sample};

/// Maximum number of parametric EQ bands (fixed-size for zero real-time allocations).
pub const MAX_EQ_BANDS: usize = 32;

/// Parameters for a single parametric EQ band.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EqBandParams {
    pub active: bool,
    pub enabled: bool,
    pub filter_type: FilterType,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
    pub dynamic: bool,
    pub solo: bool,
}

impl Default for EqBandParams {
    fn default() -> Self {
        Self {
            active: false,
            enabled: true,
            filter_type: FilterType::Bell,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
            dynamic: false,
            solo: false,
        }
    }
}

impl EqBandParams {
    pub fn clamped(mut self) -> Self {
        self.freq_hz = self.freq_hz.clamp(20.0, 20_000.0);
        self.gain_db = self.gain_db.clamp(-24.0, 18.0);
        self.q = self.q.clamp(0.15, 18.0);
        self
    }
}

/// Complete parametric EQ parameter block.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EqParams {
    pub bypassed: bool,
    pub bands: Vec<EqBandParams>,
}

impl Default for EqParams {
    fn default() -> Self {
        Self::clean_vocal()
    }
}

impl EqParams {
    /// Default musical "Clean vocal" curve inspired by the Studio reference.
    pub fn clean_vocal() -> Self {
        Self {
            bypassed: false,
            bands: vec![
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::HighPass,
                    freq_hz: 75.0,
                    gain_db: 0.0,
                    q: 0.71,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::Bell,
                    freq_hz: 280.0,
                    gain_db: -3.0,
                    q: 1.40,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::Bell,
                    freq_hz: 900.0,
                    gain_db: -0.8,
                    q: 1.20,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::Bell,
                    freq_hz: 3_600.0,
                    gain_db: 3.2,
                    q: 0.85,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::HighShelf,
                    freq_hz: 9_500.0,
                    gain_db: 4.5,
                    q: 0.71,
                    dynamic: false,
                    solo: false,
                },
            ],
        }
    }

    pub fn flat() -> Self {
        Self {
            bypassed: false,
            bands: vec![
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::HighPass,
                    freq_hz: 60.0,
                    gain_db: 0.0,
                    q: 0.71,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::Bell,
                    freq_hz: 250.0,
                    gain_db: 0.0,
                    q: 1.0,
                    dynamic: false,
                    solo: false,
                },
                EqBandParams {
                    active: true,
                    enabled: true,
                    filter_type: FilterType::HighShelf,
                    freq_hz: 8_000.0,
                    gain_db: 0.0,
                    q: 0.71,
                    dynamic: false,
                    solo: false,
                },
            ],
        }
    }

    /// Evaluate the exact composite magnitude response (in dB) at `freq_hz`.
    pub fn magnitude_db_at(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        let mut total_db = 0.0_f32;
        for band in &self.bands {
            if !band.active || !band.enabled {
                continue;
            }
            let c = BiquadCoeffs::design(
                band.filter_type,
                sample_rate,
                band.freq_hz,
                band.gain_db,
                band.q,
            );
            total_db += c.magnitude_db_at(freq_hz, sample_rate);
        }
        total_db.clamp(-48.0, 24.0)
    }
}

#[derive(Debug, Clone, Copy)]
struct BandSlot {
    params: EqBandParams,
    coeffs: BiquadCoeffs,
    state: BiquadState,
    detect_coeffs: BiquadCoeffs,
    detect_state: BiquadState,
    env: f32,
}

impl Default for BandSlot {
    fn default() -> Self {
        Self {
            params: EqBandParams::default(),
            coeffs: BiquadCoeffs::IDENTITY,
            state: BiquadState::default(),
            detect_coeffs: BiquadCoeffs::IDENTITY,
            detect_state: BiquadState::default(),
            env: 0.0,
        }
    }
}

/// Real-time 32-band parametric equalizer with dynamic EQ and per-band solo.
#[derive(Debug, Clone)]
pub struct ParametricEqProcessor {
    bypassed: bool,
    sample_rate: u32,
    slots: [BandSlot; MAX_EQ_BANDS],
    active_count: usize,
    solo_coeffs: BiquadCoeffs,
    solo_state: BiquadState,
    solo_active: bool,
    dyn_attack: f32,
    dyn_release: f32,
}

impl Default for ParametricEqProcessor {
    fn default() -> Self {
        let mut eq = Self {
            bypassed: false,
            sample_rate: 48_000,
            slots: [BandSlot::default(); MAX_EQ_BANDS],
            active_count: 0,
            solo_coeffs: BiquadCoeffs::IDENTITY,
            solo_state: BiquadState::default(),
            solo_active: false,
            dyn_attack: 0.01,
            dyn_release: 0.001,
        };
        eq.prepare(ProcessSpec::default());
        eq.apply_params(&EqParams::default());
        eq
    }
}

impl ParametricEqProcessor {
    pub fn apply_params(&mut self, params: &EqParams) {
        self.apply_rt_bands(params.bypassed, &params.bands);
    }

    /// Allocation-free update path for real-time audio callbacks.
    pub fn apply_rt_bands(&mut self, bypassed: bool, bands: &[EqBandParams]) {
        self.bypassed = bypassed;
        self.active_count = bands.len().min(MAX_EQ_BANDS);
        let sr = self.sample_rate as f32;
        self.solo_active = false;

        for i in 0..MAX_EQ_BANDS {
            if i < self.active_count {
                let p = bands[i].clamped();
                let changed_filter = self.slots[i].params.filter_type != p.filter_type
                    || (self.slots[i].params.freq_hz - p.freq_hz).abs() > 0.01
                    || (self.slots[i].params.gain_db - p.gain_db).abs() > 0.001
                    || (self.slots[i].params.q - p.q).abs() > 0.001;
                self.slots[i].params = p;
                if changed_filter || !p.active || !p.enabled {
                    self.slots[i].coeffs = if p.active && p.enabled {
                        BiquadCoeffs::design(p.filter_type, sr, p.freq_hz, p.gain_db, p.q)
                    } else {
                        BiquadCoeffs::IDENTITY
                    };
                    self.slots[i].detect_coeffs =
                        BiquadCoeffs::bandpass(sr, p.freq_hz, p.q.max(0.7));
                }
                if p.active && p.enabled && p.solo && !self.solo_active {
                    self.solo_active = true;
                    self.solo_coeffs = BiquadCoeffs::bandpass(sr, p.freq_hz, p.q.max(0.8));
                }
            } else {
                self.slots[i].params.active = false;
                self.slots[i].coeffs = BiquadCoeffs::IDENTITY;
            }
        }
    }

    pub fn magnitude_db_at(&self, freq_hz: f32) -> f32 {
        let sr = self.sample_rate as f32;
        let mut total = 0.0_f32;
        for slot in &self.slots[..self.active_count] {
            if slot.params.active && slot.params.enabled {
                total += slot.coeffs.magnitude_db_at(freq_hz, sr);
            }
        }
        total.clamp(-48.0, 24.0)
    }
}

impl AudioProcessor for ParametricEqProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        let sr = self.sample_rate as f32;
        self.dyn_attack = 1.0 - (-1.0 / (0.008 * sr)).exp();
        self.dyn_release = 1.0 - (-1.0 / (0.120 * sr)).exp();
        for slot in &mut self.slots {
            if slot.params.active && slot.params.enabled {
                slot.coeffs = BiquadCoeffs::design(
                    slot.params.filter_type,
                    sr,
                    slot.params.freq_hz,
                    slot.params.gain_db,
                    slot.params.q,
                );
                slot.detect_coeffs =
                    BiquadCoeffs::bandpass(sr, slot.params.freq_hz, slot.params.q.max(0.7));
            }
            slot.state.reset();
            slot.detect_state.reset();
            slot.env = 0.0;
        }
        self.solo_state.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.bypassed {
            return;
        }
        if self.solo_active {
            for sample in buffer.iter_mut() {
                *sample =
                    sanitize_sample(self.solo_state.process_sample(*sample, &self.solo_coeffs));
            }
            return;
        }

        let atk = self.dyn_attack;
        let rel = self.dyn_release;
        for sample in buffer.iter_mut() {
            let mut x = *sample;
            for slot in &mut self.slots[..self.active_count] {
                if !slot.params.active || !slot.params.enabled {
                    continue;
                }
                if slot.params.dynamic {
                    let side = slot
                        .detect_state
                        .process_sample(x, &slot.detect_coeffs)
                        .abs();
                    let coeff = if side > slot.env { atk } else { rel };
                    slot.env += (side - slot.env) * coeff;
                    let level_db = linear_to_db(slot.env);
                    // Dynamic attenuation when band energy crosses -26 dBFS.
                    let excess = (level_db + 26.0).max(0.0);
                    let mod_db = (excess * 0.45).min(slot.params.gain_db.abs().max(6.0));
                    let filtered = slot.state.process_sample(x, &slot.coeffs);
                    let dyn_gain = if slot.params.gain_db >= 0.0 {
                        db_to_linear(-mod_db * 0.5)
                    } else {
                        db_to_linear(-mod_db * 0.35)
                    };
                    x = x + (filtered - x) * dyn_gain;
                } else {
                    x = slot.state.process_sample(x, &slot.coeffs);
                }
            }
            *sample = sanitize_sample(x);
        }
    }

    fn reset(&mut self) {
        for slot in &mut self.slots {
            slot.state.reset();
            slot.detect_state.reset();
            slot.env = 0.0;
        }
        self.solo_state.reset();
    }

    fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}
