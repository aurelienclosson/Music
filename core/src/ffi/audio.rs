//! UniFFI audio DSP wrappers delegating to [`crate::audio`].
//!
//! Enforces `seaowcore` audio invariants across native hosts:
//! - 10-band octave equalizer centered at `31 Hz .. 16 kHz` clamped to `[-12.0, +12.0]` dB
//!   (`[-1200, +1200]` millibels for Android Media3 / `Equalizer`).
//! - Loudness normalization targeting `-14.0` LUFS with `-1.5` dBTP true-peak headroom and
//!   anti-clipping brickwall limiter activation whenever normalization or positive EQ boost is active.
//! - Constant-power (`sin`/`cos`) crossfade curves bounded to `1..=12` seconds.

use std::f64::consts::FRAC_PI_2;

use serde::Serialize;

use crate::audio::{Audio, Quality, BANDS, CROSSFADE_MAX, CROSSFADE_MIN, MAX_GAIN};

/// Streaming bitrate tier matching [`crate::audio::Quality`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum FfiStreamQuality {
    Low,
    Normal,
    High,
}

impl FfiStreamQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        }
    }

    pub fn from_domain(q: Quality) -> Self {
        match q {
            Quality::Low => Self::Low,
            Quality::Normal => Self::Normal,
            Quality::High => Self::High,
        }
    }

    pub fn to_domain(self) -> Quality {
        match self {
            Self::Low => Quality::Low,
            Self::Normal => Quality::Normal,
            Self::High => Quality::High,
        }
    }
}

/// Built-in 10-band equalizer preset identifiers matching Seaow Music's UI presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum FfiEqPresetId {
    Flat,
    Bass,
    Treble,
    Vocal,
}

impl FfiEqPresetId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Bass => "bass",
            Self::Treble => "treble",
            Self::Vocal => "vocal",
        }
    }

    pub fn gains(self) -> [f64; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::Bass => [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Treble => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0],
            Self::Vocal => [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0],
        }
    }
}

/// Single sanitized 10-band EQ stage with center frequency, clamped dB gain, and millibels.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiEqBand {
    pub index: u32,
    pub center_hz: u32,
    pub gain_db: f64,
    pub millibels: i32,
}

/// Named 10-band equalizer preset curve.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiEqPreset {
    pub id: FfiEqPresetId,
    pub name: String,
    pub gains_db: Vec<f64>,
}

/// FFI-safe projection of [`crate::audio::Audio`].
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiAudioSettings {
    pub bands_db: Vec<f64>,
    pub crossfade: bool,
    pub crossfade_seconds: u32,
    pub quality: FfiStreamQuality,
    pub normalize: bool,
}

impl FfiAudioSettings {
    fn into_domain(self) -> Audio {
        Audio {
            bands: self.bands_db,
            crossfade: self.crossfade,
            crossfade_seconds: self.crossfade_seconds,
            quality: self.quality.as_str().to_owned(),
            normalize: self.normalize,
        }
    }

    pub(crate) fn from_domain(audio: Audio) -> Self {
        let quality = FfiStreamQuality::from_domain(audio.quality_level());
        Self {
            bands_db: audio.bands,
            crossfade: audio.crossfade,
            crossfade_seconds: audio.crossfade_seconds,
            quality,
            normalize: audio.normalize,
        }
    }
}

/// Calculated loudness normalization gain and headroom protection envelope.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiLoudnessGain {
    pub target_lufs: f64,
    pub true_peak_ceiling_db: f64,
    pub gain_db: f64,
    pub linear_gain: f64,
    pub limiter_active: bool,
}

/// Sampled point along an equal-power dual-deck crossfade ramp.
#[derive(Debug, Clone, PartialEq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiCrossfadePoint {
    pub progress: f64,
    pub elapsed_seconds: f64,
    pub fade_out_gain: f64,
    pub fade_in_gain: f64,
}

const TARGET_LOUDNESS_LUFS: f64 = -14.0;
const NORMALIZED_TRUE_PEAK_CEILING_DB: f64 = -1.5;
const LIMITER_TRUE_PEAK_CEILING_DB: f64 = -0.3;
const FALLBACK_MAKEUP_GAIN_DB: f64 = 3.5;

fn clamp_band_gain(raw: f64) -> f64 {
    if raw.is_finite() {
        raw.clamp(-MAX_GAIN, MAX_GAIN)
    } else {
        0.0
    }
}

/// Returns the 10 canonical octave band center frequencies in Hz (`31 .. 16000`).
#[uniffi::export]
pub fn ffi_eq_band_frequencies() -> Vec<u32> {
    BANDS.to_vec()
}

/// Returns the maximum absolute band boost or cut in dB (`12.0`).
#[uniffi::export]
pub fn ffi_eq_max_gain_db() -> f64 {
    MAX_GAIN
}

/// Returns all built-in 10-band equalizer presets (`flat`, `bass`, `treble`, `vocal`).
#[uniffi::export]
pub fn ffi_eq_presets() -> Vec<FfiEqPreset> {
    [
        FfiEqPresetId::Flat,
        FfiEqPresetId::Bass,
        FfiEqPresetId::Treble,
        FfiEqPresetId::Vocal,
    ]
    .into_iter()
    .map(|id| FfiEqPreset {
        id,
        name: id.as_str().to_owned(),
        gains_db: id.gains().to_vec(),
    })
    .collect()
}

/// Returns the 10-band dB gains for a single preset identifier.
#[uniffi::export]
pub fn ffi_eq_preset_gains(preset: FfiEqPresetId) -> Vec<f64> {
    preset.gains().to_vec()
}

