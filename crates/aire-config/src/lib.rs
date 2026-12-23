//! Versioned TOML configuration and built-in presets for `aire.`.

use std::fs;
use std::path::Path;

use aire_dsp::{
    CompressorParams, DeEsserParams, DenoiseParams, EqBandParams, EqParams, FilterType, GateParams,
    LimiterParams, ProcessorId, SignalChainParams,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CONFIG_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to locate user configuration directory")]
    MissingConfigDir,
    #[error("I/O error accessing config: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse TOML config: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("failed to serialize TOML config: {0}")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Playback device used for Voice Mirror (listening to your processed voice).
    pub monitor_device: Option<String>,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub monitoring_enabled: bool,
    pub auto_start: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            input_device: None,
            output_device: None,
            monitor_device: None,
            sample_rate: 48_000,
            buffer_size: 128,
            monitoring_enabled: false,
            auto_start: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub animations_enabled: bool,
    pub analyzer_visible: bool,
    pub demo_mode: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            animations_enabled: true,
            analyzer_visible: true,
            demo_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub description: String,
    pub chain: SignalChainParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub active_preset: String,
    pub audio: AudioSettings,
    pub ui: UiSettings,
    pub chain: SignalChainParams,
    pub user_presets: Vec<Preset>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            active_preset: "Clean vocal".to_string(),
            audio: AudioSettings::default(),
            ui: UiSettings::default(),
            chain: SignalChainParams::default(),
            user_presets: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Normalize out-of-range values after loading from disk.
    pub fn validate(&mut self) {
        if self.schema_version < 2 {
            // Migrate v1 configs from Demo preview to real Live audio on launch.
            self.audio.auto_start = true;
            self.ui.demo_mode = false;
        }
        if self.schema_version < 3 {
            // Voice Mirror now routes to real headphones/speakers; default OFF until user toggles it.
            self.audio.monitoring_enabled = false;
        }
        self.schema_version = CONFIG_SCHEMA_VERSION;
        self.audio.sample_rate = match self.audio.sample_rate {
            44_100 | 48_000 | 88_200 | 96_000 => self.audio.sample_rate,
            _ => 48_000,
        };
        self.audio.buffer_size = self.audio.buffer_size.clamp(64, 2048);
        self.chain.input_gain_db = self.chain.input_gain_db.clamp(-24.0, 24.0);
        self.chain.output_gain_db = self.chain.output_gain_db.clamp(-24.0, 24.0);
        for band in &mut self.chain.eq.bands {
            *band = band.clamped();
        }
    }

    pub fn load_default() -> Result<Self, ConfigError> {
        let path = aire_platform::config_file_path().ok_or(ConfigError::MissingConfigDir)?;
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path)?;
        let mut cfg: Self = toml::from_str(&raw)?;
        cfg.validate();
        Ok(cfg)
    }

    pub fn save_default(&self) -> Result<(), ConfigError> {
        let path = aire_platform::config_file_path().ok_or(ConfigError::MissingConfigDir)?;
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self)?;
        fs::write(path, encoded)?;
        Ok(())
    }
}

