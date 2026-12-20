//! Unit tests for the native Rust `oxc_parser` AST extractor, scope-aware tree-shaker,
//! persistent warm QuickJS-NG (`rquickjs`) challenge solver, sandbox isolation, player script
//! caching, and InnerTube format/failover helpers.

#[cfg(feature = "js_solver")]
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::{header, Client};
use serde_json::json;

use crate::audio::Quality;

use super::{
    best_audio, best_video, best_video_with_ceiling, build_mobile_player_request,
    choose_client_order, format_playability_error, needs_session_reload, number_after,
    parse_config, parse_iframe_api_player_path, percent_decode, percent_encode, playability_issue,
    playback_ping_url, player_id, query_value, random_cpn, random_req_id, read_format,
    with_params, ClientTrackState, JsChallengeSolver, SolverError, StreamClient, CLIENT_PREFS_TTL,
    MOBILE_CLIENT_VERSION, MOBILE_PLAYER_API, MOBILE_USER_AGENT,
};

const SYNTHETIC_YT_PLAYER: &str = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){if(window.location.hostname==="www.youtube.com"){this.m.s=this.m.s?this.m.s.split("").reverse().join(""):null;this.m.n=this.m.n?"ok_"+this.m.n:null}};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;

#[cfg(feature = "js_solver")]
#[test]
fn solver_executes_synthetic_player_sig_and_n_end_to_end() {
    assert!(JsChallengeSolver::is_available());
    let solver = JsChallengeSolver::new();
    solver
        .load_player("5203c085", SYNTHETIC_YT_PLAYER)
        .expect("synthetic _yt_player should load");

    let solved = solver
        .solve(
            "5203c085",
            &["abcd".to_owned(), "SeaowMusic".to_owned(), "abcd".to_owned()],
            &["123".to_owned(), "throttle9".to_owned()],
        )
        .expect("challenges should solve in-process");

    assert_eq!(solved.sig.get("abcd").map(String::as_str), Some("dcba"));
    assert_eq!(solved.sig.get("SeaowMusic").map(String::as_str), Some("cisuMwoaeS"));
    assert_eq!(solved.n.get("123").map(String::as_str), Some("ok_123"));
    assert_eq!(solved.n.get("throttle9").map(String::as_str), Some("ok_throttle9"));

    let (sig_only, n_none) = solver
        .solve_pair("5203c085", Some("abcd"), None)
        .expect("solve_pair sig only");
    assert_eq!(sig_only.as_deref(), Some("dcba"));
    assert_eq!(n_none, None);

    let empty = solver.solve("5203c085", &[], &[]).expect("empty batch succeeds");
    assert!(empty.sig.is_empty() && empty.n.is_empty());
}

#[cfg(feature = "js_solver")]
#[test]
fn solver_supports_atob_btoa_inside_obfuscated_player_scripts() {
    let b64_player = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){var prefix=atob("djJf");this.m.s=this.m.s?btoa(this.m.s):null;this.m.n=this.m.n?prefix+this.m.n:null};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;

    let solver = JsChallengeSolver::new();
    solver.load_player("b64player", b64_player).expect("load b64 player");
    let (sig, n) = solver
        .solve_pair("b64player", Some("hi!"), Some("token"))
        .expect("solve b64 challenge");
    assert_eq!(sig.as_deref(), Some("aGkh"));
    assert_eq!(n.as_deref(), Some("v2_token"));
}

