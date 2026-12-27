//! Pure-Rust real-time audio DSP pipeline for the Symphonia desktop backend:
//! - 10-band Robert Bristow-Johnson (RBJ) peaking biquad equalizer matching `crate::audio::BANDS`
//! - Adaptive EBU R128-style RMS loudness normalizer (`normalize`)
//! - Smooth soft-knee true-peak limiter (`<= 0.94`) preventing clipping on EQ boosts
//! - Cubic Hermite stereo resampler (`src_rate` -> `dst_rate`) and channel downmixer

use std::f64::consts::PI;

use crate::audio::{Audio, BANDS};

const PEAK_KNEE: f32 = 0.85;
const PEAK_CEILING: f32 = 0.94;
const NORM_TARGET_RMS: f32 = 0.1995; // ~ -14 dBFS
const NORM_MIN_GAIN: f32 = 0.25;
const NORM_MAX_GAIN: f32 = 3.0;
const NORM_SILENCE_RMS: f32 = 0.003;

/// Single stereo Direct Form II Transposed biquad filter section.
#[derive(Debug, Clone)]
struct BiquadSection {
    active: bool,
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: [f64; 2],
    z2: [f64; 2],
}

impl BiquadSection {
    fn bypass() -> Self {
        Self {
            active: false,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    /// Computes RBJ Audio EQ Cookbook peaking filter coefficients (1-octave bandwidth, Q ~= 1.414).
    fn peaking(freq_hz: f64, gain_db: f64, sample_rate: f64) -> Self {
        if !gain_db.is_finite() || gain_db.abs() < 0.05 || sample_rate <= 0.0 {
            return Self::bypass();
        }
        let nyquist = sample_rate * 0.48;
        if freq_hz <= 0.0 || freq_hz >= nyquist {
            return Self::bypass();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        // 1-octave bandwidth (matching mpv `t=o:w=1`) -> Q = sqrt(2) / 2 * 2 = ~1.4142
        let alpha = sin_w0 / (2.0 * std::f64::consts::SQRT_2);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            active: true,
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    #[inline]
    fn process_sample(&mut self, ch: usize, x: f64) -> f64 {
        if !self.active {
            return x;
        }
        let y = self.b0 * x + self.z1[ch];
        self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
        self.z2[ch] = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
    }
}

/// Complete real-time stereo DSP chain: 10-band EQ -> adaptive loudness normalizer -> soft limiter.
#[derive(Debug, Clone)]
pub struct DspChain {
    sample_rate: u32,
    settings: Audio,
    sections: Vec<BiquadSection>,
    has_active_eq: bool,
    has_boost: bool,
    rms_sq_env: f32,
    norm_gain: f32,
}

impl DspChain {
    pub fn new(sample_rate: u32, settings: &Audio) -> Self {
        let clean = settings.clone().sanitized();
        let mut chain = Self {
            sample_rate: sample_rate.max(8_000),
            settings: clean,
            sections: Vec::with_capacity(BANDS.len()),
            has_active_eq: false,
            has_boost: false,
            rms_sq_env: NORM_TARGET_RMS * NORM_TARGET_RMS,
            norm_gain: 1.0,
        };
        chain.rebuild_filters();
        chain
    }

    pub fn update_settings(&mut self, settings: &Audio) {
        self.settings = settings.clone().sanitized();
        self.rebuild_filters();
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let clamped = sample_rate.max(8_000);
        if self.sample_rate != clamped {
            self.sample_rate = clamped;
            self.rebuild_filters();
        }
    }

    pub fn reset(&mut self) {
        for section in &mut self.sections {
            section.reset();
        }
        self.rms_sq_env = NORM_TARGET_RMS * NORM_TARGET_RMS;
        self.norm_gain = 1.0;
    }

    fn rebuild_filters(&mut self) {
        self.sections.clear();
        self.has_active_eq = false;
        self.has_boost = false;
        let sr = f64::from(self.sample_rate);
        for (idx, &freq_hz) in BANDS.iter().enumerate() {
            let gain = self.settings.bands.get(idx).copied().unwrap_or(0.0);
            if gain >= 0.05 {
                self.has_boost = true;
            }
            let sec = BiquadSection::peaking(f64::from(freq_hz), gain, sr);
            if sec.active {
                self.has_active_eq = true;
            }
            self.sections.push(sec);
        }
    }

    /// Processes interleaved stereo `f32` PCM (`[L, R, L, R, ...]`) in place.
    pub fn process_stereo_interleaved(&mut self, pcm: &mut [f32]) {
        if pcm.is_empty() {
            return;
        }
        let normalize = self.settings.normalize;
        let need_limiter = self.has_boost || normalize;
        if !self.has_active_eq && !normalize {
            return;
        }

        let frames = pcm.len() / 2;
        let rms_alpha = 1.0 - (-1.0 / (0.35 * self.sample_rate as f32)).exp();
        let gain_attack = 1.0 - (-1.0 / (0.15 * self.sample_rate as f32)).exp();
        let gain_release = 1.0 - (-1.0 / (1.20 * self.sample_rate as f32)).exp();

        for i in 0..frames {
            let idx = i * 2;
            let mut l = f64::from(pcm[idx]);
            let mut r = f64::from(pcm[idx + 1]);

            if self.has_active_eq {
                for sec in &mut self.sections {
                    if sec.active {
                        l = sec.process_sample(0, l);
                        r = sec.process_sample(1, r);
                    }
                }
            }

            let mut lf = l as f32;
            let mut rf = r as f32;

            if normalize {
                let energy = 0.5 * (lf * lf + rf * rf);
                self.rms_sq_env += rms_alpha * (energy - self.rms_sq_env);
                let rms = self.rms_sq_env.max(0.0).sqrt();
                let target_gain = if rms > NORM_SILENCE_RMS {
                    (NORM_TARGET_RMS / rms).clamp(NORM_MIN_GAIN, NORM_MAX_GAIN)
                } else {
                    self.norm_gain
                };
                let coeff = if target_gain < self.norm_gain {
                    gain_attack
                } else {
                    gain_release
                };
                self.norm_gain += coeff * (target_gain - self.norm_gain);
                lf *= self.norm_gain;
                rf *= self.norm_gain;
            }

            if need_limiter {
                lf = soft_limit_sample(lf);
                rf = soft_limit_sample(rf);
            }

            pcm[idx] = if lf.is_finite() { lf } else { 0.0 };
            pcm[idx + 1] = if rf.is_finite() { rf } else { 0.0 };
        }
    }
}

/// Soft-knee hyperbolic tangent peak limiter bounding samples strictly within `[-0.94, +0.94]`.
#[inline]
pub fn soft_limit_sample(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let ax = x.abs();
    if ax <= PEAK_KNEE {
        return x;
    }
    let headroom = PEAK_CEILING - PEAK_KNEE;
    let excess = (ax - PEAK_KNEE) / headroom;
    let limited = PEAK_KNEE + headroom * excess.tanh();
    limited.copysign(x)
}

/// Converts interleaved multi-channel `f32` PCM into stereo `[L, R, ...]` inside `out`.
pub fn downmix_to_stereo(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    if channels == 0 || interleaved.is_empty() {
        return;
    }
    let frames = interleaved.len() / channels;
    out.reserve(frames * 2);
    match channels {
        1 => {
            for &s in interleaved {
                out.push(s);
                out.push(s);
            }
        }
        2 => {
            out.extend_from_slice(&interleaved[..frames * 2]);
        }
        ch => {
            let scale = 1.0 / ((ch as f32) * 0.5).sqrt();
            for frame in interleaved.chunks_exact(ch) {
                let mut l = frame[0];
                let mut r = frame[1];
                if ch >= 3 {
                    // Fold center + surrounds gently into stereo.
                    let center = frame[2] * std::f32::consts::FRAC_1_SQRT_2;
                    l += center;
                    r += center;
                }
                for (c_idx, &s) in frame.iter().enumerate().skip(3) {
                    if c_idx % 2 == 0 {
                        r += s * 0.5;
                    } else {
                        l += s * 0.5;
                    }
                }
                out.push(l * scale);
                out.push(r * scale);
            }
        }
    }
}

/// Stateful cubic Hermite stereo resampler converting `src_rate` Hz -> `dst_rate` Hz.
#[derive(Debug, Clone)]
pub struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    frac_pos: f64,
    /// Last 3 input stereo frames `[f(n-3), f(n-2), f(n-1)]` retained across packet boundaries.
    history: [[f32; 2]; 3],
    primed: bool,
}

impl StereoResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        Self {
            src_rate: src_rate.max(1),
            dst_rate: dst_rate.max(1),
            frac_pos: 0.0,
            history: [[0.0; 2]; 3],
            primed: false,
        }
    }

    pub fn set_rates(&mut self, src_rate: u32, dst_rate: u32) {
        let s = src_rate.max(1);
        let d = dst_rate.max(1);
        if self.src_rate != s || self.dst_rate != d {
            self.src_rate = s;
            self.dst_rate = d;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.frac_pos = 0.0;
        self.history = [[0.0; 2]; 3];
        self.primed = false;
    }

    /// Resamples interleaved stereo `input` into `output` (appending stereo samples).
    pub fn resample_stereo(&mut self, input: &[f32], output: &mut Vec<f32>) {
        output.clear();
        let in_frames = input.len() / 2;
        if in_frames == 0 {
            return;
        }
        if self.src_rate == self.dst_rate {
            output.extend_from_slice(&input[..in_frames * 2]);
            return;
        }

        let step = f64::from(self.src_rate) / f64::from(self.dst_rate);
        let est_out = ((in_frames as f64) / step).ceil() as usize + 4;
        output.reserve(est_out * 2);

        if !self.primed {
            let first = [input[0], input[1]];
            self.history = [first, first, first];
            self.primed = true;
        }

        // Virtual timeline: indices 0, 1, 2 are history[0..3]; indices 3..3+in_frames are input.
        let total_frames = 3 + in_frames;
        let get_frame = |idx: usize| -> [f32; 2] {
            if idx < 3 {
                self.history[idx]
            } else {
                let k = (idx - 3).min(in_frames - 1);
                [input[k * 2], input[k * 2 + 1]]
            }
        };

        // Keep 1 lookahead sample for Catmull-Rom cubic interpolation (`i + 2 < total_frames`).
        let mut pos = 1.0 + self.frac_pos;
        let limit = (total_frames - 2) as f64;
        while pos < limit {
            let idx = pos.floor() as usize;
            let t = (pos - idx as f64) as f32;
            let p0 = get_frame(idx.saturating_sub(1));
            let p1 = get_frame(idx);
            let p2 = get_frame(idx + 1);
            let p3 = get_frame(idx + 2);
            output.push(hermite(p0[0], p1[0], p2[0], p3[0], t));
            output.push(hermite(p0[1], p1[1], p2[1], p3[1], t));
            pos += step;
        }

        self.frac_pos = (pos - (in_frames as f64) - 1.0).max(0.0);

        // Slide history window to the last 3 frames of the combined buffer.
        let next_history = [
            get_frame(total_frames - 3),
            get_frame(total_frames - 2),
            get_frame(total_frames - 1),
        ];
        self.history = next_history;
    }
}

#[inline]
fn hermite(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c0 = y1;
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + c0
}
