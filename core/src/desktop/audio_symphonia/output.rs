//! Real-time wait-free CPAL hardware audio output (`ALSA` on Linux, `WASAPI` on Windows)
//! backed by a lock-free stereo `f32` ring buffer (`32768` samples = 128 KiB, ~341 ms at 48 kHz)
//! with zero heap allocations and zero mutexes on the real-time audio callback thread.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use symphonia::core::io::MediaSource;

use crate::desktop::seao_stream::SeaoStreamReader;

/// Power-of-two sample capacity (`32768` stereo `f32` samples = `16384` frames ~= 341 ms @ 48 kHz).
const RING_CAP_SAMPLES: usize = 32_768;
const RING_MASK: usize = RING_CAP_SAMPLES - 1;

/// Lock-free, wait-free bounded stereo ring buffer and atomic playback controls between the
/// decode worker thread and the real-time CPAL audio callback thread.
pub struct PcmRingBuffer {
    buf: Box<[AtomicU32]>,
    read_pos: AtomicUsize,
    write_pos: AtomicUsize,
    /// Monotonic flush generation (odd = flush in progress, even = steady state).
    /// Prevents an in-flight CPAL callback from rolling `read_pos` backwards across `clear()`.
    flush_gen: AtomicU64,
    /// Serializes non-real-time `clear()` callers only (never acquired on CPAL callback thread).
    clear_guard: Mutex<()>,
    gain_bits: AtomicU32,
    paused: AtomicBool,
    played_frames: AtomicU64,
    callback_ticks: AtomicU64,
    output_failed: AtomicBool,
    sample_rate: AtomicU32,
}