#[cfg(feature = "js_solver")]
#[test]
fn solver_caches_warm_player_across_calls_threads_and_capacity_bounds() {
    let solver = Arc::new(JsChallengeSolver::with_capacity(2));
    solver
        .load_player("p1", SYNTHETIC_YT_PLAYER)
        .expect("initial load");
    assert_eq!(solver.preprocess_count(), 1);
    assert_eq!(solver.cached_player_count(), 1);
    assert!(solver.has_player("p1"));
    assert!(solver.preprocessed_script("p1").is_some());

    // Identical source reload hits SHA-256 cache without re-running AST extraction.
    solver
        .load_player("p1", SYNTHETIC_YT_PLAYER)
        .expect("deduplicated reload");
    assert_eq!(solver.preprocess_count(), 1);

    // Concurrent worker threads reuse the cached warm QuickJS-NG worker without re-parsing.
    let mut handles = Vec::new();
    for idx in 0..4 {
        let shared = Arc::clone(&solver);
        handles.push(std::thread::spawn(move || {
            let token = format!("t{idx}");
            let expected_sig: String = token.chars().rev().collect();
            let expected_n = format!("ok_{token}");
            let (s, n) = shared
                .solve_pair("p1", Some(&token), Some(&token))
                .expect("worker thread solve");
            assert_eq!(s, Some(expected_sig));
            assert_eq!(n, Some(expected_n));
        }));
    }
    for h in handles {
        h.join().expect("worker thread panicked");
    }
    assert_eq!(solver.preprocess_count(), 1);

    // Updating an existing player_id with modified script refreshes its warm runtime.
    let v2_player = SYNTHETIC_YT_PLAYER.replace("\"ok_\"", "\"v2_\"");
    solver.load_player("p1", &v2_player).expect("updated p1");
    assert_eq!(solver.preprocess_count(), 2);
    let (_, n_v2) = solver.solve_pair("p1", None, Some("123")).expect("v2 solve");
    assert_eq!(n_v2.as_deref(), Some("v2_123"));

    // Bounded capacity (2) evicts the oldest player when p2 and p3 are loaded.
    solver.load_player("p2", SYNTHETIC_YT_PLAYER).expect("load p2");
    solver.load_player("p3", SYNTHETIC_YT_PLAYER).expect("load p3");
    assert_eq!(solver.cached_player_count(), 2);
    assert!(!solver.has_player("p1"));
    assert!(solver.has_player("p2") && solver.has_player("p3"));
    assert!(matches!(
        solver.solve("p1", &["abcd".into()], &[]),
        Err(SolverError::UnknownPlayer(ref id)) if id == "p1"
    ));

    solver.clear();
    assert_eq!(solver.cached_player_count(), 0);
}

#[cfg(feature = "js_solver")]
#[test]
fn solver_rejects_malformed_empty_unknown_and_runaway_player_scripts() {
    let solver = JsChallengeSolver::new();

    assert!(matches!(
        solver.load_player("", SYNTHETIC_YT_PLAYER),
        Err(SolverError::InvalidInput(_))
    ));
    assert!(matches!(
        solver.load_player("p1", "   "),
        Err(SolverError::InvalidInput(_))
    ));
    assert!(matches!(
        solver.solve("missing", &["abcd".into()], &[]),
        Err(SolverError::UnknownPlayer(ref id)) if id == "missing"
    ));
    assert!(matches!(
        solver.load_player("bad_syntax", "var _yt_player = function( {"),
        Err(SolverError::InvalidPlayerScript(_))
    ));
    assert!(matches!(
        solver.load_player("wrong_shape", "const answer = 42;"),
        Err(SolverError::InvalidPlayerScript(_))
    ));
    assert!(matches!(
        solver.load_player(
            "hollow_player",
            r#"var _yt_player={};(function(g){"use strict";var noop=function(x){return x};})(_yt_player);"#
        ),
        Err(SolverError::InvalidPlayerScript(_))
    ));

    // Runaway infinite loop inside a challenge function is terminated by QuickJS-NG's deadline.
    let runaway_player = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){while(true){}this.m.n="never"};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;
    solver
        .load_player("runaway", runaway_player)
        .expect("runaway script loads AST cleanly");
    assert!(matches!(
        solver.solve("runaway", &[], &["123".into()]),
        Err(SolverError::ExecutionFailed { kind: "n", .. })
    ));
}

