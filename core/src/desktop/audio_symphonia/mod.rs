//! Pure-Rust Desktop audio engine built on `symphonia 0.6.1` + `symphonia-opus 0.1.3` +
//! `cpal 0.18.2`.
//!
//! Replaces `libmpv` as the default Seaow Music desktop audio backend with zero external dynamic
//! libraries (`mpv-2.dll` / `libmpv.so.2`), zero plaintext temp files for `.seao` v2 offline
//! tracks, 10-band RBJ biquad EQ, adaptive loudness normalization, and bounded ~2 MiB HTTP range
//! streaming.

pub mod dsp;
pub mod output;
pub mod stream_source;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_opus::OpusDecoder;

use crate::audio::Audio;
use crate::desktop::mpv_ffi::MpvPolledEvent;
use crate::desktop::seao_stream::{parse_seao_uri, volatile_zeroize, SeaoStreamReader};
use crate::runtime::SeaowRuntime;

use self::dsp::{downmix_to_stereo, DspChain, StereoResampler};
use self::output::{CpalAudioOutput, PcmRingBuffer};
use self::stream_source::{HttpRangeMediaSource, SeaoMediaSource};

/// Builds the canonical Seaow Music Symphonia codec registry (all enabled codecs + pure-Rust
/// `symphonia-opus` registered at `Tier::Fallback`).
pub fn build_codec_registry() -> CodecRegistry {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
    codecs
}

/// Decodes a `MediaSource` completely into interleaved stereo `f32` PCM (`(sample_rate, pcm)`).
/// Used for deterministic headless verification of WAV, Opus, and `.seao` v2 decoding.
#[cfg(test)]
pub(crate) fn decode_media_source_to_pcm(
    source: Box<dyn MediaSource>,
    hint_ext: Option<&str>,
) -> Result<(u32, Vec<f32>), String> {
    let codecs = build_codec_registry();
    let mss = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = hint_ext {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("probe_failed: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| format.first_track(TrackType::Audio))
        .ok_or_else(|| "no_audio_track".to_owned())?;
    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "no_audio_codec_params".to_owned())?
        .clone();
    let mut decoder = codecs
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("decoder_init_failed: {e}"))?;

    let mut out_rate = codec_params.sample_rate.unwrap_or(48_000);
    let mut pcm_out = Vec::new();
    let mut raw_interleaved = Vec::new();
    let mut stereo_buf = Vec::new();

    while let Some(packet) = format
        .next_packet()
        .map_err(|e| format!("next_packet_failed: {e}"))?
    {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("decode_failed: {e}")),
        };
        if decoded.is_empty() {
            continue;
        }
        out_rate = decoded.spec().rate().max(1);
        let channels = decoded.num_planes().max(1);
        raw_interleaved.clear();
        decoded.copy_to_vec_interleaved::<f32>(&mut raw_interleaved);
        downmix_to_stereo(&raw_interleaved, channels, &mut stereo_buf);
        pcm_out.extend_from_slice(&stereo_buf);
    }
    Ok((out_rate, pcm_out))
}

enum DecodeCmd {
    Load {
        url: String,
        user_agent: Option<String>,
        start_secs: Option<f64>,
        auto_play: bool,
        cancel: Arc<AtomicBool>,
    },
    Seek(f64),
    UpdateAudio(Audio),
    Stop,
    Shutdown,
}

struct SharedTelemetry {
    events: Vec<MpvPolledEvent>,
    position_secs: f64,
    duration_secs: Option<f64>,
    eof_reached: bool,
    buffering: bool,
}

impl SharedTelemetry {
    fn new() -> Self {
        Self {
            events: Vec::new(),
            position_secs: 0.0,
            duration_secs: None,
            eof_reached: false,
            buffering: false,
        }
    }
}

/// Live pure-Rust Symphonia + CPAL playback deck client.
pub struct SymphoniaClient {
    _output: CpalAudioOutput,
    ring: Arc<PcmRingBuffer>,
    cmd_tx: Sender<DecodeCmd>,
    telemetry: Arc<Mutex<SharedTelemetry>>,
    active_cancel: Mutex<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    load_seq: AtomicU64,
}