impl PcmRingBuffer {
    /// Allocates a fixed `128 KiB` lock-free stereo ring buffer (`RING_CAP_SAMPLES` samples).
    pub fn new(sample_rate: u32) -> Arc<Self> {
        let sr = sample_rate.max(8_000);
        let buf: Box<[AtomicU32]> = (0..RING_CAP_SAMPLES)
            .map(|_| AtomicU32::new(0))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Arc::new(Self {
            buf,
            read_pos: AtomicUsize::new(0),
            write_pos: AtomicUsize::new(0),
            flush_gen: AtomicU64::new(0),
            clear_guard: Mutex::new(()),
            gain_bits: AtomicU32::new(1.0_f32.to_bits()),
            paused: AtomicBool::new(true),
            played_frames: AtomicU64::new(0),
            callback_ticks: AtomicU64::new(0),
            output_failed: AtomicBool::new(false),
            sample_rate: AtomicU32::new(sr),
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Acquire).max(8_000)
    }

    pub fn set_sample_rate(&self, sample_rate: u32) {
        self.sample_rate
            .store(sample_rate.max(8_000), Ordering::Release);
    }

    pub fn callback_ticks(&self) -> u64 {
        self.callback_ticks.load(Ordering::Relaxed)
    }

    pub fn mark_output_failed(&self) {
        self.output_failed.store(true, Ordering::Release);
    }

    pub fn clear_output_failed(&self) {
        self.output_failed.store(false, Ordering::Release);
    }

    pub fn is_output_failed(&self) -> bool {
        self.output_failed.load(Ordering::Acquire)
    }

    pub const fn capacity_samples(&self) -> usize {
        RING_CAP_SAMPLES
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

    /// Pushes interleaved stereo `f32` samples from the single producer (decode worker thread).
    /// Returns the number of samples written (always even).
    pub fn push_stereo(&self, samples: &[f32]) -> usize {
        if (self.flush_gen.load(Ordering::Acquire) & 1) != 0 {
            return 0;
        }
        let write = self.write_pos.load(Ordering::Relaxed);
        let read = self.read_pos.load(Ordering::Acquire);
        let used = write.wrapping_sub(read);
        let free = RING_CAP_SAMPLES.saturating_sub(used);
        let to_write = samples.len().min(free) & !1;
        if to_write == 0 {
            return 0;
        }
        for (i, &sample) in samples[..to_write].iter().enumerate() {
            let slot = write.wrapping_add(i) & RING_MASK;
            self.buf[slot].store(sample.to_bits(), Ordering::Relaxed);
        }
        self.write_pos
            .store(write.wrapping_add(to_write), Ordering::Release);
        to_write
    }

    pub fn queued_samples(&self) -> usize {
        if (self.flush_gen.load(Ordering::Acquire) & 1) != 0 {
            return 0;
        }
        let write = self.write_pos.load(Ordering::Acquire);
        let read = self.read_pos.load(Ordering::Acquire);
        write.wrapping_sub(read).min(RING_CAP_SAMPLES)
    }

    /// Race-free non-blocking flush of queued PCM samples (safe from UI or decode thread while
    /// CPAL callback runs concurrently).
    pub fn clear(&self) {
        let _guard = self.clear_guard.lock().unwrap_or_else(|e| e.into_inner());
        self.flush_gen.fetch_add(1, Ordering::AcqRel);
        let write = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(write, Ordering::Release);
        self.flush_gen.fetch_add(1, Ordering::AcqRel);
    }

    pub fn played_frames(&self) -> u64 {
        self.played_frames.load(Ordering::Relaxed)
    }

    pub fn reset_played_frames(&self, frames: u64) {
        self.played_frames.store(frames, Ordering::Relaxed);
    }

    /// Wait-free, lock-free, zero-allocation real-time audio callback drain.
    pub(crate) fn drain_into<T>(&self, out: &mut [T], channels: usize)
    where
        T: Sample + FromSample<f32>,
    {
        self.callback_ticks.fetch_add(1, Ordering::Relaxed);
        let ch = channels.max(1);
        let gen_before = self.flush_gen.load(Ordering::Acquire);
        if self.paused.load(Ordering::Relaxed) || (gen_before & 1) != 0 {
            for s in out.iter_mut() {
                *s = T::EQUILIBRIUM;
            }
            return;
        }
        let gain = self.linear_gain();
        let start_read = self.read_pos.load(Ordering::Acquire);
        let mut read = start_read;
        let write = self.write_pos.load(Ordering::Acquire);
        let mut avail = write.wrapping_sub(read).min(RING_CAP_SAMPLES) & !1;

        let mut drained: u64 = 0;
        for frame in out.chunks_exact_mut(ch) {
            if avail >= 2 {
                let l = f32::from_bits(self.buf[read & RING_MASK].load(Ordering::Relaxed));
                let r =
                    f32::from_bits(self.buf[read.wrapping_add(1) & RING_MASK].load(Ordering::Relaxed));
                read = read.wrapping_add(2);
                avail -= 2;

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
        if drained > 0
            && self.flush_gen.load(Ordering::Acquire) == gen_before
            && self
                .read_pos
                .compare_exchange(start_read, read, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            && self.flush_gen.load(Ordering::Acquire) == gen_before
        {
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
        let (stream, ring, sample_rate) = open_default_stream(None)?;
        Ok(Self {
            _stream: stream,
            ring,
            sample_rate,
        })
    }

    /// Hot-reopens the OS default output device onto `existing_ring` after a WASAPI/ALSA device
    /// switch, headset plug/unplug, or stream error so playback recovers seamlessly without restart.
    pub fn reopen_for_ring(existing_ring: Arc<PcmRingBuffer>) -> Result<Self, String> {
        let (stream, ring, sample_rate) = open_default_stream(Some(existing_ring))?;
        ring.clear_output_failed();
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

fn open_default_stream(
    existing_ring: Option<Arc<PcmRingBuffer>>,
) -> Result<(Stream, Arc<PcmRingBuffer>, u32), String> {
    let host = cpal::default_host();
    let mut candidates: Vec<cpal::Device> = Vec::new();
    if let Some(default_dev) = host.default_output_device() {
        candidates.push(default_dev);
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(devices) = host.output_devices() {
            let mut preferred = Vec::new();
            let mut others = Vec::new();
            for dev in devices {
                let name = dev
                    .description()
                    .map(|d| d.name().to_ascii_lowercase())
                    .unwrap_or_default();
                if name == "pipewire" || name == "pulse" || name == "default" {
                    preferred.push(dev);
                } else {
                    others.push(dev);
                }
            }
            candidates.extend(preferred);
            candidates.extend(others.into_iter().take(4));
        }
    }
    if candidates.is_empty() {
        return Err("no_default_output_device".to_owned());
    }

    let mut last_err = String::from("no_default_output_device");
    for device in candidates {
        match open_stream_on_device(&device, existing_ring.clone()) {
            Ok(opened) => return Ok(opened),
            Err(err) => {
                log::debug!("cpal candidate device failed ({err}), trying fallback");
                last_err = err;
            }
        }
    }
    Err(last_err)
}

fn open_stream_on_device(
    device: &cpal::Device,
    existing_ring: Option<Arc<PcmRingBuffer>>,
) -> Result<(Stream, Arc<PcmRingBuffer>, u32), String> {
    let mut attempts: Vec<(SampleFormat, StreamConfig)> = Vec::new();
    if let Ok(supported) = device.default_output_config() {
        let fmt = supported.sample_format();
        attempts.push((fmt, supported.into()));
    }
    if let Ok(ranges) = device.supported_output_configs() {
        let mut fallback_cfgs: Vec<(u8, SampleFormat, StreamConfig)> = Vec::new();
        for range in ranges {
            let fmt = range.sample_format();
            let fmt_rank = match fmt {
                SampleFormat::F32 => 0,
                SampleFormat::I32 => 1,
                SampleFormat::I16 => 2,
                SampleFormat::U16 | SampleFormat::U32 | SampleFormat::F64 => 3,
                _ => continue,
            };
            let ch = range.channels();
            if ch == 0 || ch > 8 {
                continue;
            }
            let min_sr = range.min_sample_rate();
            let max_sr = range.max_sample_rate();
            let sr = if (min_sr..=max_sr).contains(&48_000) {
                48_000
            } else if (min_sr..=max_sr).contains(&44_100) {
                44_100
            } else {
                max_sr
            };
            let stereo_rank = u8::from(ch != 2);
            let cfg: StreamConfig = range.with_sample_rate(sr).into();
            fallback_cfgs.push((stereo_rank * 8 + fmt_rank, fmt, cfg));
        }
        fallback_cfgs.sort_by_key(|(rank, _, _)| *rank);
        for (_, fmt, cfg) in fallback_cfgs.into_iter().take(4) {
            attempts.push((fmt, cfg));
        }
    }
    if attempts.is_empty() {
        return Err("output_config_error: no supported output configs".to_owned());
    }

    let mut last_err = String::from("output_config_error");
    for (sample_format, config) in attempts {
        let sample_rate = config.sample_rate;
        let channels = usize::from(config.channels).max(1);
        let ring = match existing_ring.as_ref() {
            Some(r) => {
                r.set_sample_rate(sample_rate);
                Arc::clone(r)
            }
            None => PcmRingBuffer::new(sample_rate),
        };
        let built = match sample_format {
            SampleFormat::F32 => build_typed_stream::<f32>(device, config, channels, &ring),
            SampleFormat::I32 => build_typed_stream::<i32>(device, config, channels, &ring),
            SampleFormat::I16 => build_typed_stream::<i16>(device, config, channels, &ring),
            SampleFormat::U16 => build_typed_stream::<u16>(device, config, channels, &ring),
            SampleFormat::U32 => build_typed_stream::<u32>(device, config, channels, &ring),
            SampleFormat::F64 => build_typed_stream::<f64>(device, config, channels, &ring),
            other => Err(format!("unsupported_sample_format: {other:?}")),
        };
        match built {
            Ok(stream) => match stream.play() {
                Ok(()) => return Ok((stream, ring, sample_rate)),
                Err(e) => last_err = format!("output_stream_play_failed: {e}"),
            },
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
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
    let ring_err = Arc::clone(ring);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                ring_cb.drain_into(data, channels);
            },
            move |err| {
                log::warn!("cpal output stream error (scheduling auto-recovery): {err}");
                ring_err.mark_output_failed();
            },
            None,
        )
        .map_err(|e| format!("build_output_stream_failed: {e}"))
}

/// Shared 2-thread background Tokio runtime dedicated to Symphonia HTTP range fetches so urgent
/// page opens never contend behind background next-page prefetches.
pub(crate) fn shared_audio_tokio_handle() -> Result<tokio::runtime::Handle, String> {
    use std::sync::OnceLock;
    static AUDIO_RT: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    let res = AUDIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("seaow-audio-net")
            .build()
            .map_err(|e| format!("audio_tokio_init_failed: {e}"))
    });
    match res {
        Ok(rt) => Ok(rt.handle().clone()),
        Err(e) => Err(e.clone()),
    }
}

/// Extracts exact track duration from YouTube adaptive stream `dur=<seconds>` query parameter when
/// the Matroska/WebM container omits track duration headers.
pub(crate) fn extract_url_duration_secs(url: &str) -> Option<f64> {
    let parsed = url::Url::parse(url).ok()?;
    for (k, v) in parsed.query_pairs() {
        if k == "dur" {
            if let Ok(d) = v.parse::<f64>() {
                if d.is_finite() && d > 0.5 && d < 86_400.0 {
                    return Some(d);
                }
            }
        }
    }
    None
}

struct SeaoSourceInner {
    reader: SeaoStreamReader,
    cursor: u64,
}

/// In-RAM `.seao` v2 `MediaSource` backed directly by [`SeaoStreamReader`].
pub struct SeaoMediaSource {
    inner: Mutex<SeaoSourceInner>,
    payload_len: u64,
    cancelled: Arc<AtomicBool>,
}

impl SeaoMediaSource {
    pub fn new(reader: SeaoStreamReader, cancelled: Arc<AtomicBool>) -> Self {
        let payload_len = reader.payload_len();
        Self {
            inner: Mutex::new(SeaoSourceInner { reader, cursor: 0 }),
            payload_len,
            cancelled,
        }
    }
}

impl Read for SeaoMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let n = guard
            .reader
            .read_into(buf)
            .map_err(|e| io::Error::other(format!("seao read failed: {e}")))?;
        guard.cursor = guard.cursor.saturating_add(n as u64);
        Ok(n)
    }
}

impl Seek for SeaoMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let target: i128 = match pos {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(d) => i128::from(guard.cursor) + i128::from(d),
            SeekFrom::End(d) => i128::from(self.payload_len) + i128::from(d),
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative seek position",
            ));
        }
        let clamped = u64::try_from(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "seek overflow"))?
            .min(self.payload_len);
        let new_pos = guard
            .reader
            .seek_to(clamped)
            .map_err(|e| io::Error::other(format!("seao seek failed: {e}")))?;
        guard.cursor = new_pos;
        Ok(new_pos)
    }
}

impl MediaSource for SeaoMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.payload_len)
    }
}
