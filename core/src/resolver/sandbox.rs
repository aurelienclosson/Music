//! Persistent warm QuickJS-NG (`rquickjs`) sandbox worker for YouTube challenge execution.
//!
//! Owns the isolated QuickJS-NG virtual machine lifecycles backing [`super::JsChallengeSolver`]
//! and enforces:
//! - Persistent warm execution: each cached player runs on a dedicated 4 MiB-stack worker thread
//!   retaining its own `rquickjs::Runtime`, `Context`, and compiled `sig`/`n` closures in RAM so
//!   subsequent tracks solve in milliseconds with zero script re-evaluation.
//! - Strict realm isolation: every cached player owns a completely separate `Runtime` and
//!   `Context` with zero OS, filesystem, network, or module-loader globals, and a frozen
//!   `globalThis.location` (`https://www.youtube.com/watch?v=yt-dlp-wins`).
//! - Hard resource bounds: 64 MiB heap limit, 2 MiB JS call stack limit, and a 2-second
//!   monotonic `set_interrupt_handler` deadline per evaluation.
//! - Transparent fallback: attempts the minimal scope-aware tree-shaken slice first and
//!   automatically switches to the raw `H`-filtered slice if runtime init or execution throws a
//!   non-timeout error (such as a dynamic `g[expr]` lookup).

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Object, Persistent, Runtime, Value};

use super::{
    ast_extract::{extract_raw_fallback_script, ExtractedPlayer},
    js_solver::{SolvedChallenges, SolverError},
    sandbox_bootstrap::{sanitize_js_error, INSTANTIATE_RUNNER, SANDBOX_BOOTSTRAP},
};

const WORKER_THREAD_STACK_BYTES: usize = 4 * 1024 * 1024;
const SANDBOX_MEMORY_LIMIT_BYTES: usize = 64 * 1024 * 1024;
const SANDBOX_MAX_STACK_BYTES: usize = 2 * 1024 * 1024;
const EVAL_DEADLINE_MS: u64 = 2_000;
const WORKER_IDLE_TTL: Duration = Duration::from_secs(5);

#[cfg(target_os = "windows")]
fn compact_process_heap() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetProcessHeap() -> *mut std::ffi::c_void;
        fn HeapCompact(h_heap: *mut std::ffi::c_void, dw_flags: u32) -> usize;
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut std::ffi::c_void,
            dw_min_working_set_size: usize,
            dw_max_working_set_size: usize,
        ) -> i32;
    }
    unsafe {
        let heap = GetProcessHeap();
        if !heap.is_null() {
            let _ = HeapCompact(heap, 0);
        }
        let proc = GetCurrentProcess();
        if !proc.is_null() {
            let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn compact_process_heap() {}

static MONOTONIC_EPOCH: OnceLock<Instant> = OnceLock::new();

fn monotonic_ms() -> u64 {
    let epoch = MONOTONIC_EPOCH.get_or_init(Instant::now);
    // Offset by +1 so `0` is strictly reserved as "no deadline armed".
    epoch.elapsed().as_millis().min(u64::MAX as u128 - 1) as u64 + 1
}

struct DeadlineGuard<'a> {
    deadline_ms: &'a AtomicU64,
}

impl<'a> DeadlineGuard<'a> {
    fn arm(deadline_ms: &'a AtomicU64, interrupted: &AtomicBool, timeout_ms: u64) -> Self {
        interrupted.store(false, Ordering::Relaxed);
        deadline_ms.store(monotonic_ms().saturating_add(timeout_ms), Ordering::Relaxed);
        Self { deadline_ms }
    }
}

impl Drop for DeadlineGuard<'_> {
    fn drop(&mut self) {
        self.deadline_ms.store(0, Ordering::Relaxed);
    }
}

