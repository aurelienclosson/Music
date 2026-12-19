//! Unit tests for stream caching, bounded speculative prefetching, LRU eviction,
//! `yt-dlp` fallback argument/cache confinement, and foreground failover behavior.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn resolver() -> Arc<Resolver> {
    Arc::new(Resolver::new(Arc::new(Native::new(
        crate::auth::Auth::new(std::env::temp_dir()),
        std::env::temp_dir(),
    ))))
}

fn stream(id: &str) -> Stream {
    Stream::new(format!("https://example.test/{id}"), None, 4_102_444_800, None)
}

async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("background work should settle");
}

struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[test]
fn background_batch_uses_four_slots_and_deduplicates_pending_tracks() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(Semaphore::new(0));
        let ids: Vec<_> = (0..8).map(|i| format!("track{i}")).collect();
        let fetch = {
            let (running, peak, calls, gate) =
                (running.clone(), peak.clone(), calls.clone(), gate.clone());
            move |id: String| {
                let (running, peak, calls, gate) =
                    (running.clone(), peak.clone(), calls.clone(), gate.clone());
                async move {
                    let active = running.fetch_add(1, Ordering::SeqCst) + 1;
                    let _running = Running(running);
                    peak.fetch_max(active, Ordering::SeqCst);
                    calls.fetch_add(1, Ordering::SeqCst);
                    gate.acquire().await.unwrap().forget();
                    Ok(stream(&id))
                }
            }
        };
        resolver.prefetch_using(ids.clone(), fetch.clone());
        resolver.prefetch_using(ids.clone(), fetch);
        until(|| running.load(Ordering::SeqCst) == BACKGROUND).await;
        assert_eq!(calls.load(Ordering::SeqCst), BACKGROUND);
        gate.add_permits(8);
        until(|| ids.iter().all(|id| resolver.is_ready(id))).await;
        assert_eq!(
            calls.load(Ordering::SeqCst),
            8,
            "each reserved stream has one lookup"
        );
        assert_eq!(peak.load(Ordering::SeqCst), BACKGROUND);
    });
}

#[test]
fn account_and_quality_changes_cancel_running_and_queued_prefetch() {
    tauri::async_runtime::block_on(async {
        for quality_change in [false, true] {
            let resolver = resolver();
            let calls = Arc::new(AtomicUsize::new(0));
            let running = Arc::new(AtomicUsize::new(0));
            let fetch = {
                let (calls, running) = (calls.clone(), running.clone());
                move |_id: String| {
                    let (calls, running) = (calls.clone(), running.clone());
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        running.fetch_add(1, Ordering::SeqCst);
                        let _running = Running(running);
                        std::future::pending::<Result<Stream, String>>().await
                    }
                }
            };
            resolver.prefetch_using((0..6).map(|i| format!("old{i}")).collect(), fetch);
            until(|| calls.load(Ordering::SeqCst) == BACKGROUND).await;
            if quality_change {
                resolver.set_quality(Quality::Low);
            } else {
                resolver.clear();
            }
            until(|| {
                resolver.background.available_permits() == BACKGROUND
                    && running.load(Ordering::SeqCst) == 0
            })
            .await;
            assert_eq!(
                calls.load(Ordering::SeqCst),
                BACKGROUND,
                "queued old-scope work never starts"
            );
            assert!(resolver.lock().is_empty());
            resolver.prefetch_using(vec!["new".into()], |id| async move { Ok(stream(&id)) });
            until(|| resolver.is_ready("new")).await;
            assert_eq!(
                resolver.lock().len(),
                1,
                "cancelled work cannot remove or fill a new scope's cache"
            );
        }
    });
}

#[test]
fn foreground_lookup_bypasses_background_slots_and_reuses_its_reservation() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        let permits = resolver
            .background
            .clone()
            .acquire_many_owned(BACKGROUND as u32)
            .await
            .unwrap();
        let background_calls = Arc::new(AtomicUsize::new(0));
        resolver.prefetch_using(vec!["clicked".into()], {
            let background_calls = background_calls.clone();
            move |id| {
                background_calls.fetch_add(1, Ordering::SeqCst);
                async move { Ok(stream(&id)) }
            }
        });
        let cell = resolver.cell("clicked");
        let found = tokio::time::timeout(
            Duration::from_millis(100),
            resolver.resolve_using("clicked", cell, || async { Ok(stream("clicked")) }),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(found, stream("clicked"));
        drop(permits);
        until(|| resolver.background.available_permits() == BACKGROUND).await;
        assert_eq!(
            background_calls.load(Ordering::SeqCst),
            0,
            "a foreground-completed cell does not get fetched again"
        );
    });
}

