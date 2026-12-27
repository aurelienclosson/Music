//! Real-time CPAL hardware audio output (`ALSA` on Linux, `WASAPI` on Windows) backed by a
//! bounded stereo `f32` ring buffer (~0.4 s ~= 150 KiB) with non-blocking callback drains.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

/// Shared bounded stereo ring buffer and atomic playback controls between the decode thread and
/// the real-time CPAL output callback.
pub struct PcmRingBuffer {
    inner: Mutex<RingStorage>,
    gain_bits: AtomicU32,
    paused: AtomicBool,
    played_frames: AtomicU64,
    sample_rate: u32,
}

struct RingStorage {
    buf: Vec<f32>,
    read_idx: usize,
    write_idx: usize,
    len: usize,
    cap: usize,
}

impl RingStorage {
    fn new(capacity_samples: usize) -> Self {
        let cap = capacity_samples.max(2048) & !1; // always even (stereo frames)
        Self {
            buf: vec![0.0; cap],
            read_idx: 0,
            write_idx: 0,
            len: 0,
            cap,
        }
    }

    fn free_samples(&self) -> usize {
        self.cap - self.len
    }

    fn push_slice(&mut self, samples: &[f32]) -> usize {
        let avail = self.free_samples();
        // Keep stereo alignment.
        let to_write = samples.len().min(avail) & !1;
        if to_write == 0 {
            return 0;
        }
        let first = (self.cap - self.write_idx).min(to_write);
        self.buf[self.write_idx..self.write_idx + first].copy_from_slice(&samples[..first]);
        let rem = to_write - first;
        if rem > 0 {
            self.buf[..rem].copy_from_slice(&samples[first..to_write]);
        }
        self.write_idx = (self.write_idx + to_write) % self.cap;
        self.len += to_write;
        to_write
    }

    fn pop_stereo_frame(&mut self) -> Option<(f32, f32)> {
        if self.len < 2 {
            return None;
        }
        let l = self.buf[self.read_idx];
        let r = self.buf[(self.read_idx + 1) % self.cap];
        self.read_idx = (self.read_idx + 2) % self.cap;
        self.len -= 2;
        Some((l, r))
    }

    fn clear(&mut self) {
        self.read_idx = 0;
        self.write_idx = 0;
        self.len = 0;
    }
}

impl PcmRingBuffer {
    /// Allocates a ~0.4 s stereo ring buffer (`sample_rate * 2 * 0.4` samples, <= ~160 KiB).
    pub fn new(sample_rate: u32) -> Arc<Self> {
        let sr = sample_rate.max(8_000);
        let frames = ((sr as usize) * 2 / 5).clamp(4_096, 24_576);
        Arc::new(Self {
            inner: Mutex::new(RingStorage::new(frames * 2)),
            gain_bits: AtomicU32::new(1.0_f32.to_bits()),
            paused: AtomicBool::new(true),
            played_frames: AtomicU64::new(0),
            sample_rate: sr,
        })
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn set_linear_gain(&self, gain: f32) {
        let clamped = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.gain_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn linear_gain(&self) -> f32 {
        f32::from_bits(self.gain_bits.load(Ordering::Relaxed))
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn push_stereo(&self, samples: &[f32]) -> usize {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.push_slice(samples)
    }

    pub fn queued_samples(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len
    }

    pub fn clear(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub fn played_frames(&self) -> u64 {
        self.played_frames.load(Ordering::Relaxed)
    }

    pub fn reset_played_frames(&self, frames: u64) {
        self.played_frames.store(frames, Ordering::Relaxed);
    }

    /// Real-time audio callback drain: never blocks; writes silence when paused or underrun.
    fn drain_into<T>(&self, out: &mut [T], channels: usize)
    where
        T: Sample + FromSample<f32>,
    {
        let ch = channels.max(1);
        if self.paused.load(Ordering::Relaxed) {
            for s in out.iter_mut() {
                *s = T::EQUILIBRIUM;
            }
            return;
        }
        let gain = self.linear_gain();
        let Ok(mut guard) = self.inner.try_lock() else {
            for s in out.iter_mut() {
                *s = T::EQUILIBRIUM;
            }
            return;
        };

        let mut drained: u64 = 0;
        for frame in out.chunks_exact_mut(ch) {
            if let Some((l, r)) = guard.pop_stereo_frame() {
                let lg = (l * gain).clamp(-1.0, 1.0);
                let rg = (r * gain).clamp(-1.0, 1.0);
                if ch == 1 {
                    frame[0] = T::from_sample_((lg + rg) * 0.5);
                } else {
                    frame[0] = T::from_sample_(lg);
                    frame[1] = T::from_sample_(rg);
                    for extra in frame.iter_mut().skip(2) {
                        *extra = T::EQUILIBRIUM;
                    }
                }
                drained += 1;
            } else {
                for s in frame.iter_mut() {
                    *s = T::EQUILIBRIUM;
                }
            }
        }
        if drained > 0 {
            self.played_frames.fetch_add(drained, Ordering::Relaxed);
        }
    }
}

/// Live CPAL output stream handle owned by a single [`super::SymphoniaClient`] deck.
pub struct CpalAudioOutput {
    _stream: Stream,
    ring: Arc<PcmRingBuffer>,
    sample_rate: u32,
}

impl CpalAudioOutput {
    /// Opens the OS default hardware output device (ALSA on Linux, WASAPI on Windows).
    /// Returns `Err` cleanly on headless CI hosts with no audio hardware.
    pub fn try_open() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no_default_output_device".to_owned())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("output_config_error: {e}"))?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let sample_rate = config.sample_rate;
        let channels = usize::from(config.channels).max(1);
        let ring = PcmRingBuffer::new(sample_rate);

        let stream = match sample_format {
            SampleFormat::F32 => build_typed_stream::<f32>(&device, config, channels, &ring)?,
            SampleFormat::I16 => build_typed_stream::<i16>(&device, config, channels, &ring)?,
            SampleFormat::U16 => build_typed_stream::<u16>(&device, config, channels, &ring)?,
            other => return Err(format!("unsupported_sample_format: {other:?}")),
        };

        stream
            .play()
            .map_err(|e| format!("output_stream_play_failed: {e}"))?;

        Ok(Self {
            _stream: stream,
            ring,
            sample_rate,
        })
    }

    pub fn ring(&self) -> Arc<PcmRingBuffer> {
        Arc::clone(&self.ring)
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

fn build_typed_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    ring: &Arc<PcmRingBuffer>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let ring_cb = Arc::clone(ring);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                ring_cb.drain_into(data, channels);
            },
            |err| {
                log::warn!("cpal output stream error: {err}");
            },
            None,
        )
        .map_err(|e| format!("build_output_stream_failed: {e}"))
}