/// Thread-local QuickJS-NG runtime + context + precompiled challenge closures.
///
/// Field drop order is strictly `sig_fn`, `n_fn`, `ctx`, `_rt` (and enforced explicitly in
/// [`Drop`]) so no [`Persistent`] JS handle ever outlives its owning runtime.
struct WarmEngine {
    sig_fn: Option<Persistent<Function<'static>>>,
    n_fn: Option<Persistent<Function<'static>>>,
    ctx: Context,
    _rt: Runtime,
    deadline_ms: Arc<AtomicU64>,
    interrupted: Arc<AtomicBool>,
}

impl Drop for WarmEngine {
    fn drop(&mut self) {
        self.sig_fn.take();
        self.n_fn.take();
    }
}

impl WarmEngine {
    fn instantiate(script: &str) -> Result<Self, (SolverError, bool)> {
        let rt = Runtime::new().map_err(|e| {
            (
                SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())),
                false,
            )
        })?;
        rt.set_memory_limit(SANDBOX_MEMORY_LIMIT_BYTES);
        rt.set_max_stack_size(SANDBOX_MAX_STACK_BYTES);

        let deadline_ms = Arc::new(AtomicU64::new(0));
        let interrupted = Arc::new(AtomicBool::new(false));
        let cb_deadline = Arc::clone(&deadline_ms);
        let cb_interrupted = Arc::clone(&interrupted);
        rt.set_interrupt_handler(Some(Box::new(move || {
            let limit = cb_deadline.load(Ordering::Relaxed);
            if limit != 0 && monotonic_ms() >= limit {
                cb_interrupted.store(true, Ordering::Relaxed);
                true
            } else {
                false
            }
        })));

        let ctx = Context::full(&rt).map_err(|e| {
            (
                SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())),
                false,
            )
        })?;

        let (sig_fn, n_fn) = {
            let _guard = DeadlineGuard::arm(&deadline_ms, &interrupted, EVAL_DEADLINE_MS);
            ctx.with(|ctx| -> Result<_, SolverError> {
                ctx.eval::<(), _>(SANDBOX_BOOTSTRAP)
                    .catch(&ctx)
                    .map_err(|e| SolverError::InvalidPlayerScript(format_caught_error(&ctx, e)))?;

                let runner: Function<'_> = ctx
                    .eval(INSTANTIATE_RUNNER)
                    .catch(&ctx)
                    .map_err(|e| SolverError::InvalidPlayerScript(format_caught_error(&ctx, e)))?;

                let fns_val: Value<'_> = runner
                    .call((script,))
                    .catch(&ctx)
                    .map_err(|e| SolverError::InvalidPlayerScript(format_caught_error(&ctx, e)))?;

                let fns_obj = Object::from_value(fns_val).map_err(|_| {
                    SolverError::InvalidPlayerScript(
                        "sandbox function loader returned non-object".into(),
                    )
                })?;

                let sig_val: Value<'_> = fns_obj
                    .get("sig")
                    .catch(&ctx)
                    .map_err(|e| SolverError::InvalidPlayerScript(format_caught_error(&ctx, e)))?;
                let n_val: Value<'_> = fns_obj
                    .get("n")
                    .catch(&ctx)
                    .map_err(|e| SolverError::InvalidPlayerScript(format_caught_error(&ctx, e)))?;

                let sig_fn = sig_val.into_function().map(|f| Persistent::save(&ctx, f));
                let n_fn = n_val.into_function().map(|f| Persistent::save(&ctx, f));

                Ok((sig_fn, n_fn))
            })
            .map_err(|err| (err, interrupted.load(Ordering::Relaxed)))?
        };

        Ok(Self {
            sig_fn,
            n_fn,
            ctx,
            _rt: rt,
            deadline_ms,
            interrupted,
        })
    }

    fn has_sig(&self) -> bool {
        self.sig_fn.is_some()
    }

    fn has_n(&self) -> bool {
        self.n_fn.is_some()
    }

    fn was_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::Relaxed)
    }

    fn solve_batches(
        &self,
        player_id: &str,
        sig: &[String],
        n: &[String],
    ) -> Result<SolvedChallenges, SolverError> {
        let mut out = SolvedChallenges {
            sig: HashMap::with_capacity(sig.len()),
            n: HashMap::with_capacity(n.len()),
        };

        if !sig.is_empty() {
            let sig_persistent = self.sig_fn.as_ref().ok_or_else(|| {
                SolverError::MissingChallengeFunction {
                    player_id: player_id.to_owned(),
                    kind: "sig",
                }
            })?;
            for token in sig {
                if !out.sig.contains_key(token) {
                    let solved = self.eval_single(sig_persistent, "sig", token)?;
                    out.sig.insert(token.clone(), solved);
                }
            }
        }

        if !n.is_empty() {
            let n_persistent = self.n_fn.as_ref().ok_or_else(|| {
                SolverError::MissingChallengeFunction {
                    player_id: player_id.to_owned(),
                    kind: "n",
                }
            })?;
            for token in n {
                if !out.n.contains_key(token) {
                    let solved = self.eval_single(n_persistent, "n", token)?;
                    out.n.insert(token.clone(), solved);
                }
            }
        }

        Ok(out)
    }

    fn eval_single(
        &self,
        persistent_fn: &Persistent<Function<'static>>,
        kind: &'static str,
        challenge: &str,
    ) -> Result<String, SolverError> {
        let _guard = DeadlineGuard::arm(&self.deadline_ms, &self.interrupted, EVAL_DEADLINE_MS);
        self.ctx.with(|ctx| {
            let func = persistent_fn.clone().restore(&ctx).map_err(|e| {
                SolverError::ExecutionFailed {
                    kind,
                    reason: sanitize_js_error(&e.to_string()),
                }
            })?;
            let val: Value<'_> = func.call((challenge,)).catch(&ctx).map_err(|e| {
                let reason = if self.interrupted.load(Ordering::Relaxed) {
                    "JavaScript execution deadline exceeded".to_owned()
                } else {
                    format_caught_error(&ctx, e)
                };
                SolverError::ExecutionFailed { kind, reason }
            })?;

            let Some(js_str) = val.as_string() else {
                return Err(SolverError::ExecutionFailed {
                    kind,
                    reason: "challenge function did not return a string".into(),
                });
            };
            js_str
                .to_string()
                .map_err(|e| SolverError::ExecutionFailed {
                    kind,
                    reason: sanitize_js_error(&e.to_string()),
                })
        })
    }
}