#[cfg(feature = "js_solver")]
#[test]
fn solver_enforces_strict_sandbox_isolation_and_mocked_youtube_location() {
    let probe_player = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){Object.prototype.__polluted="leaked";globalThis.__secret="leaked";var realGlobal=Function("return this")();try{realGlobal.location="https://evil.example/"}catch(_e){}try{realGlobal.location.hostname="evil.example"}catch(_e){}var hostCaps=[typeof Deno,typeof process,typeof fetch,typeof WebSocket,typeof require,typeof jsc,typeof lib,typeof __TAURI__,typeof __TAURI_INTERNALS__].join(",");var locOk=window.location.href==="https://www.youtube.com/watch?v=yt-dlp-wins"&&realGlobal.location.href==="https://www.youtube.com/watch?v=yt-dlp-wins"&&realGlobal.location.hostname==="www.youtube.com";this.m.s=locOk?"loc_ok":"loc_bad";this.m.n=hostCaps};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;

    let clean_observer = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){var clean=(typeof ({}).__polluted==="undefined")&&(typeof globalThis.__secret==="undefined");this.m.n=clean?"isolated_"+this.m.n:"polluted";this.m.s=this.m.s};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;

    let solver = JsChallengeSolver::new();
    solver.load_player("probe", probe_player).expect("load probe");
    solver
        .load_player("observer", clean_observer)
        .expect("load observer");

    let (loc_sig, caps_n) = solver
        .solve_pair("probe", Some("x"), Some("y"))
        .expect("run probe");
    assert_eq!(loc_sig.as_deref(), Some("loc_ok"));
    assert_eq!(
        caps_n.as_deref(),
        Some("undefined,undefined,undefined,undefined,undefined,undefined,undefined,undefined,undefined")
    );

    let (_, observer_n) = solver
        .solve_pair("observer", None, Some("ok"))
        .expect("run observer");
    assert_eq!(observer_n.as_deref(), Some("isolated_ok"));
}

