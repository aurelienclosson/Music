//! Video-surface descriptor and scrubbed diagnostic helper retained for window-mode coordination
//! without any `libmpv` or `libloading` runtime dependency.

pub use engine::desktop::mpv_ffi::scrub_diagnostic;

/// Desired video-surface configuration for window-mode state coordination (`headless_audio` vs
/// embedded GPU handle). Audio playback itself runs 100% in pure Rust via `SymphoniaClient`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpvVideoSurfaceConfig {
    pub vo: &'static str,
    pub vid: &'static str,
    pub wid: Option<u64>,
}

impl Default for MpvVideoSurfaceConfig {
    fn default() -> Self {
        Self::headless_audio()
    }
}

impl MpvVideoSurfaceConfig {
    pub const fn headless_audio() -> Self {
        Self {
            vo: "null",
            vid: "no",
            wid: None,
        }
    }

    pub const fn embedded_gpu(wid: u64) -> Option<Self> {
        if wid == 0 {
            None
        } else {
            Some(Self {
                vo: "gpu",
                vid: "auto",
                wid: Some(wid),
            })
        }
    }

    #[cfg(test)]
    pub fn to_mpv_properties(self) -> Vec<(&'static str, String)> {
        let mut props = vec![
            ("config", "no".into()),
            ("ytdl", "no".into()),
            ("vo", self.vo.into()),
            ("vid", self.vid.into()),
        ];
        if let Some(wid) = self.wid {
            props.push(("wid", wid.to_string()));
        }
        props
    }
}