fn format_caught_error<'js>(ctx: &Ctx<'js>, err: CaughtError<'js>) -> String {
    let raw = match err {
        CaughtError::Exception(ex) => ex.message().unwrap_or_else(|| ex.to_string()),
        CaughtError::Value(val) => {
            if let Some(s) = val.as_string().and_then(|s| s.to_string().ok()) {
                s
            } else if let Ok(s) = ctx
                .globals()
                .get::<_, Function<'_>>("String")
                .and_then(|f| f.call::<_, String>((val,)))
            {
                s
            } else {
                "JavaScript threw non-string value".to_owned()
            }
        }
        CaughtError::Error(e) => e.to_string(),
    };
    sanitize_js_error(&raw)
}

pub(super) struct WorkerInitResult {
    pub worker: PlayerWorker,
    pub active_script: String,
    pub has_sig: bool,
    pub has_n: bool,
}

type SolveReply = Result<(SolvedChallenges, Option<String>), SolverError>;

enum WorkerCmd {
    Solve {
        player_id: String,
        sig: Vec<String>,
        n: Vec<String>,
        reply: mpsc::SyncSender<SolveReply>,
    },
}

/// Thread-safe (`Send + Sync`) handle to a dedicated QuickJS-NG player worker thread.
pub(super) struct PlayerWorker {
    tx: Mutex<Option<mpsc::Sender<WorkerCmd>>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for PlayerWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerWorker").finish_non_exhaustive()
    }
}

