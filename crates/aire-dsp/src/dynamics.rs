use crate::biquad::{BiquadCoeffs, BiquadState, FilterType};
use crate::processor::{AudioProcessor, ProcessSpec, db_to_linear, linear_to_db, sanitize_sample};

#[inline]
fn time_coeff(ms: f32, sample_rate: u32) -> f32 {
    let sr = sample_rate.max(8_000) as f32;
    let samples = (ms.max(0.1) * 0.001) * sr;
    1.0 - (-1.0 / samples).exp()
}

// ---------------------------------------------------------------------------
// Denoise (adaptive floor suppressor + gentle rumble HPF)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DenoiseParams {
    pub bypassed: bool,
    /// Reduction amount in `[0.0, 1.0]`.
    pub strength: f32,
    /// Floor threshold in dBFS below which suppression engages.
    pub threshold_db: f32,
    /// High-pass rumble filter cutoff in Hz.
    pub hpf_hz: f32,
}

impl Default for DenoiseParams {
    fn default() -> Self {
        Self {
            bypassed: false,
            strength: 0.45,
            threshold_db: -46.0,
            hpf_hz: 60.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DenoiseProcessor {
    params: DenoiseParams,
    sample_rate: u32,
    hpf_coeffs: BiquadCoeffs,
    hpf_state: BiquadState,
    env: f32,
    gain: f32,
    noise_floor: f32,
    atk: f32,
    rel: f32,
}

impl Default for DenoiseProcessor {
    fn default() -> Self {
        let mut p = Self {
            params: DenoiseParams::default(),
            sample_rate: 48_000,
            hpf_coeffs: BiquadCoeffs::IDENTITY,
            hpf_state: BiquadState::default(),
            env: 0.0,
            gain: 1.0,
            noise_floor: db_to_linear(-58.0),
            atk: 0.01,
            rel: 0.001,
        };
        p.prepare(ProcessSpec::default());
        p
    }
}

impl DenoiseProcessor {
    pub fn apply_params(&mut self, params: DenoiseParams) {
        let hpf_changed = (self.params.hpf_hz - params.hpf_hz).abs() > 0.5;
        self.params = DenoiseParams {
            bypassed: params.bypassed,
            strength: params.strength.clamp(0.0, 1.0),
            threshold_db: params.threshold_db.clamp(-80.0, -20.0),
            hpf_hz: params.hpf_hz.clamp(20.0, 200.0),
        };
        if hpf_changed {
            self.hpf_coeffs = BiquadCoeffs::design(
                FilterType::HighPass,
                self.sample_rate as f32,
                self.params.hpf_hz,
                0.0,
                0.707,
            );
        }
    }

    pub fn last_gain_db(&self) -> f32 {
        linear_to_db(self.gain)
    }
}

impl AudioProcessor for DenoiseProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.hpf_coeffs = BiquadCoeffs::design(
            FilterType::HighPass,
            self.sample_rate as f32,
            self.params.hpf_hz,
            0.0,
            0.707,
        );
        self.atk = time_coeff(4.0, self.sample_rate);
        self.rel = time_coeff(90.0, self.sample_rate);
        self.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.params.bypassed {
            return;
        }
        let max_atten_db = -24.0 * self.params.strength;
        let min_gain = db_to_linear(max_atten_db);
        let threshold_db = self.params.threshold_db;
        for sample in buffer.iter_mut() {
            let x = self.hpf_state.process_sample(*sample, &self.hpf_coeffs);
            let abs_x = x.abs();
            let c = if abs_x > self.env { self.atk } else { self.rel };
            self.env += (abs_x - self.env) * c;

            // Slow upward drift, fast downward tracking for adaptive floor estimation.
            if abs_x < self.noise_floor {
                self.noise_floor += (abs_x - self.noise_floor) * 0.01;
            } else {
                self.noise_floor += (abs_x - self.noise_floor) * 0.000_02;
            }

            let level_db = linear_to_db(self.env);
            let adaptive_thresh = threshold_db.max(linear_to_db(self.noise_floor) + 8.0);
            let target_gain = if level_db >= adaptive_thresh {
                1.0
            } else {
                let under = (adaptive_thresh - level_db).clamp(0.0, 18.0) / 18.0;
                1.0 - under * (1.0 - min_gain)
            };
            let gc = if target_gain > self.gain {
                self.atk
            } else {
                self.rel
            };
            self.gain += (target_gain - self.gain) * gc;
            *sample = sanitize_sample(x * self.gain);
        }
    }

    fn reset(&mut self) {
        self.hpf_state.reset();
        self.env = 0.0;
        self.gain = 1.0;
    }

    fn is_bypassed(&self) -> bool {
        self.params.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.params.bypassed = bypassed;
    }
}

// ---------------------------------------------------------------------------
// Noise Gate
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GateParams {
    pub bypassed: bool,
    pub threshold_db: f32,
    pub range_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

impl Default for GateParams {
    fn default() -> Self {
        Self {
            bypassed: false,
            threshold_db: -42.0,
            range_db: -36.0,
            attack_ms: 4.0,
            hold_ms: 60.0,
            release_ms: 140.0,
        }
    }
}

impl GateParams {
    pub fn transfer_output_db(&self, input_db: f32) -> f32 {
        if input_db >= self.threshold_db {
            input_db
        } else {
            let under = self.threshold_db - input_db;
            (input_db - under * 1.5).max(input_db + self.range_db)
        }
    }
}

#[derive(Debug, Clone)]
pub struct GateProcessor {
    params: GateParams,
    sample_rate: u32,
    env: f32,
    gain: f32,
    hold_remaining: usize,
    hold_samples: usize,
    atk: f32,
    rel: f32,
}

impl Default for GateProcessor {
    fn default() -> Self {
        let mut g = Self {
            params: GateParams::default(),
            sample_rate: 48_000,
            env: 0.0,
            gain: 1.0,
            hold_remaining: 0,
            hold_samples: 0,
            atk: 0.01,
            rel: 0.001,
        };
        g.prepare(ProcessSpec::default());
        g
    }
}

impl GateProcessor {
    pub fn apply_params(&mut self, params: GateParams) {
        self.params = GateParams {
            bypassed: params.bypassed,
            threshold_db: params.threshold_db.clamp(-80.0, 0.0),
            range_db: params.range_db.clamp(-80.0, 0.0),
            attack_ms: params.attack_ms.clamp(0.2, 100.0),
            hold_ms: params.hold_ms.clamp(0.0, 500.0),
            release_ms: params.release_ms.clamp(5.0, 1000.0),
        };
        self.update_coeffs();
    }

    fn update_coeffs(&mut self) {
        self.atk = time_coeff(self.params.attack_ms, self.sample_rate);
        self.rel = time_coeff(self.params.release_ms, self.sample_rate);
        self.hold_samples = ((self.params.hold_ms * 0.001) * self.sample_rate as f32) as usize;
    }

    pub fn last_gain_db(&self) -> f32 {
        linear_to_db(self.gain)
    }
}

impl AudioProcessor for GateProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.update_coeffs();
        self.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.params.bypassed {
            return;
        }
        let open_thresh = db_to_linear(self.params.threshold_db);
        let floor_gain = db_to_linear(self.params.range_db);
        for sample in buffer.iter_mut() {
            let x = *sample;
            let abs_x = x.abs();
            let c = if abs_x > self.env { self.atk } else { self.rel };
            self.env += (abs_x - self.env) * c;

            let target = if self.env >= open_thresh {
                self.hold_remaining = self.hold_samples;
                1.0
            } else if self.hold_remaining > 0 {
                self.hold_remaining -= 1;
                1.0
            } else {
                floor_gain
            };

            let gc = if target > self.gain {
                self.atk
            } else {
                self.rel
            };
            self.gain += (target - self.gain) * gc;
            *sample = sanitize_sample(x * self.gain);
        }
    }

