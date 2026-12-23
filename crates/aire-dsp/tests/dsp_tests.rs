use std::f32::consts::PI;

use aire_dsp::{
    AudioProcessor, CompressorParams, CompressorProcessor, DspChain, EqBandParams, EqParams,
    FilterType, GainProcessor, GateParams, GateProcessor, LimiterParams, LimiterProcessor,
    ParametricEqProcessor, ProcessSpec, SignalChainParams, db_to_linear, linear_to_db,
};

fn sine_wave(freq_hz: f32, sample_rate: u32, len: usize, amp: f32) -> Vec<f32> {
    (0..len)
        .map(|i| amp * (2.0 * PI * freq_hz * i as f32 / sample_rate as f32).sin())
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}

#[test]
fn gain_applies_accurate_db_and_respects_bypass() {
    let mut gain = GainProcessor::new(6.0206);
    gain.prepare(ProcessSpec {
        sample_rate: 48_000,
        max_block_size: 256,
        channels: 1,
    });
    gain.snap();

    let mut buf = vec![0.25_f32; 128];
    gain.process(&mut buf);
    assert!(
        (buf[64] - 0.5).abs() < 0.01,
        "expected ~0.5, got {}",
        buf[64]
    );

    gain.set_bypassed(true);
    let mut bypass_buf = vec![0.25_f32; 64];
    gain.process(&mut bypass_buf);
    assert_eq!(bypass_buf[0], 0.25);
}

#[test]
fn sequential_chain_handles_arbitrary_block_sizes() {
    let mut chain = DspChain::new();
    let params = SignalChainParams::default();
    chain.prepare(ProcessSpec {
        sample_rate: 48_000,
        max_block_size: 512,
        channels: 1,
    });
    chain.apply_params(&params);

    for block_size in [17, 64, 128, 255, 512] {
        let mut buf = sine_wave(440.0, 48_000, block_size, 0.2);
        chain.process_block(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite()));
    }
}

#[test]
fn eq_biquad_boost_and_highpass_match_theory() {
    let sr = 48_000;
    let mut eq = ParametricEqProcessor::default();
    eq.prepare(ProcessSpec {
        sample_rate: sr,
        max_block_size: 4096,
        channels: 1,
    });
    eq.apply_params(&EqParams {
        bypassed: false,
        bands: vec![EqBandParams {
            active: true,
            enabled: true,
            filter_type: FilterType::Bell,
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.4,
            dynamic: false,
            solo: false,
        }],
    });

    let mut sig = sine_wave(1000.0, sr, 4096, 0.1);
    let in_rms = rms(&sig[2048..]);
    eq.process(&mut sig);
    let out_rms = rms(&sig[2048..]);
    let delta_db = linear_to_db(out_rms / in_rms);
    assert!(
        (delta_db - 6.0).abs() < 0.5,
        "expected ~+6 dB at 1 kHz, got {delta_db:.2} dB"
    );

    // High-pass rolloff at 30 Hz when cutoff is 120 Hz
    eq.apply_params(&EqParams {
        bypassed: false,
        bands: vec![EqBandParams {
            active: true,
            enabled: true,
            filter_type: FilterType::HighPass,
            freq_hz: 120.0,
            gain_db: 0.0,
            q: 0.707,
            dynamic: false,
            solo: false,
        }],
    });
    eq.reset();
    let mut low = sine_wave(30.0, sr, 8192, 0.5);
    let low_in = rms(&low[4096..]);
    eq.process(&mut low);
    let low_out = rms(&low[4096..]);
    assert!(linear_to_db(low_out / low_in) < -18.0);
}

#[test]
fn gate_attenuates_quiet_signal() {
    let mut gate = GateProcessor::default();
    gate.prepare(ProcessSpec {
        sample_rate: 48_000,
        max_block_size: 4096,
        channels: 1,
    });
    gate.apply_params(GateParams {
        bypassed: false,
        threshold_db: -30.0,
        range_db: -40.0,
        attack_ms: 1.0,
        hold_ms: 0.0,
        release_ms: 20.0,
    });

    let mut quiet = vec![db_to_linear(-50.0); 4800];
    gate.process(&mut quiet);
    assert!(quiet[4799].abs() < db_to_linear(-60.0));
}

#[test]
fn compressor_reduces_loud_signal() {
    let mut comp = CompressorProcessor::default();
    comp.prepare(ProcessSpec {
        sample_rate: 48_000,
        max_block_size: 4096,
        channels: 1,
    });
    comp.apply_params(CompressorParams {
        bypassed: false,
        threshold_db: -20.0,
        ratio: 4.0,
        knee_db: 0.0,
        attack_ms: 1.0,
        release_ms: 50.0,
        makeup_db: 0.0,
    });

    let mut loud = sine_wave(1000.0, 48_000, 4096, db_to_linear(-4.0));
    let in_rms = rms(&loud[2048..]);
    comp.process(&mut loud);
    let out_rms = rms(&loud[2048..]);
    assert!(linear_to_db(out_rms / in_rms) < -6.0);
    assert!(comp.last_gain_reduction_db() < -6.0);
}

#[test]
fn limiter_enforces_ceiling() {
    let mut lim = LimiterProcessor::default();
    lim.prepare(ProcessSpec {
        sample_rate: 48_000,
        max_block_size: 1024,
        channels: 1,
    });
    lim.apply_params(LimiterParams {
        bypassed: false,
        ceiling_db: -3.0,
        release_ms: 40.0,
        input_gain_db: 12.0,
    });

    let ceiling = db_to_linear(-3.0);
    let mut hot = sine_wave(500.0, 48_000, 1024, 0.9);
    lim.process(&mut hot);
    let peak = hot.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
    assert!(
        peak <= ceiling + 1e-4,
        "peak {peak} exceeded ceiling {ceiling}"
    );
}