#[test]
fn failed_prefetch_is_retryable_without_poisoning_its_reservation() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        resolver.prefetch_using(vec!["retry".into()], |_| async {
            Err("simulated network failure".into())
        });
        until(|| !resolver.is_known("retry")).await;
        assert!(
            !resolver.is_in_flight("retry"),
            "a failed speculative lookup is retryable, not still running"
        );
        resolver.prefetch_using(vec!["retry".into()], |id| async move { Ok(stream(&id)) });
        until(|| resolver.is_ready("retry")).await;
    });
}

#[test]
fn native_only_prefetch_failures_do_not_queue_fallbacks_ahead_of_a_click() {
    tauri::async_runtime::block_on(async {
        // This resolver is signed out, so its real Native fails before any HTTP call.
        // Hold the yt-dlp slot: any speculative fallback would remain queued forever.
        let resolver = resolver();
        let fallback_slot = resolver.ytdlp_lock.clone().acquire_owned().await.unwrap();
        let missing = Tools {
            ytdlp: Some(PathBuf::from("this-program-does-not-exist")),
            deno: Some(PathBuf::from("missing-deno")),
            cookies: None,
        };
        let ids: Vec<_> = (0..BACKGROUND).map(|i| format!("speculative{i}")).collect();
        resolver.prefetch_many(ids.clone(), missing.clone());
        until(|| {
            ids.iter().all(|id| !resolver.is_known(id))
                && resolver.background.available_permits() == BACKGROUND
        })
        .await;
        assert!(ids.iter().all(|id| !resolver.is_ready(id)));
        assert!(ids.iter().all(|id| !resolver.is_in_flight(id)));
        assert_eq!(
            resolver.ytdlp_lock.available_permits(),
            0,
            "the test still holds the only fallback slot"
        );

        let mut clicked = Box::pin(resolver.resolve("new-click", missing));
        assert!(
            tokio::time::timeout(Duration::from_millis(20), clicked.as_mut())
                .await
                .is_err(),
            "foreground still reaches and waits for its fallback slot"
        );
        drop(fallback_slot);
        let error = tokio::time::timeout(Duration::from_secs(2), clicked)
            .await
            .unwrap()
            .unwrap_err();
        assert!(
            error.starts_with("yt-dlp could not start:"),
            "foreground fallback must still be attempted: {error}"
        );
    });
}