/// Built-in vocal presets shipped with `aire.`.
pub fn builtin_presets() -> Vec<Preset> {
    vec![
        Preset {
            name: "Clean vocal".to_string(),
            description: "Balanced clarity for calls, Discord, and streaming.".to_string(),
            chain: SignalChainParams::default(),
        },
        Preset {
            name: "Broadcast".to_string(),
            description: "Tight radio presence with firm compression and controlled peaks."
                .to_string(),
            chain: SignalChainParams {
                order: ProcessorId::DEFAULT_ORDER,
                input_gain_db: 1.5,
                output_gain_db: 0.0,
                denoise: DenoiseParams {
                    bypassed: false,
                    strength: 0.55,
                    threshold_db: -44.0,
                    hpf_hz: 80.0,
                },
                gate: GateParams {
                    bypassed: false,
                    threshold_db: -38.0,
                    range_db: -40.0,
                    attack_ms: 3.0,
                    hold_ms: 80.0,
                    release_ms: 160.0,
                },
                eq: EqParams {
                    bypassed: false,
                    bands: vec![
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::HighPass,
                            freq_hz: 85.0,
                            gain_db: 0.0,
                            q: 0.71,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::LowShelf,
                            freq_hz: 150.0,
                            gain_db: 2.2,
                            q: 0.71,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::Bell,
                            freq_hz: 380.0,
                            gain_db: -3.5,
                            q: 1.6,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::Bell,
                            freq_hz: 3_200.0,
                            gain_db: 3.8,
                            q: 1.1,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::HighShelf,
                            freq_hz: 10_000.0,
                            gain_db: 3.0,
                            q: 0.71,
                            dynamic: false,
                            solo: false,
                        },
                    ],
                },
                compressor: CompressorParams {
                    bypassed: false,
                    threshold_db: -24.0,
                    ratio: 4.5,
                    knee_db: 5.0,
                    attack_ms: 6.0,
                    release_ms: 110.0,
                    makeup_db: 4.0,
                },
                de_esser: DeEsserParams {
                    bypassed: false,
                    freq_hz: 6_800.0,
                    threshold_db: -28.0,
                    reduction_db: 7.5,
                    q: 2.2,
                },
                limiter: LimiterParams {
                    bypassed: false,
                    ceiling_db: -1.0,
                    release_ms: 70.0,
                    input_gain_db: 0.5,
                },
            },
        },
        Preset {
            name: "Warm podcast".to_string(),
            description: "Smooth low-mid warmth with gentle top-end roll and soft leveling."
                .to_string(),
            chain: SignalChainParams {
                order: ProcessorId::DEFAULT_ORDER,
                input_gain_db: 0.0,
                output_gain_db: 0.0,
                denoise: DenoiseParams {
                    bypassed: false,
                    strength: 0.35,
                    threshold_db: -48.0,
                    hpf_hz: 55.0,
                },
                gate: GateParams {
                    bypassed: false,
                    threshold_db: -46.0,
                    range_db: -24.0,
                    attack_ms: 6.0,
                    hold_ms: 100.0,
                    release_ms: 220.0,
                },
                eq: EqParams {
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
                            freq_hz: 165.0,
                            gain_db: 2.8,
                            q: 0.9,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::Bell,
                            freq_hz: 450.0,
                            gain_db: -1.8,
                            q: 1.5,
                            dynamic: false,
                            solo: false,
                        },
                        EqBandParams {
                            active: true,
                            enabled: true,
                            filter_type: FilterType::HighShelf,
                            freq_hz: 8_000.0,
                            gain_db: 1.5,
                            q: 0.71,
                            dynamic: false,
                            solo: false,
                        },
                    ],
                },
                compressor: CompressorParams {
                    bypassed: false,
                    threshold_db: -19.0,
                    ratio: 2.8,
                    knee_db: 8.0,
                    attack_ms: 14.0,
                    release_ms: 160.0,
                    makeup_db: 2.0,
                },
                de_esser: DeEsserParams::default(),
                limiter: LimiterParams::default(),
            },
        },
        Preset {
            name: "Flat".to_string(),
            description: "Neutral starting chain with dynamics ready to dial in.".to_string(),
            chain: SignalChainParams {
                eq: EqParams::flat(),
                ..SignalChainParams::default()
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_toml_and_validation() {
        let mut cfg = AppConfig::default();
        cfg.audio.sample_rate = 12_345; // invalid
        cfg.audio.buffer_size = 9999; // out of range
        cfg.validate();
        assert_eq!(cfg.audio.sample_rate, 48_000);
        assert_eq!(cfg.audio.buffer_size, 2048);

        let encoded = toml::to_string_pretty(&cfg).unwrap();
        let decoded: AppConfig = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.schema_version, CONFIG_SCHEMA_VERSION);
        assert!(decoded.audio.auto_start);
        assert!(!decoded.ui.demo_mode);
        assert_eq!(decoded.active_preset, "Clean vocal");
        assert_eq!(decoded.chain.eq.bands.len(), cfg.chain.eq.bands.len());

        // Legacy v1 config migrates from Demo to Live on load.
        let mut v1 = AppConfig {
            schema_version: 1,
            ..AppConfig::default()
        };
        v1.audio.auto_start = false;
        v1.audio.monitoring_enabled = true;
        v1.ui.demo_mode = true;
        v1.validate();
        assert_eq!(v1.schema_version, CONFIG_SCHEMA_VERSION);
        assert!(v1.audio.auto_start);
        assert!(!v1.audio.monitoring_enabled);
        assert!(!v1.ui.demo_mode);
    }
}
