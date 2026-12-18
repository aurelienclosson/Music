//! The user's sound settings: equalizer, volume normalization, crossfade and streaming quality.
//!
//! They are kept with the other settings (settings.rs). This module holds their shape, checks them,
//! and turns them into what the audio engine understands: a chain of audio filters for mpv
//! (`filter_chain`) and a bitrate ceiling for the stream lookup (`Quality`).

use serde::{Deserialize, Serialize};

/// Centre of each equalizer band, in Hz.
pub const BANDS: [u32; 10] = [31, 62, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000];
/// The most a band may be raised or lowered, in dB.
pub const MAX_GAIN: f64 = 12.0;
pub const CROSSFADE_MIN: u32 = 1;
pub const CROSSFADE_MAX: u32 = 12;
pub const QUALITIES: [&str; 3] = ["low", "normal", "high"];

/// How good the stream is: the best one YouTube offers the account, or a lighter one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Low,
    Normal,
    High,
}

impl Quality {
    pub fn parse(name: &str) -> Self {
        match name {
            "low" => Self::Low,
            "normal" => Self::Normal,
            _ => Self::High,
        }
    }

    /// The highest bitrate (bits per second) the level accepts; `None` has no ceiling.
    pub fn ceiling(self) -> Option<u64> {
        match self {
            Self::Low => Some(80_000),
            Self::Normal => Some(160_000),
            Self::High => None,
        }
    }