impl Drop for SymphoniaClient {
    fn drop(&mut self) {
        self.cancel_active_stream();
        self.ring.set_paused(true);
        self.ring.clear();
        let _ = self.cmd_tx.send(DecodeCmd::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl SymphoniaClient {
    /// Attempts to open a CPAL hardware output deck and spawn its background Symphonia decode
    /// worker. Returns `Err` cleanly on headless hosts with no audio output device.
    pub fn try_open(runtime: Arc<SeaowRuntime>) -> Result<Self, String> {
        let output = CpalAudioOutput::try_open()?;
        let ring = output.ring();
        let output_rate = output.sample_rate();
        let telemetry = Arc::new(Mutex::new(SharedTelemetry::new()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<DecodeCmd>();

        let worker_ring = Arc::clone(&ring);
        let worker_tel = Arc::clone(&telemetry);
        let worker = std::thread::Builder::new()
            .name("seaow-symphonia".into())
            .spawn(move || {
                decode_worker_loop(runtime, worker_ring, output_rate, worker_tel, cmd_rx);
            })
            .map_err(|e| format!("symphonia_worker_spawn_failed: {e}"))?;

        Ok(Self {
            _output: output,
            ring,
            cmd_tx,
            telemetry,
            active_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            worker: Some(worker),
            load_seq: AtomicU64::new(0),
        })
    }

    fn cancel_active_stream(&self) {
        let guard = self.active_cancel.lock().unwrap_or_else(|e| e.into_inner());
        guard.store(true, Ordering::SeqCst);
    }

    pub fn load_url_with_options(
        &self,
        url: &str,
        user_agent: Option<&str>,
        start_seconds: Option<f64>,
        auto_play: bool,
    ) -> Result<(), String> {
        self.load_seq.fetch_add(1, Ordering::SeqCst);
        let next_cancel = Arc::new(AtomicBool::new(false));
        {
            let mut guard = self.active_cancel.lock().unwrap_or_else(|e| e.into_inner());
            guard.store(true, Ordering::SeqCst);
            *guard = Arc::clone(&next_cancel);
        }
        self.ring.set_paused(!auto_play);
        self.ring.clear();
        {
            let mut tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
            tel.eof_reached = false;
            tel.buffering = true;
            tel.position_secs = start_seconds.filter(|s| s.is_finite() && *s >= 0.0).unwrap_or(0.0);
        }
        self.cmd_tx
            .send(DecodeCmd::Load {
                url: url.to_owned(),
                user_agent: user_agent.map(str::to_owned),
                start_secs: start_seconds,
                auto_play,
                cancel: next_cancel,
            })
            .map_err(|_| "symphonia_worker_disconnected".to_owned())
    }

    pub fn set_paused(&self, paused: bool) {
        self.ring.set_paused(paused);
    }

    pub fn seek_seconds(&self, position_secs: f64) {
        let clamped = if position_secs.is_finite() {
            position_secs.max(0.0)
        } else {
            0.0
        };
        let _ = self.cmd_tx.send(DecodeCmd::Seek(clamped));
    }

    /// Applies perceptual `0.0..=100.0` volume scale (matching `perceptual_mpv_volume`) + mute.
    pub fn set_volume_float(&self, mpv_vol: f64, muted: bool) {
        let linear = if muted || !mpv_vol.is_finite() {
            0.0
        } else {
            (mpv_vol.clamp(0.0, 100.0) / 100.0) as f32
        };
        self.ring.set_linear_gain(linear);
    }

    pub fn set_audio_settings(&self, settings: Audio) {
        let _ = self.cmd_tx.send(DecodeCmd::UpdateAudio(settings.sanitized()));
    }

    pub fn stop(&self) {
        self.cancel_active_stream();
        self.ring.set_paused(true);
        self.ring.clear();
        {
            let mut tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
            tel.buffering = false;
            tel.eof_reached = false;
            tel.position_secs = 0.0;
            tel.duration_secs = None;
            tel.events.clear();
        }
        let _ = self.cmd_tx.send(DecodeCmd::Stop);
    }

    pub fn poll_events(&self) -> Vec<MpvPolledEvent> {
        let mut tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut tel.events)
    }

    pub fn position_seconds(&self) -> Option<f64> {
        let tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        Some(tel.position_secs)
    }

    pub fn duration_seconds(&self) -> Option<f64> {
        let tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        tel.duration_secs
    }

    pub fn is_eof_reached(&self) -> bool {
        let tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        tel.eof_reached
    }

    pub fn is_paused_for_cache(&self) -> bool {
        let tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        tel.buffering
    }
}

struct ActiveStream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    src_rate: u32,
    base_pos_secs: f64,
    cancel: Arc<AtomicBool>,
    resampler: StereoResampler,
    decoder_eof: bool,
}

fn decode_worker_loop(
    runtime: Arc<SeaowRuntime>,
    ring: Arc<PcmRingBuffer>,
    output_rate: u32,
    telemetry: Arc<Mutex<SharedTelemetry>>,
    cmd_rx: Receiver<DecodeCmd>,
) {
    let codecs = build_codec_registry();
    let mut audio_settings = Audio::default().sanitized();
    let mut dsp = DspChain::new(output_rate, &audio_settings);
    let mut active: Option<ActiveStream> = None;
    let mut raw_buf: Vec<f32> = Vec::with_capacity(4096);
    let mut stereo_buf: Vec<f32> = Vec::with_capacity(4096);
    let mut resampled_buf: Vec<f32> = Vec::with_capacity(4096);

    loop {
        // Always drain pending control commands first so Load/Seek/Stop preempt promptly.
        let next_cmd = if active.is_some() {
            match cmd_rx.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        } else {
            match cmd_rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            }
        };

        if let Some(cmd) = next_cmd {
            match cmd {
                DecodeCmd::Shutdown => break,
                DecodeCmd::Stop => {
                    active = None;
                    ring.clear();
                    continue;
                }
                DecodeCmd::UpdateAudio(settings) => {
                    audio_settings = settings;
                    dsp.update_settings(&audio_settings);
                    continue;
                }
                DecodeCmd::Seek(target_secs) => {
                    if let Some(ref mut stream) = active {
                        let secs = target_secs.max(0.0).floor() as i64;
                        let nanos = ((target_secs.max(0.0) - secs as f64) * 1e9) as u32;
                        if let Some(time) = Time::try_new(secs, nanos.min(999_999_999)) {
                            let seek_res = stream.format.seek(
                                SeekMode::Coarse,
                                SeekTo::Time {
                                    time,
                                    track_id: Some(stream.track_id),
                                },
                            );
                            if seek_res.is_ok() {
                                stream.decoder.reset();
                                stream.resampler.reset();
                                dsp.reset();
                                ring.clear();
                                ring.reset_played_frames(0);
                                stream.base_pos_secs = target_secs.max(0.0);
                                stream.decoder_eof = false;
                                let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                                tel.position_secs = stream.base_pos_secs;
                                tel.eof_reached = false;
                            }
                        }
                    }
                    continue;
                }
                DecodeCmd::Load {
                    url,
                    user_agent,
                    start_secs,
                    auto_play,
                    cancel,
                } => {
                    active = None;
                    ring.clear();
                    ring.reset_played_frames(0);
                    dsp.reset();
                    {
                        let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                        tel.events.push(MpvPolledEvent::StartFile);
                        tel.buffering = true;
                        tel.eof_reached = false;
                    }
                    match open_stream_for_load(
                        &runtime,
                        &codecs,
                        &url,
                        user_agent,
                        start_secs,
                        output_rate,
                        Arc::clone(&cancel),
                    ) {
                        Ok((stream, duration_secs)) => {
                            if cancel.load(Ordering::SeqCst) {
                                continue;
                            }
                            ring.set_paused(!auto_play);
                            let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                            tel.duration_secs = duration_secs;
                            tel.position_secs = stream.base_pos_secs;
                            tel.buffering = false;
                            tel.events.push(MpvPolledEvent::FileLoaded);
                            tel.events.push(MpvPolledEvent::PlaybackRestart);
                            active = Some(stream);
                        }
                        Err(err) => {
                            if !cancel.load(Ordering::SeqCst) {
                                log::warn!("symphonia load failed: {err}");
                                let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                                tel.buffering = false;
                                tel.events.push(MpvPolledEvent::EndFileError(-13));
                            }
                        }
                    }
                    continue;
                }
            }
        }

        // Pump active stream decode into ring buffer.
        let Some(ref mut stream) = active else {
            continue;
        };
        if stream.cancel.load(Ordering::SeqCst) {
            active = None;
            continue;
        }

        // Update live wall-clock position from hardware-played frames.
        let played_secs = ring.played_frames() as f64 / f64::from(output_rate);
        {
            let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
            tel.position_secs = stream.base_pos_secs + played_secs;
        }

        if stream.decoder_eof {
            if ring.queued_samples() == 0 {
                let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                tel.eof_reached = true;
                tel.buffering = false;
                tel.events.push(MpvPolledEvent::EndFileEof);
                active = None;
            } else {
                std::thread::sleep(Duration::from_millis(12));
            }
            continue;
        }

        // Keep ~160 ms ahead in ring buffer; sleep briefly when full to keep CPU usage near 0%.
        let high_water = (output_rate as usize * 2) / 5;
        if ring.queued_samples() >= high_water.saturating_sub(4096) {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }

        match stream.format.next_packet() {
            Ok(Some(packet)) => {
                if packet.track_id != stream.track_id {
                    continue;
                }
                match stream.decoder.decode(&packet) {
                    Ok(decoded) => {
                        if decoded.is_empty() {
                            continue;
                        }
                        let rate = decoded.spec().rate().max(1);
                        if rate != stream.src_rate {
                            stream.src_rate = rate;
                            stream.resampler.set_rates(rate, output_rate);
                        }
                        let channels = decoded.num_planes().max(1);
                        raw_buf.clear();
                        decoded.copy_to_vec_interleaved::<f32>(&mut raw_buf);
                        downmix_to_stereo(&raw_buf, channels, &mut stereo_buf);
                        stream.resampler.resample_stereo(&stereo_buf, &mut resampled_buf);
                        dsp.process_stereo_interleaved(&mut resampled_buf);

                        let mut offset = 0;
                        while offset < resampled_buf.len() {
                            if stream.cancel.load(Ordering::SeqCst) {
                                break;
                            }
                            let pushed = ring.push_stereo(&resampled_buf[offset..]);
                            offset += pushed;
                            if offset < resampled_buf.len() {
                                std::thread::sleep(Duration::from_millis(8));
                            }
                        }
                    }
                    Err(SymphoniaError::DecodeError(_)) => {}
                    Err(err) => {
                        log::warn!("symphonia decode error: {err}");
                        let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                        tel.events.push(MpvPolledEvent::EndFileError(-13));
                        active = None;
                    }
                }
            }
            Ok(None) => {
                stream.decoder_eof = true;
            }
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                stream.decoder_eof = true;
            }
            Err(SymphoniaError::IoError(ref io_err))
                if io_err.kind() == std::io::ErrorKind::Interrupted =>
            {
                active = None;
            }
            Err(err) => {
                if !stream.cancel.load(Ordering::SeqCst) {
                    log::warn!("symphonia demux error: {err}");
                    let mut tel = telemetry.lock().unwrap_or_else(|e| e.into_inner());
                    tel.events.push(MpvPolledEvent::EndFileError(-13));
                }
                active = None;
            }
        }
    }
}

fn open_stream_for_load(
    runtime: &Arc<SeaowRuntime>,
    codecs: &CodecRegistry,
    url: &str,
    user_agent: Option<String>,
    start_secs: Option<f64>,
    output_rate: u32,
    cancel: Arc<AtomicBool>,
) -> Result<(ActiveStream, Option<f64>), String> {
    let media_source: Box<dyn MediaSource> = if let Some(track_id) = parse_seao_uri(url) {
        let mut src = runtime
            .offline
            .get_encrypted_source(track_id)
            .ok_or_else(|| "offline_track_missing".to_owned())?;
        let reader_res = SeaoStreamReader::open_from_file(&src.path, &src.key);
        volatile_zeroize(&mut src.key);
        let reader = reader_res?;
        Box::new(SeaoMediaSource::new(reader, Arc::clone(&cancel)))
    } else {
        let rt_handle = tokio::runtime::Handle::try_current()
            .or_else(|_| {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())?;
                // Store handle in a leaked minimal thread-local only if no runtime exists;
                // in SeaowRuntime, `runtime.http` already runs under a Tokio runtime.
                Err::<tokio::runtime::Handle, String>(format!("no_tokio_handle:{rt:?}"))
            });
        let handle = match rt_handle {
            Ok(h) => h,
            Err(_) => {
                // Create a lightweight dedicated single-thread runtime handle for standalone workers.
                shared_audio_tokio_handle()?
            }
        };
        let http = HttpRangeMediaSource::open(url, user_agent, handle, Arc::clone(&cancel))?;
        Box::new(http)
    };

