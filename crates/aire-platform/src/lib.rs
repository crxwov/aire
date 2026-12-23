//! OS-specific paths, virtual cable detection, and future virtual mic integration stubs.

use std::path::PathBuf;

/// Current platform audio backend name.
pub fn audio_backend_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "WASAPI"
    } else if cfg!(target_os = "linux") {
        "PipeWire / ALSA"
    } else if cfg!(target_os = "macos") {
        "CoreAudio"
    } else {
        "CPAL"
    }
}

/// Returns the user configuration directory for `aire.`.
pub fn config_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("space", "deytt", "aire")
        .map(|dirs| dirs.config_dir().to_path_buf())
}

/// Returns the default `config.toml` path.
pub fn config_file_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// Heuristic check for virtual cable / loopback audio outputs (e.g. VB-CABLE on Windows).
pub fn is_virtual_cable_device(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("cable input")
        || lower.contains("vb-audio")
        || lower.contains("virtual cable")
        || lower.contains("aire microphone")
        || lower.contains("blackhole")
        || lower.contains("soundflower")
}

/// Display name used when the native `AireVirtualMic` kernel driver is installed.
pub const NATIVE_VIRTUAL_MIC_DEVICE_NAME: &str = "aire microphone (native driver)";

/// Status of the native `aire microphone` virtual audio driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualMicStatus {
    /// Native virtual microphone driver is not yet installed; use VB-CABLE as output.
    NotInstalled,
    /// Native virtual microphone driver is installed and ready.
    Ready,
}

/// Probe whether the native `\\.\AireVirtualMic` control device is currently active.
pub fn virtual_mic_status() -> VirtualMicStatus {
    #[cfg(target_os = "windows")]
    {
        if std::fs::OpenOptions::new()
            .write(true)
            .open(r"\\.\AireVirtualMic")
            .is_ok()
        {
            return VirtualMicStatus::Ready;
        }
    }
    VirtualMicStatus::NotInstalled
}