    fn reset(&mut self) {
        self.env = 0.0;
        self.gain = 1.0;
        self.hold_remaining = 0;
    }

    fn is_bypassed(&self) -> bool {
        self.params.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.params.bypassed = bypassed;
    }
}

// ---------------------------------------------------------------------------
// Compressor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CompressorParams {
    pub bypassed: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub knee_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            bypassed: false,
            threshold_db: -20.0,
            ratio: 3.5,
            knee_db: 6.0,
            attack_ms: 8.0,
            release_ms: 120.0,
            makeup_db: 2.5,
        }
    }
}

impl CompressorParams {
    /// Static gain computer with soft knee. Returns output level in dBFS.
    pub fn transfer_output_db(&self, input_db: f32) -> f32 {
        let ratio = self.ratio.max(1.0);
        let half_knee = self.knee_db.max(0.0) * 0.5;
        let diff = input_db - self.threshold_db;
        let out = if diff <= -half_knee {
            input_db
        } else if diff >= half_knee {
            self.threshold_db + diff / ratio
        } else {
            let knee = self.knee_db.max(0.001);
            input_db + (1.0 / ratio - 1.0) * (diff + half_knee).powi(2) / (2.0 * knee)
        };
        out + self.makeup_db
    }

    fn gain_reduction_db(&self, input_db: f32) -> f32 {
        let ratio = self.ratio.max(1.0);
        let half_knee = self.knee_db.max(0.0) * 0.5;
        let diff = input_db - self.threshold_db;
        if diff <= -half_knee {
            0.0
        } else if diff >= half_knee {
            diff * (1.0 / ratio - 1.0)
        } else {
            let knee = self.knee_db.max(0.001);
            (1.0 / ratio - 1.0) * (diff + half_knee).powi(2) / (2.0 * knee)
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompressorProcessor {
    params: CompressorParams,
    sample_rate: u32,
    env_db: f32,
    last_gr_db: f32,
    atk: f32,
    rel: f32,
}

impl Default for CompressorProcessor {
    fn default() -> Self {
        let mut c = Self {
            params: CompressorParams::default(),
            sample_rate: 48_000,
            env_db: -120.0,
            last_gr_db: 0.0,
            atk: 0.01,
            rel: 0.001,
        };
        c.prepare(ProcessSpec::default());
        c
    }
}

impl CompressorProcessor {
    pub fn apply_params(&mut self, params: CompressorParams) {
        self.params = CompressorParams {
            bypassed: params.bypassed,
            threshold_db: params.threshold_db.clamp(-60.0, 0.0),
            ratio: params.ratio.clamp(1.0, 20.0),
            knee_db: params.knee_db.clamp(0.0, 24.0),
            attack_ms: params.attack_ms.clamp(0.2, 200.0),
            release_ms: params.release_ms.clamp(5.0, 1500.0),
            makeup_db: params.makeup_db.clamp(-12.0, 24.0),
        };
        self.atk = time_coeff(self.params.attack_ms, self.sample_rate);
        self.rel = time_coeff(self.params.release_ms, self.sample_rate);
    }

    /// Most recent gain reduction (negative dB or 0.0).
    pub fn last_gain_reduction_db(&self) -> f32 {
        self.last_gr_db
    }
}

impl AudioProcessor for CompressorProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.atk = time_coeff(self.params.attack_ms, self.sample_rate);
        self.rel = time_coeff(self.params.release_ms, self.sample_rate);
        self.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.params.bypassed {
            self.last_gr_db = 0.0;
            return;
        }
        let makeup = db_to_linear(self.params.makeup_db);
        let mut worst_gr = 0.0_f32;
        for sample in buffer.iter_mut() {
            let x = *sample;
            let level_db = linear_to_db(x.abs());
            let target_gr = self.params.gain_reduction_db(level_db);
            let c = if target_gr < self.env_db {
                self.atk
            } else {
                self.rel
            };
            self.env_db += (target_gr - self.env_db) * c;
            if self.env_db < worst_gr {
                worst_gr = self.env_db;
            }
            let gain = db_to_linear(self.env_db) * makeup;
            *sample = sanitize_sample(x * gain);
        }
        self.last_gr_db = worst_gr;
    }

    fn reset(&mut self) {
        self.env_db = 0.0;
        self.last_gr_db = 0.0;
    }

    fn is_bypassed(&self) -> bool {
        self.params.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.params.bypassed = bypassed;
    }
}

// ---------------------------------------------------------------------------
// De-esser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DeEsserParams {
    pub bypassed: bool,
    pub freq_hz: f32,
    pub threshold_db: f32,
    pub reduction_db: f32,
    pub q: f32,
}