    let mss = MediaSourceStream::new(media_source, MediaSourceStreamOptions::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("probe_failed: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| format.first_track(TrackType::Audio))
        .ok_or_else(|| "no_audio_track".to_owned())?;
    let track_id = track.id;
    let duration_secs = track.time_base.zip(track.duration).and_then(|(tb, dur)| {
        tb.calc_duration(dur).map(|t| t.as_secs_f64())
    });
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "no_audio_codec_params".to_owned())?
        .clone();
    let src_rate = codec_params.sample_rate.unwrap_or(48_000).max(1);
    let mut decoder = codecs
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("decoder_init_failed: {e}"))?;

    let mut base_pos_secs = 0.0;
    if let Some(start) = start_secs.filter(|s| s.is_finite() && *s > 0.0) {
        let secs = start.floor() as i64;
        let nanos = ((start - secs as f64) * 1e9) as u32;
        if let Some(time) = Time::try_new(secs, nanos.min(999_999_999)) {
            if format
                .seek(
                    SeekMode::Coarse,
                    SeekTo::Time {
                        time,
                        track_id: Some(track_id),
                    },
                )
                .is_ok()
            {
                decoder.reset();
                base_pos_secs = start;
            }
        }
    }

    Ok((
        ActiveStream {
            format,
            decoder,
            track_id,
            src_rate,
            base_pos_secs,
            cancel,
            resampler: StereoResampler::new(src_rate, output_rate),
            decoder_eof: false,
        },
        duration_secs,
    ))
}

fn shared_audio_tokio_handle() -> Result<tokio::runtime::Handle, String> {
    use std::sync::OnceLock;
    static AUDIO_RT: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    let res = AUDIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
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
