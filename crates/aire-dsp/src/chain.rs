use crate::dynamics::{
    CompressorParams, CompressorProcessor, DeEsserParams, DeEsserProcessor, DenoiseParams,
    DenoiseProcessor, GateParams, GateProcessor, LimiterParams, LimiterProcessor,
};
use crate::eq::{EqBandParams, EqParams, MAX_EQ_BANDS, ParametricEqProcessor};
use crate::gain::GainProcessor;
use crate::processor::{AudioProcessor, ProcessSpec};

/// Identifiers for the six processors in the `aire.` Studio signal chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ProcessorId {
    Denoise,
    Gate,
    Equalizer,
    Compressor,
    DeEsser,
    Limiter,
}

impl ProcessorId {
    pub const DEFAULT_ORDER: [Self; 6] = [
        Self::Denoise,
        Self::Gate,
        Self::Equalizer,
        Self::Compressor,
        Self::DeEsser,
        Self::Limiter,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Denoise => "Denoise",
            Self::Gate => "Gate",
            Self::Equalizer => "Equalizer",
            Self::Compressor => "Compressor",
            Self::DeEsser => "De-esser",
            Self::Limiter => "Limiter",
        }
    }
}

/// Complete serializable snapshot of the signal chain state.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SignalChainParams {
    pub order: [ProcessorId; 6],
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub denoise: DenoiseParams,
    pub gate: GateParams,
    pub eq: EqParams,
    pub compressor: CompressorParams,
    pub de_esser: DeEsserParams,
    pub limiter: LimiterParams,
}

impl Default for SignalChainParams {
    fn default() -> Self {
        Self {
            order: ProcessorId::DEFAULT_ORDER,
            input_gain_db: 0.0,
            output_gain_db: 0.0,
            denoise: DenoiseParams::default(),
            gate: GateParams::default(),
            eq: EqParams::default(),
            compressor: CompressorParams::default(),
            de_esser: DeEsserParams::default(),
            limiter: LimiterParams::default(),
        }
    }
}

impl SignalChainParams {
    pub fn is_enabled(&self, id: ProcessorId) -> bool {
        !match id {
            ProcessorId::Denoise => self.denoise.bypassed,
            ProcessorId::Gate => self.gate.bypassed,
            ProcessorId::Equalizer => self.eq.bypassed,
            ProcessorId::Compressor => self.compressor.bypassed,
            ProcessorId::DeEsser => self.de_esser.bypassed,
            ProcessorId::Limiter => self.limiter.bypassed,
        }
    }

    pub fn set_enabled(&mut self, id: ProcessorId, enabled: bool) {
        let bypassed = !enabled;
        match id {
            ProcessorId::Denoise => self.denoise.bypassed = bypassed,
            ProcessorId::Gate => self.gate.bypassed = bypassed,
            ProcessorId::Equalizer => self.eq.bypassed = bypassed,
            ProcessorId::Compressor => self.compressor.bypassed = bypassed,
            ProcessorId::DeEsser => self.de_esser.bypassed = bypassed,
            ProcessorId::Limiter => self.limiter.bypassed = bypassed,
        }
    }
}

/// Zero-allocation, `Copy` snapshot of the entire DSP chain for lock-free RT transport.
/// Safe to send and drop inside real-time audio callbacks without touching the heap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RtChainSnapshot {
    pub order: [ProcessorId; 6],
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub denoise: DenoiseParams,
    pub gate: GateParams,
    pub eq_bypassed: bool,
    pub eq_bands: [EqBandParams; MAX_EQ_BANDS],
    pub eq_band_count: usize,
    pub compressor: CompressorParams,
    pub de_esser: DeEsserParams,
    pub limiter: LimiterParams,
}

impl RtChainSnapshot {
    pub fn from_params(params: &SignalChainParams) -> Self {
        let mut eq_bands = [EqBandParams::default(); MAX_EQ_BANDS];
        let count = params.eq.bands.len().min(MAX_EQ_BANDS);
        eq_bands[..count].copy_from_slice(&params.eq.bands[..count]);
        Self {
            order: params.order,
            input_gain_db: params.input_gain_db,
            output_gain_db: params.output_gain_db,
            denoise: params.denoise,
            gate: params.gate,
            eq_bypassed: params.eq.bypassed,
            eq_bands,
            eq_band_count: count,
            compressor: params.compressor,
            de_esser: params.de_esser,
            limiter: params.limiter,
        }
    }
}