#[test]
fn foreground_waiting_on_a_failed_speculation_retries_with_its_own_fallback() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        let fallback_slot = resolver.ytdlp_lock.clone().acquire_owned().await.unwrap();
        let native_started = Arc::new(AtomicUsize::new(0));
        let native_gate = Arc::new(Semaphore::new(0));
        resolver.prefetch_using(vec!["same-click".into()], {
            let (native_started, native_gate) = (native_started.clone(), native_gate.clone());
            move |_| {
                let (native_started, native_gate) = (native_started.clone(), native_gate.clone());
                async move {
                    native_started.fetch_add(1, Ordering::SeqCst);
                    native_gate.acquire().await.unwrap().forget();
                    Err("speculative native lookup failed".into())
                }
            }
        });
        until(|| native_started.load(Ordering::SeqCst) == 1).await;
        let missing = Tools {
            ytdlp: Some(PathBuf::from("this-program-does-not-exist")),
            deno: Some(PathBuf::from("missing-deno")),
            cookies: None,
        };
        let mut clicked = Box::pin(resolver.resolve("same-click", missing));
        assert!(tokio::time::timeout(Duration::from_millis(10), clicked.as_mut())
            .await
            .is_err());
        native_gate.add_permits(1);
        assert!(tokio::time::timeout(Duration::from_millis(20), clicked.as_mut())
            .await
            .is_err());
        drop(fallback_slot);
        let error = tokio::time::timeout(Duration::from_secs(2), clicked)
            .await
            .unwrap()
            .unwrap_err();
        assert!(
            error.starts_with("yt-dlp could not start:"),
            "the speculative failure must not become the click's result: {error}"
        );
        assert_eq!(native_started.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn successful_foreground_retry_keeps_the_shared_cell_cached_and_old_scopes_stay_detached() {
    tauri::async_runtime::block_on(async {
        for clear_during_retry in [false, true] {
            let resolver = resolver();
            let gate = Arc::new(Semaphore::new(0));
            let started = Arc::new(AtomicUsize::new(0));
            resolver.prefetch_using(vec!["shared".into()], {
                let (gate, started) = (gate.clone(), started.clone());
                move |_| {
                    let (gate, started) = (gate.clone(), started.clone());
                    async move {
                        started.fetch_add(1, Ordering::SeqCst);
                        gate.acquire().await.unwrap().forget();
                        Err("native miss".into())
                    }
                }
            });
            until(|| started.load(Ordering::SeqCst) == 1).await;
            let fallback_gate = Arc::new(Semaphore::new(0));
            let mut clicked = Box::pin(resolver.resolve_using(
                "shared",
                resolver.cell("shared"),
                {
                    let fallback_gate = fallback_gate.clone();
                    move || async move {
                        fallback_gate.acquire().await.unwrap().forget();
                        Ok(stream("foreground-fallback"))
                    }
                },
            ));
            assert!(tokio::time::timeout(Duration::from_millis(10), clicked.as_mut())
                .await
                .is_err());
            gate.add_permits(1);
            assert!(tokio::time::timeout(Duration::from_millis(10), clicked.as_mut())
                .await
                .is_err());
            until(|| resolver.background.available_permits() == BACKGROUND).await;
            assert!(
                resolver.is_in_flight("shared"),
                "the foreground takeover is active, not a retryable/evictable failed speculation"
            );
            if clear_during_retry {
                resolver.clear();
                let current = resolver.cell("shared");
                current.set(stream("new-scope")).unwrap();
            }
            fallback_gate.add_permits(1);
            assert_eq!(clicked.await.unwrap(), stream("foreground-fallback"));
            assert!(resolver.is_ready("shared"), "the successful retry remains cached");
            let cached = resolver.cell("shared").get().unwrap().clone();
            assert_eq!(
                cached,
                stream(if clear_during_retry {
                    "new-scope"
                } else {
                    "foreground-fallback"
                })
            );
            assert_eq!(resolver.lock().len(), 1);
        }
    });
}

#[test]
fn retryable_empty_cells_remain_evictable_without_growing_the_cache() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        for index in 0..MAX_ENTRIES + 20 {
            let id = format!("failed{index}");
            assert!(resolver
                .resolve_using(&id, resolver.cell(&id), || async { Err("miss".into()) })
                .await
                .is_err());
            assert!(!resolver.is_known(&id));
        }
        assert_eq!(resolver.lock().len(), MAX_ENTRIES);
        let found = resolver
            .resolve_using("new-click", resolver.cell("new-click"), || async {
                Ok(stream("new-click"))
            })
            .await
            .unwrap();
        assert_eq!(found, stream("new-click"));
        assert!(resolver.is_ready("new-click"));
        assert_eq!(resolver.lock().len(), MAX_ENTRIES);
    });
}

#[test]
fn report_simulated_batch_latency_with_the_actual_scheduler() {
    tauri::async_runtime::block_on(async {
        let resolver = resolver();
        let ids: Vec<_> = (0..4).map(|i| format!("timed{i}")).collect();
        let lookup = |id: String| async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            Ok(stream(&id))
        };
        let before = Instant::now();
        for id in &ids {
            resolver
                .resolve_using(id, resolver.cell(id), || lookup(id.clone()))
                .await
                .unwrap();
        }
        let serial = before.elapsed();
        resolver.clear();
        let before = Instant::now();
        resolver.prefetch_using(ids.clone(), lookup);
        until(|| ids.iter().all(|id| resolver.is_ready(id))).await;
        let parallel = before.elapsed();
        println!(
            "simulated latency, four independent 40ms lookups: serial={}ms actual parallel scheduler={}ms (not a YouTube/network benchmark)",
            serial.as_millis(),
            parallel.as_millis()
        );
    });
}

