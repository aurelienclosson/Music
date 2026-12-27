//! Unit & integration tests for the pure-Rust Symphonia + Opus + CPAL desktop audio engine.

use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;

use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia::core::packet::PacketRef;
use symphonia::core::units::{Duration as SymDuration, Timestamp};

use crate::audio::Audio;
use crate::desktop::seao_stream::SeaoStreamReader;
use crate::offline::seao::write_encrypted_blob;

use super::dsp::{downmix_to_stereo, soft_limit_sample, DspChain, StereoResampler};
use super::stream_source::{
    parse_content_range_total, validate_stream_scheme, HttpRangeMediaSource, SeaoMediaSource,
    HTTP_MAX_CACHE_BYTES, HTTP_PAGE_SIZE,
};
use super::{build_codec_registry, decode_media_source_to_pcm};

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
fn http_range_media_source_handles_206_seeks_enforces_2mib_cap_and_cancels() {
    assert!(validate_stream_scheme("https://rr1.googlevideo.com/videoplayback", false).is_ok());
    assert!(validate_stream_scheme("http://127.0.0.1:8080/a", false).is_err());
    assert!(validate_stream_scheme("file:///etc/passwd", true).is_err());
    assert_eq!(parse_content_range_total("bytes 0-65535/2500000"), Some(2_500_000));
    assert_eq!(parse_content_range_total("bytes 0-65535/*"), None);

    // Build a 2.5 MiB deterministic payload (> 2 MiB LRU ceiling) served over loopback HTTP 206.
    let payload: Arc<Vec<u8>> = Arc::new(
        (0..(HTTP_PAGE_SIZE * 40))
            .map(|i| ((i.wrapping_mul(31).wrapping_add(13)) & 0xff) as u8)
            .collect(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let stop_srv = Arc::new(AtomicBool::new(false));
    let srv_stop = Arc::clone(&stop_srv);
    let srv_data = Arc::clone(&payload);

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
        .worker_threads(1)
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

    // Read across all 40 pages (2.5 MiB) and assert LRU cache never exceeds 2 MiB!
    let mut probe = [0u8; 4096];
    for page in 0..40usize {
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
            "cache exceeded 2 MiB ceiling: {}",
            source.cached_bytes()
        );
    }

    // Backward seek + cancellation aborts immediately.
    assert_eq!(source.seek(SeekFrom::Start(512)).unwrap(), 512);
    cancel.store(true, Ordering::SeqCst);
    assert!(source.read(&mut probe).is_err());

    drop(source);
    drop(rt);
    stop_srv.store(true, Ordering::SeqCst);
    let _ = srv_handle.join();
}