impl Default for DeEsserParams {
    fn default() -> Self {
        Self {
            bypassed: false,
            freq_hz: 6_500.0,
            threshold_db: -26.0,
            reduction_db: 6.0,
            q: 2.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeEsserProcessor {
    params: DeEsserParams,
    sample_rate: u32,
    detect_coeffs: BiquadCoeffs,
    detect_state: BiquadState,
    env: f32,
    gain: f32,
    atk: f32,
    rel: f32,
}

impl Default for DeEsserProcessor {
    fn default() -> Self {
        let mut d = Self {
            params: DeEsserParams::default(),
            sample_rate: 48_000,
            detect_coeffs: BiquadCoeffs::IDENTITY,
            detect_state: BiquadState::default(),
            env: 0.0,
            gain: 1.0,
            atk: 0.05,
            rel: 0.005,
        };
        d.prepare(ProcessSpec::default());
        d
    }
}

impl DeEsserProcessor {
    pub fn apply_params(&mut self, params: DeEsserParams) {
        let changed = (self.params.freq_hz - params.freq_hz).abs() > 1.0
            || (self.params.q - params.q).abs() > 0.01;
        self.params = DeEsserParams {
            bypassed: params.bypassed,
            freq_hz: params.freq_hz.clamp(2_500.0, 12_000.0),
            threshold_db: params.threshold_db.clamp(-60.0, 0.0),
            reduction_db: params.reduction_db.clamp(0.0, 18.0),
            q: params.q.clamp(0.5, 10.0),
        };
        if changed {
            self.detect_coeffs =
                BiquadCoeffs::bandpass(self.sample_rate as f32, self.params.freq_hz, self.params.q);
        }
    }

    pub fn last_reduction_db(&self) -> f32 {
        linear_to_db(self.gain)
    }
}

impl AudioProcessor for DeEsserProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.detect_coeffs =
            BiquadCoeffs::bandpass(self.sample_rate as f32, self.params.freq_hz, self.params.q);
        self.atk = time_coeff(1.5, self.sample_rate);
        self.rel = time_coeff(55.0, self.sample_rate);
        self.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.params.bypassed {
            return;
        }
        let max_red = self.params.reduction_db;
        let thresh = self.params.threshold_db;
        for sample in buffer.iter_mut() {
            let x = *sample;
            let sibilance = self
                .detect_state
                .process_sample(x, &self.detect_coeffs)
                .abs();
            let c = if sibilance > self.env {
                self.atk
            } else {
                self.rel
            };
            self.env += (sibilance - self.env) * c;
            let level_db = linear_to_db(self.env);
            let over = (level_db - thresh).max(0.0);
            let red_db = (over * 0.75).min(max_red);
            let target = db_to_linear(-red_db);
            let gc = if target < self.gain {
                self.atk
            } else {
                self.rel
            };
            self.gain += (target - self.gain) * gc;
            *sample = sanitize_sample(x * self.gain);
        }
    }

    fn reset(&mut self) {
        self.detect_state.reset();
        self.env = 0.0;
        self.gain = 1.0;
    }

    fn is_bypassed(&self) -> bool {
        self.params.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.params.bypassed = bypassed;
    }
}

// ---------------------------------------------------------------------------
// Brickwall Limiter
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LimiterParams {
    pub bypassed: bool,
    pub ceiling_db: f32,
    pub release_ms: f32,
    pub input_gain_db: f32,
}

impl Default for LimiterParams {
    fn default() -> Self {
        Self {
            bypassed: false,
            ceiling_db: -1.0,
            release_ms: 80.0,
            input_gain_db: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LimiterProcessor {
    params: LimiterParams,
    sample_rate: u32,
    gain: f32,
    rel: f32,
}

impl Default for LimiterProcessor {
    fn default() -> Self {
        let mut l = Self {
            params: LimiterParams::default(),
            sample_rate: 48_000,
            gain: 1.0,
            rel: 0.002,
        };
        l.prepare(ProcessSpec::default());
        l
    }
}

impl LimiterProcessor {
    pub fn apply_params(&mut self, params: LimiterParams) {
        self.params = LimiterParams {
            bypassed: params.bypassed,
            ceiling_db: params.ceiling_db.clamp(-24.0, 0.0),
            release_ms: params.release_ms.clamp(10.0, 1000.0),
            input_gain_db: params.input_gain_db.clamp(-12.0, 18.0),
        };
        self.rel = time_coeff(self.params.release_ms, self.sample_rate);
    }

    pub fn last_gain_reduction_db(&self) -> f32 {
        linear_to_db(self.gain)
    }
}

impl AudioProcessor for LimiterProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.rel = time_coeff(self.params.release_ms, self.sample_rate);
        self.reset();
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.params.bypassed {
            return;
        }
        let ceiling = db_to_linear(self.params.ceiling_db);
        let in_gain = db_to_linear(self.params.input_gain_db);
        for sample in buffer.iter_mut() {
            let x = *sample * in_gain;
            let abs_x = x.abs();
            let required = if abs_x > ceiling && abs_x > 1e-6 {
                ceiling / abs_x
            } else {
                1.0
            };
            if required < self.gain {
                self.gain = required;
            } else {
                self.gain += (1.0 - self.gain) * self.rel;
            }
            let out = (x * self.gain).clamp(-ceiling, ceiling);
            *sample = sanitize_sample(out);
        }
    }

    fn reset(&mut self) {
        self.gain = 1.0;
    }

    fn is_bypassed(&self) -> bool {
        self.params.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.params.bypassed = bypassed;
    }
}