fn tools() -> Tools {
    Tools {
        ytdlp: Some(PathBuf::from("yt-dlp.exe")),
        deno: Some(PathBuf::from("D:/deno.exe")),
        cookies: Some(PathBuf::from("C:/c.txt")),
    }
}

#[test]
fn output_gives_the_address_the_user_agent_and_the_expiry() {
    let s = parse_output(
        "https://rr1.googlevideo.com/videoplayback?expire=4102444800&x=1\nMozilla/5.0 (X11; Linux)\n",
    )
    .unwrap();
    assert_eq!(
        s.url,
        "https://rr1.googlevideo.com/videoplayback?expire=4102444800&x=1"
    );
    assert_eq!(s.user_agent.as_deref(), Some("Mozilla/5.0 (X11; Linux)"));
    assert_eq!(s.expires_at, 4_102_444_800);
    assert!(s.is_fresh());
}

#[test]
fn missing_user_agent_and_expiry_are_tolerated_and_garbage_is_refused() {
    let s = parse_output("https://example.com/a\nNA\n").unwrap();
    assert_eq!(s.user_agent, None);
    assert!(
        s.is_fresh(),
        "an address without expiry lives for a default time"
    );
    assert!(parse_output("ERROR: nothing\n").is_none());
    assert!(parse_output("").is_none());
}

#[test]
fn an_address_about_to_expire_is_not_fresh() {
    let soon = Stream::new("https://x".into(), None, now() + 60, None);
    assert!(!soon.is_fresh());
}

#[test]
fn expiry_is_read_only_from_the_complete_query_parameter() {
    assert_eq!(expiry_of("https://x.test/audio?expire=123&x=1"), Some(123));
    assert_eq!(expiry_of("https://x.test/expire=123?x=1"), None);
    assert_eq!(expiry_of("https://x.test/audio?notexpire=123"), None);
    assert_eq!(expiry_of("https://x.test/audio?expire=123invalid"), None);
    assert_eq!(expiry_of("https://x.test/audio#expire=123"), None);
}

#[test]
fn the_command_line_asks_for_audio_with_cookies_and_a_runtime() {
    let args = arguments("abc123", &tools(), Quality::High);
    assert!(args.iter().any(|a| a == "--ignore-config"));
    assert!(args.iter().any(|a| a == "--no-cache-dir"));
    assert!(args.windows(2).any(|w| w == ["-f", "bestaudio/best"]));
    let light = arguments("abc123", &tools(), Quality::Low);
    assert!(light.iter().any(|a| a == "--ignore-config"));
    assert!(light.iter().any(|a| a == "--no-cache-dir"));
    assert!(light.windows(2).any(|w| w == ["-f", Quality::Low.ytdlp_format()]));
    assert!(args.windows(2).any(|w| w == ["--cookies", "C:/c.txt"]));
    assert!(args.windows(2).any(|w| w == ["--js-runtimes", "deno:D:/deno.exe"]));
    assert_eq!(
        args.last().map(String::as_str),
        Some("https://music.youtube.com/watch?v=abc123")
    );
    let bare = arguments(
        "abc123",
        &Tools {
            cookies: None,
            deno: None,
            ..tools()
        },
        Quality::High,
    );
    assert!(bare.iter().any(|a| a == "--ignore-config"));
    assert!(bare.iter().any(|a| a == "--no-cache-dir"));
    assert!(!bare.iter().any(|a| a == "--cookies" || a == "--js-runtimes"));
}