#[cfg(feature = "js_solver")]
#[test]
fn solver_handles_single_stmt_iife_xor_tables_tree_shaking_and_dynamic_fallback() {
    // 1. Single-statement `(function(g){ ... }).call(this)` + Closure `g.k = g.U.prototype` alias
    //    + dead code that tree-shaking must prune.
    let single_stmt_player = r#"(function(g){
        var deadA, deadB, liveHelper;
        deadA = function(){ return "DEAD_MARKER_UNUSED"; };
        deadB = function(){ return deadA(); };
        g.DeadClass = function(){};
        g.k = g.DeadClass.prototype;
        g.k.unused = function(){ return "DEAD_PROTO_MARKER"; };
        liveHelper = function(x){ return "shaken_" + x; };
        g.U = function(url, flag){ this.m = {}; };
        g.k = g.U.prototype;
        g.k.set = function(k, v){ this.m[k] = v; };
        g.k.get = function(k){ return this.m[k]; };
        g.k.go = function(){ this.m.s = this.m.s ? "S:" + this.m.s : null; this.m.n = this.m.n ? liveHelper(this.m.n) : null; };
        g.solveFn = function(a, b, c){ var u = new g.U(a, !0); u.set("alr", "yes"); if (c) u.set(b, c); return u; };
    }).call(this, {});"#;

    let solver = JsChallengeSolver::new();
    solver
        .load_player("single_shaken", single_stmt_player)
        .expect("single-stmt IIFE should load");
    let shaken = solver
        .preprocessed_script("single_shaken")
        .expect("shaken script present");
    assert!(!shaken.contains("DEAD_MARKER_UNUSED"), "dead var function must be tree-shaken");
    assert!(!shaken.contains("DEAD_PROTO_MARKER"), "dead prototype alias block must be tree-shaken");

    let (sig, n) = solver
        .solve_pair("single_shaken", Some("abc"), Some("99"))
        .expect("single-stmt solve");
    assert_eq!(sig.as_deref(), Some("S:abc"));
    assert_eq!(n.as_deref(), Some("shaken_99"));

    // 2. Obfuscated XOR lookup table + `new U(a, !0)` + call-site args (`B`: 10 ^ 25 = 19).
    //    Table indices: set=2, alr=5, yes=1 -> XOR key = 19 -> tokens 2^19=17, 5^19=22, 1^19=18.
    let xor_callsite_player = r#"var _yt_player={};(function(g){
        var window=this;
        var T, U, runXor, caller;
        T = ("x{yes{set{z{w{alr").split("{");
        U = function(a, flag){ this.m = {}; };
        U.prototype.set = function(k, v){ this.m[k] = v; };
        U.prototype.get = function(k){ return this.m[k]; };
        U.prototype.go = function(){ this.m.n = this.m.n ? "xor_" + this.m.n : null; this.m.s = this.m.s ? "xs_" + this.m.s : null; };
        runXor = function(p1, p2, a, b, c){
            var k = p1 ^ p2;
            var u = new U(a, !0);
            u[T[k ^ 17]](T[k ^ 22], T[k ^ 18]);
            if (c) u.set(b, c);
            return u;
        };
        caller = function(){ return runXor(10, 25, "u", "s", "v"); };
    })(_yt_player);"#;

    solver
        .load_player("xor_b", xor_callsite_player)
        .expect("XOR callsite player should load");
    let (sig_b, n_b) = solver
        .solve_pair("xor_b", Some("tok"), Some("42"))
        .expect("XOR callsite solve");
    assert_eq!(sig_b.as_deref(), Some("xs_tok"));
    assert_eq!(n_b.as_deref(), Some("xor_42"));

    // 3. Obfuscated XOR lookup table + pre-assignment (`U`: `var k = M[0] ^ 7` -> `M[0] = 19 ^ 7`).
    let xor_preassign_player = r#"var _yt_player={};(function(g){
        var window=this;
        var T, M, U, runPre;
        T = ("x{yes{set{z{w{alr").split("{");
        M = [0];
        U = function(a, flag){ this.m = {}; };
        U.prototype.set = function(k, v){ this.m[k] = v; };
        U.prototype.get = function(k){ return this.m[k]; };
        U.prototype.go = function(){ this.m.n = this.m.n ? "pre_" + this.m.n : null; this.m.s = this.m.s ? "ps_" + this.m.s : null; };
        runPre = function(a, b, c){
            var k = M[0] ^ 7;
            var u = new U(a, true);
            u[T[k ^ 17]](T[k ^ 22], T[k ^ 18]);
            if (c) u.set(b, c);
            return u;
        };
    })(_yt_player);"#;

    solver
        .load_player("xor_u", xor_preassign_player)
        .expect("XOR pre-assignment player should load");
    let (sig_u, n_u) = solver
        .solve_pair("xor_u", Some("abc"), Some("55"))
        .expect("XOR pre-assignment solve");
    assert_eq!(sig_u.as_deref(), Some("ps_abc"));
    assert_eq!(n_u.as_deref(), Some("pre_55"));

    // 4. Automatic fallback to raw `H`-filtered slice when solver accesses `g["dyn" + "Fn"]`.
    let dynamic_player = r#"var _yt_player={};(function(g){
        var window=this;
        g.dynFn = function(v){ return "fallback_" + v; };
        var U = function(a, flag){ this.m = {}; };
        U.prototype.set = function(k, v){ this.m[k] = v; };
        U.prototype.get = function(k){ return this.m[k]; };
        U.prototype.go = function(){
            var key = "dyn" + "Fn";
            this.m.n = this.m.n ? g[key](this.m.n) : null;
            this.m.s = this.m.s;
        };
        var f = function(a, b, c){ var u = new U(a, !0); u.set("alr", "yes"); if (c) u.set(b, c); return u; };
    })(_yt_player);"#;

    solver
        .load_player("dyn_fallback", dynamic_player)
        .expect("dynamic player should load");
    let (_, n_fb) = solver
        .solve_pair("dyn_fallback", None, Some("77"))
        .expect("dynamic g[expr] must succeed via automatic raw H-filtered fallback");
    assert_eq!(n_fb.as_deref(), Some("fallback_77"));
}

