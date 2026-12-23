/// One-pole exponential parameter smoother to eliminate zipper noise and clicks.
#[derive(Debug, Clone, Copy)]
pub struct ParameterSmoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl ParameterSmoother {
    pub fn new(initial: f32, sample_rate: u32, smoothing_ms: f32) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            coeff: 1.0,
        };
        s.configure(sample_rate, smoothing_ms);
        s
    }

    pub fn configure(&mut self, sample_rate: u32, smoothing_ms: f32) {
        let sr = sample_rate.max(8_000) as f32;
        let samples = (smoothing_ms.max(0.1) * 0.001) * sr;
        self.coeff = 1.0 - (-1.0 / samples).exp();
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn reset(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    pub fn current(&self) -> f32 {
        self.current
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        let diff = self.target - self.current;
        if diff.abs() < 1e-6 {
            self.current = self.target;
        } else {
            self.current += diff * self.coeff;
        }
        self.current
    }
}