/// Real-time reorderable DSP processing chain.
#[derive(Debug, Clone)]
pub struct DspChain {
    order: [ProcessorId; 6],
    pub input_gain: GainProcessor,
    pub output_gain: GainProcessor,
    pub denoise: DenoiseProcessor,
    pub gate: GateProcessor,
    pub eq: ParametricEqProcessor,
    pub compressor: CompressorProcessor,
    pub de_esser: DeEsserProcessor,
    pub limiter: LimiterProcessor,
}

impl Default for DspChain {
    fn default() -> Self {
        Self::new()
    }
}

impl DspChain {
    pub fn new() -> Self {
        let mut chain = Self {
            order: ProcessorId::DEFAULT_ORDER,
            input_gain: GainProcessor::new(0.0),
            output_gain: GainProcessor::new(0.0),
            denoise: DenoiseProcessor::default(),
            gate: GateProcessor::default(),
            eq: ParametricEqProcessor::default(),
            compressor: CompressorProcessor::default(),
            de_esser: DeEsserProcessor::default(),
            limiter: LimiterProcessor::default(),
        };
        chain.prepare(ProcessSpec::default());
        chain
    }

    pub fn prepare(&mut self, spec: ProcessSpec) {
        self.input_gain.prepare(spec);
        self.output_gain.prepare(spec);
        self.denoise.prepare(spec);
        self.gate.prepare(spec);
        self.eq.prepare(spec);
        self.compressor.prepare(spec);
        self.de_esser.prepare(spec);
        self.limiter.prepare(spec);
    }

    pub fn reset(&mut self) {
        self.input_gain.reset();
        self.output_gain.reset();
        self.denoise.reset();
        self.gate.reset();
        self.eq.reset();
        self.compressor.reset();
        self.de_esser.reset();
        self.limiter.reset();
    }

    pub fn apply_params(&mut self, params: &SignalChainParams) {
        self.order = params.order;
        self.input_gain.set_gain_db(params.input_gain_db);
        self.output_gain.set_gain_db(params.output_gain_db);
        self.denoise.apply_params(params.denoise);
        self.gate.apply_params(params.gate);
        self.eq.apply_params(&params.eq);
        self.compressor.apply_params(params.compressor);
        self.de_esser.apply_params(params.de_esser);
        self.limiter.apply_params(params.limiter);
    }

    /// Allocation-free update path for real-time audio callbacks.
    pub fn apply_rt_snapshot(&mut self, snap: &RtChainSnapshot) {
        self.order = snap.order;
        self.input_gain.set_gain_db(snap.input_gain_db);
        self.output_gain.set_gain_db(snap.output_gain_db);
        self.denoise.apply_params(snap.denoise);
        self.gate.apply_params(snap.gate);
        self.eq
            .apply_rt_bands(snap.eq_bypassed, &snap.eq_bands[..snap.eq_band_count]);
        self.compressor.apply_params(snap.compressor);
        self.de_esser.apply_params(snap.de_esser);
        self.limiter.apply_params(snap.limiter);
    }

    pub fn set_order(&mut self, order: [ProcessorId; 6]) {
        self.order = order;
    }

    pub fn latency_samples(&self) -> usize {
        self.denoise.latency_samples()
            + self.gate.latency_samples()
            + self.eq.latency_samples()
            + self.compressor.latency_samples()
            + self.de_esser.latency_samples()
            + self.limiter.latency_samples()
    }

    pub fn process_block(&mut self, buffer: &mut [f32]) {
        self.input_gain.process(buffer);
        for id in self.order {
            match id {
                ProcessorId::Denoise => self.denoise.process(buffer),
                ProcessorId::Gate => self.gate.process(buffer),
                ProcessorId::Equalizer => self.eq.process(buffer),
                ProcessorId::Compressor => self.compressor.process(buffer),
                ProcessorId::DeEsser => self.de_esser.process(buffer),
                ProcessorId::Limiter => self.limiter.process(buffer),
            }
        }
        self.output_gain.process(buffer);
    }
}
