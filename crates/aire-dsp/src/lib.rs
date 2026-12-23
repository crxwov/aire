#![forbid(unsafe_code)]

//! Pure, allocation-free, real-time DSP library for `aire.`.
//!
//! No GUI, OS, or audio-backend dependencies are allowed in this crate.

pub mod biquad;
pub mod chain;
pub mod dynamics;
pub mod eq;
pub mod gain;
pub mod params;
pub mod processor;
pub mod smoother;

pub use biquad::{BiquadCoeffs, BiquadState, FilterType};
pub use chain::{DspChain, ProcessorId, RtChainSnapshot, SignalChainParams};
pub use dynamics::{
    CompressorParams, CompressorProcessor, DeEsserParams, DeEsserProcessor, DenoiseParams,
    DenoiseProcessor, GateParams, GateProcessor, LimiterParams, LimiterProcessor,
};
pub use eq::{EqBandParams, EqParams, MAX_EQ_BANDS, ParametricEqProcessor};
pub use gain::GainProcessor;
pub use processor::AudioProcessor;
pub use processor::{ProcessSpec, SampleRate, db_to_linear, linear_to_db, sanitize_sample};
pub use smoother::ParameterSmoother;
