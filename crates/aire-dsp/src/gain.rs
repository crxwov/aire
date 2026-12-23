use crate::processor::{AudioProcessor, ProcessSpec, db_to_linear, sanitize_sample};
use crate::smoother::ParameterSmoother;

/// Minimal smoothed gain processor.
#[derive(Debug, Clone)]
pub struct GainProcessor {
    gain_db: f32,
    bypassed: bool,
    sample_rate: u32,
    smoother: ParameterSmoother,
}

impl Default for GainProcessor {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl GainProcessor {
    pub fn new(gain_db: f32) -> Self {
        let clamped = gain_db.clamp(-60.0, 24.0);
        Self {
            gain_db: clamped,
            bypassed: false,
            sample_rate: 48_000,
            smoother: ParameterSmoother::new(db_to_linear(clamped), 48_000, 10.0),
        }
    }

    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    pub fn set_gain_db(&mut self, gain_db: f32) {
        self.gain_db = gain_db.clamp(-60.0, 24.0);
        self.smoother.set_target(db_to_linear(self.gain_db));
    }

    pub fn snap(&mut self) {
        self.smoother.reset(db_to_linear(self.gain_db));
    }
}

impl AudioProcessor for GainProcessor {
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate.max(8_000);
        self.smoother.configure(self.sample_rate, 10.0);
        self.smoother.reset(db_to_linear(self.gain_db));
    }

    fn process(&mut self, buffer: &mut [f32]) {
        if self.bypassed {
            return;
        }
        for sample in buffer.iter_mut() {
            let g = self.smoother.next_sample();
            *sample = sanitize_sample(*sample * g);
        }
    }

    fn reset(&mut self) {
        self.smoother.reset(db_to_linear(self.gain_db));
    }

    fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}