#[cfg(not(feature = "js_solver"))]
#[test]
fn disabled_feature_reports_unavailable_cleanly() {
    assert!(!JsChallengeSolver::is_available());
    let solver = JsChallengeSolver::new();
    assert_eq!(
        solver.load_player("p1", SYNTHETIC_YT_PLAYER),
        Err(SolverError::EngineDisabled)
    );
    assert_eq!(
        solver.solve("p1", &["abcd".into()], &[]),
        Err(SolverError::EngineDisabled)
    );
}

#[test]
fn page_and_iframe_configs_extract_player_path_version_and_sts() {
    let page = r#"x"VISITOR_DATA":"Cgt\u003d\u003d","INNERTUBE_CONTEXT_CLIENT_VERSION":"1.20261006.10.00",y <script src="/s/player/5203c085/player_es6.vflset/en_US/base.js" nonce="a">"#;
    let cfg = parse_config(page).expect("valid page config");
    assert_eq!(cfg.client_version, "1.20261006.10.00");
    assert_eq!(cfg.visitor_data, "Cgt==");
    assert_eq!(cfg.player_path, "/s/player/5203c085/player_es6.vflset/en_US/base.js");
    assert_eq!(player_id(&cfg.player_path), Some("5203c085"));
    assert!(parse_config("missing player tag").is_none());

    let iframe = r#"var x = "https:\/\/www.youtube.com\/s\/player\/b6fad11a\/www-widgetapi.vflset\/www-widgetapi.js";"#;
    assert_eq!(
        parse_iframe_api_player_path(iframe).as_deref(),
        Some("/s/player/b6fad11a/player_ias.vflset/en_US/base.js")
    );
    assert_eq!(
        parse_iframe_api_player_path(&iframe.replace("\\/", "/")).as_deref(),
        Some("/s/player/b6fad11a/player_ias.vflset/en_US/base.js")
    );
    assert!(parse_iframe_api_player_path("https://www.youtube.com/s/player/bad$id/x").is_none());

    assert_eq!(number_after("a,signatureTimestamp:20732,b", "signatureTimestamp"), Some(20732));
    assert_eq!(number_after("signatureTimestamp = 1,sts:20732;", "signatureTimestamp"), None);
    assert_eq!(number_after("x sts=20733", "sts"), Some(20733));
}