impl Drop for PlayerWorker {
    fn drop(&mut self) {
        if let Ok(mut tx_guard) = self.tx.lock() {
            tx_guard.take();
        }
        if let Ok(mut join_guard) = self.join.lock() {
            if let Some(handle) = join_guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl PlayerWorker {
    /// Spawns a dedicated 4 MiB-stack QuickJS-NG worker thread for `extracted`, instantiating
    /// the tree-shaken script first and falling back to `fallback_js` if init fails.
    pub(super) fn spawn(extracted: ExtractedPlayer) -> Result<WorkerInitResult, SolverError> {
        Self::spawn_with_idle_ttl(extracted, WORKER_IDLE_TTL)
    }

    pub(super) fn spawn_with_idle_ttl(
        extracted: ExtractedPlayer,
        idle_ttl: Duration,
    ) -> Result<WorkerInitResult, SolverError> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(String, bool, bool), SolverError>>(1);

        let handle = thread::Builder::new()
            .name("seaow-qjs".to_owned())
            .stack_size(WORKER_THREAD_STACK_BYTES)
            .spawn(move || run_worker_loop(extracted, cmd_rx, init_tx, idle_ttl))
            .map_err(|e| {
                SolverError::InvalidPlayerScript(format!("failed to spawn QuickJS worker: {e}"))
            })?;

        let init_res = init_rx.recv().map_err(|_| {
            SolverError::InvalidPlayerScript("QuickJS worker terminated during init".into())
        })?;

        match init_res {
            Ok((active_script, has_sig, has_n)) => Ok(WorkerInitResult {
                worker: Self {
                    tx: Mutex::new(Some(cmd_tx)),
                    join: Mutex::new(Some(handle)),
                },
                active_script,
                has_sig,
                has_n,
            }),
            Err(err) => {
                drop(cmd_tx);
                let _ = handle.join();
                Err(err)
            }
        }
    }

    /// Executes `sig` and `n` challenge batches on the persistent warm QuickJS-NG worker.
    /// Returns `(solved, Some(fallback_script))` if lazy fallback swapped the underlying script.
    pub(super) fn solve_batches(
        &self,
        player_id: &str,
        sig: &[String],
        n: &[String],
    ) -> SolveReply {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let cmd = WorkerCmd::Solve {
            player_id: player_id.to_owned(),
            sig: sig.to_vec(),
            n: n.to_vec(),
            reply: reply_tx,
        };
        {
            let guard = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            let Some(tx) = guard.as_ref() else {
                return Err(SolverError::ExecutionFailed {
                    kind: "solver",
                    reason: "QuickJS worker is shut down".into(),
                });
            };
            tx.send(cmd).map_err(|_| SolverError::ExecutionFailed {
                kind: "solver",
                reason: "QuickJS worker channel closed".into(),
            })?;
        }
        reply_rx.recv().map_err(|_| SolverError::ExecutionFailed {
            kind: "solver",
            reason: "QuickJS worker terminated while solving".into(),
        })?
    }
}

fn instantiate_with_fallback(
    shaken_js: String,
    fallback_source: &mut Option<String>,
    want_sig: bool,
    want_n: bool,
) -> Result<(WarmEngine, String), SolverError> {
    let has_any = |eng: &WarmEngine| (want_sig && eng.has_sig()) || (want_n && eng.has_n());

    let (first_err, was_interrupted) = match WarmEngine::instantiate(&shaken_js) {
        Ok(eng) if has_any(&eng) => return Ok((eng, shaken_js)),
        Ok(_) => (
            SolverError::InvalidPlayerScript("failed to instantiate challenge functions".into()),
            false,
        ),
        Err(pair) => pair,
    };

    if !was_interrupted {
        if let Some(raw_src) = fallback_source.take() {
            let raw = extract_raw_fallback_script(&raw_src)?;
            return match WarmEngine::instantiate(&raw) {
                Ok(eng) if has_any(&eng) => Ok((eng, raw)),
                Ok(_) => Err(SolverError::InvalidPlayerScript(
                    "failed to instantiate challenge functions".into(),
                )),
                Err((err, _)) => Err(err),
            };
        }
    }
    Err(first_err)
}

fn run_worker_loop(
    extracted: ExtractedPlayer,
    cmd_rx: mpsc::Receiver<WorkerCmd>,
    init_tx: mpsc::SyncSender<Result<(String, bool, bool), SolverError>>,
    idle_ttl: Duration,
) {
    let ExtractedPlayer {
        shaken_js,
        mut fallback_source,
        has_sig: extracted_has_sig,
        has_n: extracted_has_n,
    } = extracted;

    let (initial_engine, mut active_script) = match instantiate_with_fallback(
        shaken_js,
        &mut fallback_source,
        extracted_has_sig,
        extracted_has_n,
    ) {
        Ok(pair) => pair,
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return;
        }
    };

    let has_sig = extracted_has_sig && initial_engine.has_sig();
    let has_n = extracted_has_n && initial_engine.has_n();
    if init_tx.send(Ok((active_script.clone(), has_sig, has_n))).is_err() {
        return;
    }

    let mut engine: Option<WarmEngine> = Some(initial_engine);

    loop {
        let cmd = match engine.is_some() {
            true => match cmd_rx.recv_timeout(idle_ttl) {
                Ok(cmd) => cmd,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // Release QuickJS-NG runtime + JS heap during idle playback and compact OS heap.
                    engine = None;
                    compact_process_heap();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            false => match cmd_rx.recv() {
                Ok(cmd) => cmd,
                Err(_) => break,
            },
        };

        match cmd {
            WorkerCmd::Solve {
                player_id,
                sig,
                n,
                reply,
            } => {
                if engine.is_none() {
                    match WarmEngine::instantiate(&active_script) {
                        Ok(fresh) => engine = Some(fresh),
                        Err((err, _)) => {
                            let _ = reply.send(Err(err));
                            continue;
                        }
                    }
                }
                let eng = engine.as_mut().expect("engine initialized above");
                let mut result = eng.solve_batches(&player_id, &sig, &n);
                let mut swapped_script = None;

                if result.is_ok() && (!sig.is_empty() || !n.is_empty()) {
                    // Tree-shaken slice solved real challenges cleanly; release fallback RAM.
                    fallback_source = None;
                } else if result.is_err() && !eng.was_interrupted() {
                    if let Some(raw_src) = fallback_source.take() {
                        if let Ok(raw) = extract_raw_fallback_script(&raw_src) {
                            if let Ok(fallback_engine) = WarmEngine::instantiate(&raw) {
                                *eng = fallback_engine;
                                result = eng.solve_batches(&player_id, &sig, &n);
                                if result.is_ok() {
                                    active_script = raw.clone();
                                    swapped_script = Some(raw);
                                }
                            }
                        }
                    }
                }

                let _ = reply.send(result.map(|solved| (solved, swapped_script)));
            }
        }
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;

    #[test]
    fn quickjs_worker_releases_engine_after_idle_ttl_and_reinstantiates_transparently() {
        let extracted = ExtractedPlayer {
            shaken_js: "_result.sig = function(s){return s.split('').reverse().join('');};\n_result.n = function(n){return 'ok_' + n;};\n".into(),
            fallback_source: None,
            has_sig: true,
            has_n: true,
        };
        let init = PlayerWorker::spawn_with_idle_ttl(extracted, Duration::from_millis(25))
            .expect("worker spawn");
        let (first, _) = init
            .worker
            .solve_batches("p1", &["abc".into()], &["42".into()])
            .expect("first solve");
        assert_eq!(first.sig.get("abc").map(String::as_str), Some("cba"));
        assert_eq!(first.n.get("42").map(String::as_str), Some("ok_42"));

        // Wait past idle TTL so QuickJS runtime is dropped, then verify lazy re-instantiation.
        thread::sleep(Duration::from_millis(60));
        let (second, _) = init
            .worker
            .solve_batches("p1", &["xyz".into()], &["99".into()])
            .expect("second solve after idle drop");
        assert_eq!(second.sig.get("xyz").map(String::as_str), Some("zyx"));
        assert_eq!(second.n.get("99").map(String::as_str), Some("ok_99"));
    }
}