/// Clamps an arbitrary gain vector onto the 10 canonical Seaow EQ bands (`[-12.0, +12.0]` dB).
#[uniffi::export]
pub fn ffi_clamp_eq_bands(gains_db: Vec<f64>) -> Vec<FfiEqBand> {
    BANDS
        .iter()
        .enumerate()
        .map(|(idx, &center_hz)| {
            let gain_db = gains_db.get(idx).copied().map_or(0.0, clamp_band_gain);
            let millibels = (gain_db * 100.0).round() as i32;
            FfiEqBand {
                index: idx as u32,
                center_hz,
                gain_db,
                millibels,
            }
        })
        .collect()
}

/// Sanitizes audio settings using [`crate::audio::Audio::sanitized`].
#[uniffi::export]
pub fn ffi_sanitize_audio_settings(settings: FfiAudioSettings) -> FfiAudioSettings {
    FfiAudioSettings::from_domain(settings.into_domain().sanitized())
}

/// Builds the canonical `lavfi=[...]` audio filter chain via [`crate::audio::Audio::filter_chain`].
#[uniffi::export]
pub fn ffi_audio_filter_chain(settings: FfiAudioSettings) -> String {
    settings.into_domain().sanitized().filter_chain()
}

/// Returns the bitrate ceiling (in bits/second) for a stream quality tier, or `None` for uncapped `High`.
#[uniffi::export]
pub fn ffi_stream_bitrate_ceiling(quality: FfiStreamQuality) -> Option<u64> {
    quality.to_domain().ceiling()
}

/// Computes loudness normalization makeup/attenuation gain (`-14.0` LUFS target, `-1.5` dBTP ceiling)
/// while accounting for active 10-band EQ boosts and anti-clipping limiter activation.
#[uniffi::export]
pub fn ffi_calculate_loudness_gain(
    integrated_lufs: Option<f64>,
    true_peak_db: Option<f64>,
    bands_db: Vec<f64>,
    normalize: bool,
) -> FfiLoudnessGain {
    let clamped_bands = ffi_clamp_eq_bands(bands_db);
    let max_eq_boost_db = clamped_bands
        .iter()
        .map(|b| b.gain_db)
        .fold(0.0_f64, f64::max);
    let has_positive_eq = clamped_bands.iter().any(|b| b.gain_db >= 0.05);
    let limiter_active = normalize || has_positive_eq;

    if !normalize {
        let ceiling = if has_positive_eq {
            LIMITER_TRUE_PEAK_CEILING_DB
        } else {
            0.0
        };
        return FfiLoudnessGain {
            target_lufs: TARGET_LOUDNESS_LUFS,
            true_peak_ceiling_db: ceiling,
            gain_db: 0.0,
            linear_gain: 1.0,
            limiter_active,
        };
    }

    let raw_gain_db = match integrated_lufs.filter(|v| v.is_finite()) {
        Some(lufs) => (TARGET_LOUDNESS_LUFS - lufs).clamp(-MAX_GAIN, MAX_GAIN),
        None => FALLBACK_MAKEUP_GAIN_DB,
    };

    let gain_db = match true_peak_db.filter(|v| v.is_finite()) {
        Some(tp) => {
            let max_safe_gain = NORMALIZED_TRUE_PEAK_CEILING_DB - tp - max_eq_boost_db;
            raw_gain_db.min(max_safe_gain).clamp(-MAX_GAIN, MAX_GAIN)
        }
        None => (raw_gain_db - (max_eq_boost_db * 0.25).min(3.0)).clamp(-MAX_GAIN, MAX_GAIN),
    };

    let linear_gain = 10.0_f64.powf(gain_db / 20.0);

    FfiLoudnessGain {
        target_lufs: TARGET_LOUDNESS_LUFS,
        true_peak_ceiling_db: NORMALIZED_TRUE_PEAK_CEILING_DB,
        gain_db,
        linear_gain,
        limiter_active,
    }
}

/// Computes equal-power (`cos` / `sin`) outgoing and incoming deck gains at `elapsed_seconds`
/// across a crossfade window clamped to `1..=12` seconds.
#[uniffi::export]
pub fn ffi_equal_power_crossfade(elapsed_seconds: f64, duration_seconds: u32) -> FfiCrossfadePoint {
    let clamped_duration = f64::from(duration_seconds.clamp(CROSSFADE_MIN, CROSSFADE_MAX));
    let safe_elapsed = if elapsed_seconds.is_finite() {
        elapsed_seconds.clamp(0.0, clamped_duration)
    } else {
        0.0
    };
    let progress = (safe_elapsed / clamped_duration).clamp(0.0, 1.0);
    let angle = progress * FRAC_PI_2;
    FfiCrossfadePoint {
        progress,
        elapsed_seconds: safe_elapsed,
        fade_out_gain: angle.cos(),
        fade_in_gain: angle.sin(),
    }
}

/// Samples an equal-power crossfade gain curve of `steps` points (`2..=512`) across `duration_seconds`.
#[uniffi::export]
pub fn ffi_equal_power_crossfade_curve(duration_seconds: u32, steps: u32) -> Vec<FfiCrossfadePoint> {
    let clamped_duration_u32 = duration_seconds.clamp(CROSSFADE_MIN, CROSSFADE_MAX);
    let clamped_duration = f64::from(clamped_duration_u32);
    let count = steps.clamp(2, 512);
    let denom = f64::from(count - 1);
    (0..count)
        .map(|i| {
            let elapsed = (f64::from(i) / denom) * clamped_duration;
            ffi_equal_power_crossfade(elapsed, clamped_duration_u32)
        })
        .collect()
}
