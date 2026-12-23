/// Supported architectural sample rates in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SampleRate {
    Hz44100 = 44_100,
    #[default]
    Hz48000 = 48_000,
    Hz88200 = 88_200,
    Hz96000 = 96_000,
}

impl SampleRate {
    pub const ALL: [Self; 4] = [Self::Hz44100, Self::Hz48000, Self::Hz88200, Self::Hz96000];

    pub const fn as_u32(self) -> u32 {
        self as u32
    }

    pub const fn as_f32(self) -> f32 {
        self as u32 as f32
    }

    pub fn from_u32(hz: u32) -> Option<Self> {
        match hz {
            44_100 => Some(Self::Hz44100),
            48_000 => Some(Self::Hz48000),
            88_200 => Some(Self::Hz88200),
            96_000 => Some(Self::Hz96000),
            _ => None,
        }
    }
}

/// Processing configuration passed to every [`AudioProcessor`] before audio starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessSpec {
    pub sample_rate: u32,
    pub max_block_size: usize,
    pub channels: usize,
}

impl Default for ProcessSpec {
    fn default() -> Self {
        Self {
            sample_rate: SampleRate::Hz48000.as_u32(),
            max_block_size: 512,
            channels: 1,
        }
    }
}

/// Unified real-time audio processor interface.
///
/// Implementations must not allocate, lock, log, or block inside [`AudioProcessor::process`].
pub trait AudioProcessor: Send {
    /// Prepare internal state for the given sample rate and maximum block capacity.
    fn prepare(&mut self, spec: ProcessSpec);

    /// Process an audio block in place. Supports arbitrary lengths `<= max_block_size`.
    fn process(&mut self, buffer: &mut [f32]);

    /// Reset internal filter and envelope history without reallocating.
    fn reset(&mut self);

    /// Algorithmic latency introduced by this processor, in samples.
    fn latency_samples(&self) -> usize {
        0
    }

    /// Returns true if the processor is bypassed.
    fn is_bypassed(&self) -> bool;

    /// Enable or disable bypass.
    fn set_bypassed(&mut self, bypassed: bool);
}

/// Convert decibels to linear amplitude.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    if db <= -120.0 {
        0.0
    } else {
        10.0_f32.powf(db * 0.05)
    }
}

/// Convert linear amplitude to decibels, clamped to `-120.0 dB`.
#[inline]
pub fn linear_to_db(linear: f32) -> f32 {
    if linear <= 1e-6 {
        -120.0
    } else {
        20.0 * linear.log10()
    }
}

/// Guard against NaN/Inf/denormals inside real-time DSP loops.
#[inline]
pub fn sanitize_sample(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < 1e-24 {
        0.0
    } else {
        x.clamp(-16.0, 16.0)
    }
}
