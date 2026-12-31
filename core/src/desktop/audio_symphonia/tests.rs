//! Unit & integration tests for the pure-Rust Symphonia + Opus + CPAL desktop audio engine.

use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;

use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::PacketRef;
use symphonia::core::units::{Duration as SymDuration, Timestamp};

use crate::audio::Audio;
use crate::desktop::seao_stream::SeaoStreamReader;
use crate::offline::seao::write_encrypted_blob;

use super::build_codec_registry;
use super::dsp::{downmix_to_stereo, soft_limit_sample, DspChain, StereoResampler};
use super::stream_source::{
    parse_content_range_total, validate_stream_scheme, HttpRangeMediaSource, SeaoMediaSource,
    HTTP_MAX_CACHE_BYTES, HTTP_PAGE_SIZE,
};

fn decode_media_source_to_pcm(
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
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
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

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

/// Synthesizes a valid 16-bit stereo PCM WAV buffer containing a 440 Hz sine tone.
fn build_test_wav(sample_rate: u32, num_frames: usize) -> Vec<u8> {
    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = (num_frames * usize::from(block_align)) as u32;
    let riff_size = 36 + data_bytes;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..num_frames {
        let phase = 2.0 * std::f32::consts::PI * 440.0 * (i as f32) / (sample_rate as f32);
        let sample = (phase.sin() * 0.5 * f32::from(i16::MAX)) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[test]
fn codec_registry_decodes_rfc6716_opus_frame_in_pure_rust() {
    let codecs = build_codec_registry();
    let opus_head: [u8; 19] = [
        b'O', b'p', b'u', b's', b'H', b'e', b'a', b'd', // RFC 7845 magic
        1,                                              // version 1
        2,                                              // stereo
        0x38, 0x01,                                     // pre-skip = 312
        0x80, 0xBB, 0x00, 0x00,                         // 48000 Hz
        0x00, 0x00,                                     // 0 dB output gain
        0,                                              // mapping family 0
    ];
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_OPUS)
        .with_extra_data(Box::new(opus_head));

    let mut decoder = codecs
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .expect("symphonia-opus decoder must be registered");
    // 20 ms Fullband stereo CELT silence frame (RFC 6716).
    let packet_bytes = [0xFCu8, 0xFF, 0xFE];
    let packet = PacketRef::new(
        0,
        Timestamp::from(0u32),
        SymDuration::from(960u64),
        &packet_bytes,
    );
    let decoded = decoder.decode_ref(&packet).expect("Opus frame must decode");
    assert_eq!(decoded.frames(), 960);
    assert_eq!(decoded.num_planes(), 2);
}

#[test]
fn seao_v2_encrypted_wav_decrypts_in_ram_and_decodes_cleanly_through_symphonia() {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("seaow_symphonia_seao_{}_{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let seao_path = dir.join("sine.seao");
    let key = [0x5Au8; 32];

    let wav_bytes = build_test_wav(44_100, 2_205); // 50 ms stereo 440 Hz tone
    write_encrypted_blob(&seao_path, &key, &wav_bytes, "audio/wav").unwrap();

    // Also verify raw WAV baseline directly.
    let (raw_rate, raw_pcm) =
        decode_media_source_to_pcm(Box::new(Cursor::new(wav_bytes)), Some("wav")).unwrap();
    assert_eq!(raw_rate, 44_100);
    assert_eq!(raw_pcm.len(), 2_205 * 2);

    // Decode encrypted `.seao` v2 container strictly in RAM through SeaoMediaSource.
    let reader = SeaoStreamReader::open_from_file(&seao_path, &key).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let seao_source = SeaoMediaSource::new(reader, cancel);
    let (seao_rate, seao_pcm) =
        decode_media_source_to_pcm(Box::new(seao_source), None).unwrap();

    assert_eq!(seao_rate, raw_rate);
    assert_eq!(seao_pcm.len(), raw_pcm.len());
    let max_diff = seao_pcm
        .iter()
        .zip(&raw_pcm)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_diff < 1e-6, "decrypted PCM diverged by {max_diff}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dsp_chain_eq_normalizer_soft_limiter_and_resampler_behave_accurately() {
    // 1. Soft limiter bounds huge peaks strictly within [-0.94, +0.94].
    assert!(soft_limit_sample(4.5) <= 0.94 + 1e-6);
    assert!(soft_limit_sample(-4.5) >= -0.94 - 1e-6);
    assert!((soft_limit_sample(0.5) - 0.5).abs() < 1e-6);

    // 2. EQ boost at 1 kHz amplifies a 1 kHz sine wave while limiter keeps peaks <= 0.94.
    let mut bands = vec![0.0; 10];
    bands[5] = 9.0; // 1_000 Hz band
    let settings = Audio {
        bands,
        normalize: false,
        ..Audio::default()
    };
    let mut dsp = DspChain::new(48_000, &settings);
    let mut tone = Vec::with_capacity(4800 * 2);
    for i in 0..4800 {
        let s = (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 48_000.0).sin() * 0.25;
        tone.push(s);
        tone.push(s);
    }
    let orig_peak = tone.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
    dsp.process_stereo_interleaved(&mut tone);
    let boosted_peak = tone.iter().skip(2000).map(|v| v.abs()).fold(0.0_f32, f32::max);
    assert!(boosted_peak > orig_peak * 1.5, "1 kHz boost should raise amplitude");
    assert!(boosted_peak <= 0.94 + 1e-5, "soft limiter must cap peak at <= 0.94");

    // 3. Normalizer raises a very quiet signal without clipping.
    let norm_settings = Audio {
        normalize: true,
        ..Audio::default()
    };
    let mut norm_dsp = DspChain::new(48_000, &norm_settings);
    let mut quiet = vec![0.0_f32; 96_000 * 2];
    for i in 0..96_000 {
        let s = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48_000.0).sin() * 0.03;
        quiet[i * 2] = s;
        quiet[i * 2 + 1] = s;
    }
    norm_dsp.process_stereo_interleaved(&mut quiet);
    let end_peak = quiet[176_000..]
        .iter()
        .map(|v| v.abs())
        .fold(0.0_f32, f32::max);
    assert!(end_peak > 0.06, "normalizer should lift quiet audio (got {end_peak})");
    assert!(end_peak <= 0.94 + 1e-5);

    // 4. Cubic Hermite resampler converts 44.1 kHz -> 48 kHz cleanly.
    let mut resampler = StereoResampler::new(44_100, 48_000);
    let mut input = Vec::with_capacity(4410 * 2);
    for i in 0..4410 {
        let s = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 44_100.0).sin() * 0.5;
        input.push(s);
        input.push(-s);
    }
    let mut output = Vec::new();
    resampler.resample_stereo(&input, &mut output);
    let out_frames = output.len() / 2;
    assert!((4790..=4810).contains(&out_frames), "expected ~4800 frames, got {out_frames}");
    assert!(output.iter().all(|v| v.is_finite() && v.abs() <= 0.6));

    // 5. Mono downmix duplicates channels.
    let mut mono_out = Vec::new();
    downmix_to_stereo(&[0.25, -0.5], 1, &mut mono_out);
    assert_eq!(mono_out, vec![0.25, 0.25, -0.5, -0.5]);
}

#[test]
fn http_range_media_source_handles_206_seeks_enforces_1mib_cap_retries_prefetches_and_cancels() {
    use super::output::PcmRingBuffer;
    use super::stream_source::HTTP_MAX_CACHED_PAGES;
    use std::sync::atomic::AtomicUsize;

    assert_eq!(HTTP_PAGE_SIZE, 256 * 1024);
    assert_eq!(HTTP_MAX_CACHED_PAGES, 4);
    assert_eq!(HTTP_MAX_CACHE_BYTES, 1024 * 1024);

    assert!(validate_stream_scheme("https://rr1.googlevideo.com/videoplayback", false).is_ok());
    assert!(validate_stream_scheme("http://127.0.0.1:8080/a", false).is_err());
    assert!(validate_stream_scheme("file:///etc/passwd", true).is_err());
    assert_eq!(parse_content_range_total("bytes 0-262143/2500000"), Some(2_500_000));
    assert_eq!(parse_content_range_total("bytes 0-262143/*"), None);
    assert_eq!(
        super::output::extract_url_duration_secs(
            "https://rr1.googlevideo.com/videoplayback?itag=251&dur=194.281&mime=audio%2Fwebm"
        ),
        Some(194.281)
    );
    assert_eq!(
        super::output::extract_url_duration_secs("https://rr1.googlevideo.com/videoplayback?itag=251"),
        None
    );

    // Build a 2 MiB deterministic payload (8 x 256 KiB pages > 1 MiB LRU ceiling) served over
    // loopback HTTP 206, injecting transient 503 failures on page 2 to verify retry backoff.
    let payload: Arc<Vec<u8>> = Arc::new(
        (0..(HTTP_PAGE_SIZE * 8))
            .map(|i| ((i.wrapping_mul(31).wrapping_add(13)) & 0xff) as u8)
            .collect(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let stop_srv = Arc::new(AtomicBool::new(false));
    let srv_stop = Arc::clone(&stop_srv);
    let srv_data = Arc::clone(&payload);
    let page2_attempts = Arc::new(AtomicUsize::new(0));
    let srv_page2_attempts = Arc::clone(&page2_attempts);

    let srv_handle = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        while !srv_stop.load(Ordering::SeqCst) {
            let Ok((mut sock, _)) = listener.accept() else {
                thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            let _ = sock.set_nonblocking(false);
            let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut req_buf = [0u8; 2048];
            let Ok(n) = sock.read(&mut req_buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let mut start = 0usize;
            let mut end = srv_data.len() - 1;
            for line in req.lines() {
                if let Some(rest) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    if let Some((a, b)) = rest.trim().split_once('-') {
                        if let Ok(s) = a.parse::<usize>() {
                            start = s.min(srv_data.len().saturating_sub(1));
                        }
                        if let Ok(e) = b.parse::<usize>() {
                            end = e.min(srv_data.len().saturating_sub(1));
                        }
                    }
                }
            }
            // Inject 2 transient HTTP 503 responses on page 2 to prove automatic backoff retry.
            if start == HTTP_PAGE_SIZE * 2
                && srv_page2_attempts.fetch_add(1, Ordering::SeqCst) < 2
            {
                let _ = sock.write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let slice = &srv_data[start..=end];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                srv_data.len(),
                slice.len()
            );
            let _ = sock.write_all(header.as_bytes());
            let _ = sock.write_all(slice);
        }
    });

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let url = format!("http://{addr}/stream.opus");
    let mut source = HttpRangeMediaSource::open_for_test(
        &url,
        Some("SeaowTest/1.0".into()),
        rt.handle().clone(),
        Arc::clone(&cancel),
    )
    .expect("HTTP 206 range open must succeed");

    // Read across all 8 pages (2 MiB) and assert LRU cache never exceeds 1 MiB and retries succeeded!
    let mut probe = [0u8; 4096];
    for page in 0..8usize {
        let offset = (page * HTTP_PAGE_SIZE + 123) as u64;
        assert_eq!(source.seek(SeekFrom::Start(offset)).unwrap(), offset);
        let n = source.read(&mut probe).unwrap();
        assert_eq!(n, probe.len());
        assert_eq!(
            &probe[..],
            &payload[offset as usize..offset as usize + probe.len()]
        );
        assert!(
            source.cached_bytes() <= HTTP_MAX_CACHE_BYTES,
            "cache exceeded 1 MiB ceiling: {}",
            source.cached_bytes()
        );
    }
    assert!(
        page2_attempts.load(Ordering::SeqCst) >= 3,
        "expected transient 503 on page 2 to retry and succeed"
    );

    // Backward seek + cancellation aborts immediately.
    assert_eq!(source.seek(SeekFrom::Start(512)).unwrap(), 512);
    cancel.store(true, Ordering::SeqCst);
    assert!(source.read(&mut probe).is_err());

    // Lock-free CPAL ring buffer push/drain/clear correctness.
    let ring = PcmRingBuffer::new(48_000);
    ring.set_paused(false);
    ring.set_linear_gain(0.5);
    assert_eq!(ring.push_stereo(&[0.8, -0.4, 0.2, -0.6]), 4);
    assert_eq!(ring.queued_samples(), 4);
    let mut out = [0.0_f32; 4];
    ring.drain_into(&mut out, 2);
    assert!((out[0] - 0.4).abs() < 1e-6);
    assert!((out[1] + 0.2).abs() < 1e-6);
    assert!((out[2] - 0.1).abs() < 1e-6);
    assert!((out[3] + 0.3).abs() < 1e-6);
    assert_eq!(ring.played_frames(), 2);
    assert_eq!(ring.queued_samples(), 0);
    assert_eq!(ring.push_stereo(&[0.5, 0.5]), 2);
    ring.clear();
    assert_eq!(ring.queued_samples(), 0);

    drop(source);
    drop(rt);
    stop_srv.store(true, Ordering::SeqCst);
    let _ = srv_handle.join();
}

#[test]
fn pcm_ring_buffer_concurrent_push_drain_and_clear_never_corrupts_or_regresses() {
    use super::output::PcmRingBuffer;
    use std::sync::atomic::AtomicBool;

    let ring = PcmRingBuffer::new(48_000);
    ring.set_paused(false);
    ring.set_linear_gain(1.0);
    let stop = Arc::new(AtomicBool::new(false));

    let p_ring = Arc::clone(&ring);
    let p_stop = Arc::clone(&stop);
    let producer = thread::spawn(move || {
        let block = [0.25_f32; 512];
        while !p_stop.load(Ordering::Relaxed) {
            let _ = p_ring.push_stereo(&block);
        }
    });

    let c_ring = Arc::clone(&ring);
    let c_stop = Arc::clone(&stop);
    let consumer = thread::spawn(move || {
        let mut out = [0.0_f32; 256];
        while !c_stop.load(Ordering::Relaxed) {
            c_ring.drain_into(&mut out, 2);
            assert!(
                c_ring.queued_samples() <= c_ring.capacity_samples(),
                "ring occupancy corrupted beyond capacity"
            );
        }
    });

    for _ in 0..400 {
        ring.clear();
        assert!(ring.queued_samples() <= ring.capacity_samples());
        thread::yield_now();
    }

    stop.store(true, Ordering::Relaxed);
    producer.join().unwrap();
    consumer.join().unwrap();

    ring.clear();
    assert_eq!(ring.queued_samples(), 0);
}

#[test]
fn http_range_media_source_retries_truncated_pages_and_rejects_unexpected_200_on_nonzero_offset() {
    use std::sync::atomic::AtomicUsize;

    let payload: Arc<Vec<u8>> = Arc::new(
        (0..(HTTP_PAGE_SIZE * 2))
            .map(|i| ((i.wrapping_mul(17).wrapping_add(7)) & 0xff) as u8)
            .collect(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let stop_srv = Arc::new(AtomicBool::new(false));
    let srv_stop = Arc::clone(&stop_srv);
    let srv_data = Arc::clone(&payload);
    let page1_hits = Arc::new(AtomicUsize::new(0));
    let srv_hits = Arc::clone(&page1_hits);

    let srv_handle = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        while !srv_stop.load(Ordering::SeqCst) {
            let Ok((mut sock, _)) = listener.accept() else {
                thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            let _ = sock.set_nonblocking(false);
            let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut req_buf = [0u8; 2048];
            let Ok(n) = sock.read(&mut req_buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let mut start = 0usize;
            let mut end = srv_data.len() - 1;
            for line in req.lines() {
                if let Some(rest) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    if let Some((a, b)) = rest.trim().split_once('-') {
                        if let Ok(s) = a.parse::<usize>() {
                            start = s.min(srv_data.len() - 1);
                        }
                        if let Ok(e) = b.parse::<usize>() {
                            end = e.min(srv_data.len() - 1);
                        }
                    }
                }
            }
            if start == HTTP_PAGE_SIZE {
                let hit = srv_hits.fetch_add(1, Ordering::SeqCst);
                if hit == 0 {
                    // Attempt 0: unexpected 200 OK full-body response on non-zero offset!
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        srv_data.len()
                    );
                    let _ = sock.write_all(header.as_bytes());
                    let _ = sock.write_all(&srv_data);
                    continue;
                }
                if hit == 1 {
                    // Attempt 1: truncated 206 Partial Content (only 1024 bytes instead of 256 KiB)!
                    let trunc = &srv_data[start..start + 1024];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        srv_data.len(),
                        trunc.len()
                    );
                    let _ = sock.write_all(header.as_bytes());
                    let _ = sock.write_all(trunc);
                    continue;
                }
            }
            let slice = &srv_data[start..=end];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                srv_data.len(),
                slice.len()
            );
            let _ = sock.write_all(header.as_bytes());
            let _ = sock.write_all(slice);
        }
    });

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let url = format!("http://{addr}/stream.opus");
    let mut source = HttpRangeMediaSource::open_for_test(
        &url,
        None,
        rt.handle().clone(),
        Arc::clone(&cancel),
    )
    .expect("open succeeded");

    // Seek to near end of page 1 (well past the 1024-byte truncation point).
    let target = (HTTP_PAGE_SIZE + 8192) as u64;
    assert_eq!(source.seek(SeekFrom::Start(target)).unwrap(), target);
    let mut probe = [0u8; 4096];
    let n = source.read(&mut probe).unwrap();
    assert_eq!(n, probe.len());
    assert_eq!(
        &probe[..],
        &payload[target as usize..target as usize + probe.len()],
        "must retry past unexpected 200 OK and truncated 206 to deliver exact page 1 bytes"
    );
    assert!(page1_hits.load(Ordering::SeqCst) >= 3);

    drop(source);
    drop(rt);
    stop_srv.store(true, Ordering::SeqCst);
    let _ = srv_handle.join();
}