    /// The same choice, written the way yt-dlp's format selector wants it (the fallback lookup).
    pub fn ytdlp_format(self) -> &'static str {
        match self {
            Self::Low => "bestaudio[abr<=80]/worstaudio/worst",
            Self::Normal => "bestaudio[abr<=160]/bestaudio/best",
            Self::High => "bestaudio/best",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Audio {
    /// Gain of each of the ten bands (`BANDS`), in dB. Empty is flat.
    pub bands: Vec<f64>,
    /// The end of a track fades into the start of the next one.
    pub crossfade: bool,
    /// How long that fade lasts.
    pub crossfade_seconds: u32,
    /// `low`, `normal` or `high`.
    pub quality: String,
    /// Tracks are brought to a similar loudness.
    pub normalize: bool,
}

impl Default for Audio {
    fn default() -> Self {
        Self { bands: Vec::new(), crossfade: false, crossfade_seconds: 5, quality: "high".into(), normalize: false }
    }
}

impl Audio {
    pub fn is_valid(&self) -> bool {
        (self.bands.is_empty() || self.bands.len() == BANDS.len() && self.bands.iter().all(|g| g.is_finite() && g.abs() <= MAX_GAIN))
            && (CROSSFADE_MIN..=CROSSFADE_MAX).contains(&self.crossfade_seconds)
            && QUALITIES.contains(&self.quality.as_str())
    }

    /// Replaces whatever is invalid (a file someone edited) with the default, band by band.
    pub fn sanitized(mut self) -> Self {
        let default = Self::default();
        if self.bands.len() != BANDS.len() || self.bands.iter().any(|g| !g.is_finite()) {
            self.bands = default.bands;
        } else {
            self.bands.iter_mut().for_each(|g| *g = g.clamp(-MAX_GAIN, MAX_GAIN));
        }
        self.crossfade_seconds = self.crossfade_seconds.clamp(CROSSFADE_MIN, CROSSFADE_MAX);
        if !QUALITIES.contains(&self.quality.as_str()) {
            self.quality = default.quality;
        }
        self
    }

    pub fn quality_level(&self) -> Quality {
        Quality::parse(&self.quality)
    }

    /// mpv's `af` value for the equalizer and the normalization; empty clears every filter.
    ///
    /// Raising bands can push the signal over full scale: a limiter keeps it clean. The
    /// normalization goes last, so that it also levels what the equalizer changed.
    pub fn filter_chain(&self) -> String {
        let mut filters: Vec<String> = BANDS
            .iter()
            .zip(&self.bands)
            .filter(|(_, gain)| gain.abs() >= 0.05)
            .map(|(hz, gain)| format!("equalizer=f={hz}:t=o:w=1:g={gain:.1}"))
            .collect();
        if self.bands.iter().any(|g| *g >= 0.05) {
            filters.push("alimiter=limit=0.95:level=0".into());
        }
        if self.normalize {
            filters.push("loudnorm=I=-14:TP=-1.5:LRA=11:linear=true".into());
        }
        if filters.is_empty() {
            String::new()
        } else {
            format!("lavfi=[{}]", filters.join(","))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_default_nothing_changes_the_sound() {
        let a = Audio::default();
        assert!(a.is_valid());
        assert!(!a.crossfade && !a.normalize);
        assert_eq!(a.crossfade_seconds, 5);
        assert_eq!(a.quality_level(), Quality::High);
        assert_eq!(a.filter_chain(), "");
    }

    #[test]
    fn a_flat_equalizer_adds_no_filter() {
        let a = Audio { bands: vec![0.0; 10], ..Audio::default() };
        assert_eq!(a.filter_chain(), "");
    }

    #[test]
    fn only_the_moved_bands_make_filters_and_boosts_get_a_limiter() {
        let mut bands = vec![0.0; 10];
        bands[0] = 4.0;
        bands[9] = -3.5;
        let chain = Audio { bands, ..Audio::default() }.filter_chain();
        assert_eq!(chain, "lavfi=[equalizer=f=31:t=o:w=1:g=4.0,equalizer=f=16000:t=o:w=1:g=-3.5,alimiter=limit=0.95:level=0]");
        let mut cut = vec![0.0; 10];
        cut[4] = -6.0;
        assert!(!Audio { bands: cut, ..Audio::default() }.filter_chain().contains("alimiter"), "a cut cannot clip");
    }

    #[test]
    fn normalization_comes_after_the_equalizer() {
        let a = Audio { normalize: true, ..Audio::default() };
        assert_eq!(a.filter_chain(), "lavfi=[loudnorm=I=-14:TP=-1.5:LRA=11:linear=true]");
        let mut bands = vec![0.0; 10];
        bands[2] = 2.0;
        let chain = Audio { bands, normalize: true, ..Audio::default() }.filter_chain();
        assert!(chain.find("equalizer").unwrap() < chain.find("loudnorm").unwrap());
    }

    #[test]
    fn invalid_values_are_refused_and_sanitized() {
        assert!(!Audio { bands: vec![0.0; 9], ..Audio::default() }.is_valid());
        assert!(!Audio { bands: vec![13.0; 10], ..Audio::default() }.is_valid());
        assert!(!Audio { crossfade_seconds: 0, ..Audio::default() }.is_valid());
        assert!(!Audio { crossfade_seconds: 13, ..Audio::default() }.is_valid());
        assert!(!Audio { quality: "ultra".into(), ..Audio::default() }.is_valid());
        let fixed = Audio { bands: vec![99.0; 10], crossfade_seconds: 40, quality: "x".into(), ..Audio::default() }.sanitized();
        assert!(fixed.is_valid());
        assert_eq!(fixed.bands, vec![MAX_GAIN; 10]);
        assert_eq!((fixed.crossfade_seconds, fixed.quality.as_str()), (CROSSFADE_MAX, "high"));
        assert!(Audio { bands: vec![0.0; 3], ..Audio::default() }.sanitized().bands.is_empty());
    }

    #[test]
    fn the_quality_levels_have_a_ceiling_and_a_selector() {
        assert_eq!(Quality::parse("low").ceiling(), Some(80_000));
        assert_eq!(Quality::parse("normal").ceiling(), Some(160_000));
        assert_eq!(Quality::parse("high").ceiling(), None);
        assert_eq!(Quality::parse("anything"), Quality::High);
        assert_eq!(Quality::High.ytdlp_format(), "bestaudio/best");
        assert!(Quality::Low.ytdlp_format().contains("abr<=80"));
    }
}