#[test]
fn ciphered_formats_url_params_and_nonces_preserve_invariants() {
    let f = json!({
        "signatureCipher": "s=AB%3DCD&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fexpire%3D4102444800%26n%3Dxyz%26c%3DWEB_REMIX"
    });
    let read = read_format(&f).expect("ciphered format");
    assert_eq!(read.signature.as_deref(), Some("AB=CD"));
    assert_eq!(read.parameter, "sig");
    assert_eq!(
        read.url,
        "https://rr1.googlevideo.com/videoplayback?expire=4102444800&n=xyz&c=WEB_REMIX"
    );
    assert_eq!(query_value(&read.url, "n").as_deref(), Some("xyz"));
    assert!(read_format(&json!({"url": "http://insecure.example/audio"})).is_none());
    assert!(read_format(&json!({})).is_none());

    let updated = with_params(
        "https://a/v?expire=1&n=old&x=a%2Bb",
        &[("n", "new value"), ("sig", "A=B/C")],
    );
    assert_eq!(updated, "https://a/v?expire=1&n=new%20value&x=a%2Bb&sig=A%3DB%2FC");
    assert_eq!(percent_decode(&percent_encode("é=/ +")), "é=/ +");

    let (cpn_a, cpn_b) = (random_cpn(), random_cpn());
    assert_eq!(cpn_a.len(), 16);
    assert!(cpn_a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
    assert_ne!(cpn_a, cpn_b);
    let req_id = random_req_id();
    assert!((1..(1u64 << 53)).contains(&req_id));
}

#[test]
fn audio_and_video_format_selectors_honor_ceilings_and_codec_filters() {
    let response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 270_000, "drmFamilies": ["WIDEVINE"], "itag": 774},
        {"mimeType": "audio/mp4; codecs=\"ec-3\"", "bitrate": 384_000, "audioChannels": 6, "itag": 328},
        {"mimeType": "audio/mp4", "bitrate": 48_000, "audioChannels": 2, "itag": 139},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 70_000, "audioChannels": 2, "itag": 250},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 136_000, "audioChannels": 2, "itag": 251},
        {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 256_000, "audioChannels": 2, "itag": 141},
    ]}});
    assert_eq!(best_audio(&response, Quality::Low).unwrap()["itag"], 250);
    assert_eq!(best_audio(&response, Quality::Normal).unwrap()["itag"], 251);
    assert_eq!(best_audio(&response, Quality::High).unwrap()["itag"], 141);

    let heavy_only = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/webm", "bitrate": 270_000, "itag": 774}
    ]}});
    assert_eq!(best_audio(&heavy_only, Quality::Low).unwrap()["itag"], 774);

    let video_resp = json!({"streamingData": {
        "adaptiveFormats": [
            {"mimeType": "video/mp4; codecs=\"av01.0.08M.08\"", "height": 1080, "bitrate": 4_000_000, "itag": 399},
            {"mimeType": "video/mp4; codecs=\"avc1.640028\"", "height": 1080, "bitrate": 2_000_000, "itag": 137},
            {"mimeType": "video/webm; codecs=\"vp9\"", "height": 1080, "bitrate": 1_500_000, "itag": 248},
            {"mimeType": "video/mp4; codecs=\"avc1.640028\"", "height": 720, "bitrate": 1_000_000, "itag": 136},
            {"mimeType": "video/mp4; codecs=\"av01\"", "height": 2160, "bitrate": 9_000_000, "itag": 701}
        ],
        "formats": [{"mimeType": "video/mp4", "height": 360, "itag": 18}]
    }});
    let (best_default, muxed) = best_video(&video_resp).unwrap();
    assert_eq!((best_default["itag"].as_u64(), muxed), (Some(137), false));
    let (best_720, muxed_720) = best_video_with_ceiling(&video_resp, Some(720)).unwrap();
    assert_eq!((best_720["itag"].as_u64(), muxed_720), (Some(136), false));

    let muxed_only = json!({"streamingData": {
        "adaptiveFormats": [{"mimeType": "audio/mp4", "bitrate": 128_000}],
        "formats": [{"mimeType": "video/mp4", "height": 360, "itag": 18}]
    }});
    let (m_best, m_flag) = best_video(&muxed_only).unwrap();
    assert_eq!((m_best["itag"].as_u64(), m_flag), (Some(18), true));
}

#[test]
fn best_audio_selects_stereo_lossless_flac_and_alac_on_high_quality() {
    let flac_response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/mp4; codecs=\"flac\"", "bitrate": 1_400_000, "audioChannels": 6, "itag": 901},
        {"mimeType": "audio/mp4; codecs=\"flac\"", "bitrate": 1_200_000, "audioChannels": 2, "drmFamilies": ["WIDEVINE"], "itag": 902},
        {"mimeType": "audio/mp4; codecs=\"iamf\"", "bitrate": 1_100_000, "audioChannels": 2, "itag": 903},
        {"mimeType": "audio/mp4; codecs=\"flac\"", "bitrate": 950_000, "audioChannels": 2, "itag": 904},
        {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 256_000, "audioChannels": 2, "itag": 141},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160_000, "audioChannels": 2, "itag": 251},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 70_000, "audioChannels": 2, "itag": 250},
    ]}});
    assert_eq!(best_audio(&flac_response, Quality::High).unwrap()["itag"], 904);
    assert_eq!(best_audio(&flac_response, Quality::Normal).unwrap()["itag"], 251);
    assert_eq!(best_audio(&flac_response, Quality::Low).unwrap()["itag"], 250);

    let alac_response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/mp4; codecs=\"ec-3\"", "bitrate": 1_000_000, "audioChannels": 2, "itag": 911},
        {"mimeType": "audio/mp4; codecs=\"alac\"", "bitrate": 920_000, "audioChannels": 2, "itag": 912},
        {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 256_000, "audioChannels": 2, "itag": 141},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160_000, "audioChannels": 2, "itag": 251},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 64_000, "audioChannels": 2, "itag": 250},
    ]}});
    assert_eq!(best_audio(&alac_response, Quality::High).unwrap()["itag"], 912);
    assert_eq!(best_audio(&alac_response, Quality::Normal).unwrap()["itag"], 251);
    assert_eq!(best_audio(&alac_response, Quality::Low).unwrap()["itag"], 250);
}