#[test]
fn ytdlp_arguments_and_environment_prevent_external_cache_and_config_leaks() {
    use std::ffi::OsStr;

    for ext in [Some("youtube:player_client=web_music"), None] {
        let args = arguments_for_client("dQw4w9WgXcQ", &tools(), Quality::Normal, ext);
        assert!(
            args.iter().any(|a| a == "--ignore-config"),
            "missing --ignore-config in {args:?}"
        );
        assert!(
            args.iter().any(|a| a == "--no-cache-dir"),
            "missing --no-cache-dir in {args:?}"
        );
    }

    let cmd = build_ytdlp_command(std::path::Path::new("yt-dlp"), arguments("abc123", &tools(), Quality::High));
    let envs: std::collections::HashMap<_, _> = cmd.get_envs().collect();
    assert_eq!(
        envs.get(OsStr::new("NO_UPDATE_CHECK")).copied().flatten(),
        Some(OsStr::new("1"))
    );
    assert_eq!(
        envs.get(OsStr::new("DENO_NO_UPDATE_CHECK")).copied().flatten(),
        Some(OsStr::new("1"))
    );
    if let Some(local_dir) = crate::paths::local_app_dir() {
        let expected_deno_dir = local_dir.join("native").join("deno_cache");
        assert_eq!(
            envs.get(OsStr::new("DENO_DIR")).copied().flatten(),
            Some(expected_deno_dir.as_os_str())
        );
    }
}

#[test]
fn a_failed_run_is_not_kept_and_known_tracks_are_not_fetched_twice() {
    let resolver = Resolver::new(Arc::new(Native::new(
        crate::auth::Auth::new(std::env::temp_dir()),
        std::env::temp_dir(),
    )));
    let missing = Tools {
        ytdlp: Some(PathBuf::from("this-program-does-not-exist")),
        deno: None,
        cookies: None,
    };
    assert!(tauri::async_runtime::block_on(resolver.resolve("abc123", missing)).is_err());
    assert!(!resolver.is_known("abc123"), "the failure is forgotten");
    let no_ytdlp = Tools {
        ytdlp: None,
        deno: None,
        cookies: None,
    };
    assert!(tauri::async_runtime::block_on(resolver.resolve("abc123", no_ytdlp)).is_err());
    assert!(
        !resolver.is_known("abc123"),
        "the failure without yt-dlp is forgotten"
    );
    let cell = resolver.cell("abc123");
    cell.set(Stream::new("https://x".into(), None, now() + 3600, None))
        .unwrap();
    assert!(resolver.is_ready("abc123"));
    assert!(resolver.is_known("abc123"));
    resolver.forget("abc123");
    assert!(!resolver.is_ready("abc123"));
}

#[test]
fn an_expired_entry_is_replaced_and_the_store_stays_bounded() {
    let resolver = Resolver::new(Arc::new(Native::new(
        crate::auth::Auth::new(std::env::temp_dir()),
        std::env::temp_dir(),
    )));
    resolver
        .cell("old")
        .set(Stream::new("https://x".into(), None, 1, None))
        .unwrap();
    assert!(!resolver.is_ready("old"));
    assert!(
        resolver.cell("old").get().is_none(),
        "a fresh cell replaces the expired one"
    );
    for i in 0..(MAX_ENTRIES + 20) {
        resolver
            .cell(&format!("id{i}"))
            .set(Stream::new("https://x".into(), None, now() + 3600, None))
            .ok();
    }
    assert!(resolver.lock().len() <= MAX_ENTRIES + 1);
}

#[test]
fn pending_lookups_cannot_grow_the_cache_past_its_limit() {
    let resolver = Resolver::new(Arc::new(Native::new(
        crate::auth::Auth::new(std::env::temp_dir()),
        std::env::temp_dir(),
    )));
    let first = resolver.cell("first");
    for i in 0..(MAX_ENTRIES + 20) {
        resolver.cell(&format!("pending{i}"));
    }
    assert_eq!(resolver.lock().len(), MAX_ENTRIES);
    assert!(
        Arc::ptr_eq(&first, &resolver.cell("first")),
        "pending lookups remain deduplicated"
    );
}

#[test]
fn replacing_an_expired_entry_does_not_evict_another_track() {
    let resolver = Resolver::new(Arc::new(Native::new(
        crate::auth::Auth::new(std::env::temp_dir()),
        std::env::temp_dir(),
    )));
    for i in 0..MAX_ENTRIES {
        resolver
            .cell(&format!("id{i}"))
            .set(Stream::new("https://x".into(), None, 1, None))
            .unwrap();
    }
    resolver.cell("id0");
    assert_eq!(resolver.lock().len(), MAX_ENTRIES);
}