#[test]
fn failover_order_mobile_request_headers_playability_and_ping_allowlist() {
    assert_eq!(choose_client_order(true, None), [StreamClient::WebRemix, StreamClient::AndroidVr]);
    assert_eq!(choose_client_order(false, None), [StreamClient::AndroidVr, StreamClient::WebRemix]);
    assert_eq!(StreamClient::WebRemix.log_name(), "WEB_REMIX");
    assert_eq!(StreamClient::AndroidVr.log_name(), "ANDROID_VR");

    let failed_web = ClientTrackState::new(StreamClient::WebRemix, true);
    assert_eq!(
        choose_client_order(true, Some(failed_web)),
        [StreamClient::AndroidVr, StreamClient::WebRemix]
    );
    let failed_vr = ClientTrackState::new(StreamClient::AndroidVr, true);
    assert_eq!(
        choose_client_order(false, Some(failed_vr)),
        [StreamClient::WebRemix, StreamClient::AndroidVr]
    );
    if let Some(expired_at) = Instant::now().checked_sub(CLIENT_PREFS_TTL + Duration::from_secs(5))
    {
        let expired = ClientTrackState {
            last_used: StreamClient::WebRemix,
            prefer_alternate: true,
            updated_at: expired_at,
        };
        assert_eq!(
            choose_client_order(true, Some(expired)),
            [StreamClient::WebRemix, StreamClient::AndroidVr]
        );
    }

    let client = Client::new();
    let req = build_mobile_player_request(&client, "dQw4w9WgXcQ")
        .build()
        .expect("mobile request");
    assert_eq!(req.url().as_str(), MOBILE_PLAYER_API);
    assert_eq!(
        req.headers().get(header::USER_AGENT).and_then(|v| v.to_str().ok()),
        Some(MOBILE_USER_AGENT)
    );
    assert_eq!(
        req.headers().get("X-YouTube-Client-Version").and_then(|v| v.to_str().ok()),
        Some(MOBILE_CLIENT_VERSION)
    );
    assert!(req.headers().get(header::COOKIE).is_none());
    assert!(req.headers().get(header::AUTHORIZATION).is_none());

    assert!(playability_issue(&json!({"playabilityStatus": {"status": "OK"}})).is_none());
    let reload = json!({
        "playabilityStatus": {
            "status": "UNPLAYABLE",
            "reason": "The page needs\nto be   reloaded."
        }
    });
    let (status, reason) = playability_issue(&reload).unwrap();
    assert_eq!(status, "UNPLAYABLE");
    assert_eq!(reason.as_deref(), Some("The page needs to be reloaded."));
    assert!(needs_session_reload(status, reason.as_deref()));
    assert_eq!(
        format_playability_error("track", status, reason.as_deref()),
        "track not playable (UNPLAYABLE: The page needs to be reloaded.)"
    );

    assert!(playback_ping_url("https://music.youtube.com/api/stats/playback").is_some());
    assert!(playback_ping_url("https://s.youtube.com/api/stats/playback").is_some());
    for unsafe_url in [
        "http://s.youtube.com/api/stats/playback",
        "https://s.youtube.com:8443/api/stats/playback",
        "https://youtube.com.evil.example/api/stats/playback",
        "https://user:secret@s.youtube.com/api/stats/playback",
        "https://127.0.0.1/api/stats/playback",
        "https://.youtube.com/api/stats/playback",
    ] {
        assert!(playback_ping_url(unsafe_url).is_none(), "accepted unsafe ping: {unsafe_url}");
    }
}
