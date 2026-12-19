//! Sandboxed JavaScript challenge solver for YouTube player scripts (`sig` and `n` parameters).
//!
//! Orchestrates three isolated execution tiers (zero external child processes in normal runtime):
//! - Primary isolated in-app WebWorker JIT bundle (`web_solver_bundle`) with a shadowed `location`
//!   sandbox preventing mutation of the WebView's real `globalThis.location` (zero `deno`
//!   subprocesses, zero disk cache).
//! - Secondary zero-permission Deno worker (`vendor/solver_worker.js` + `vendor/ytdlpejs`) with
//!   `DENO_DIR` strictly confined inside `Seaow/<channel>/native/deno_cache`.
//! - Headless zero-WebView zero-Deno fallback: timeout-bounded pure-Rust in-process
//!   `seaowcore::resolver::JsChallengeSolver` (`boa_engine`) executing strictly in RAM with zero
//!   OS/FS/network capabilities.

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{mpsc, Mutex},
    time::Duration,
};

use seaowcore::resolver::{JsChallengeSolver, SolverError};
use serde_json::{json, Value};

use crate::fs_secure;

const SOLVER_TIMEOUT: Duration = Duration::from_secs(25);

const SOLVER_LIB: &str = include_str!("../../../vendor/ytdlpejs/lib.min.js");
const SOLVER_CORE: &str = include_str!("../../../vendor/ytdlpejs/core.min.js");
const SOLVER_WORKER: &str = include_str!("../../../vendor/solver_worker.js");

const EJS_PRELUDE: &str = r#"var __ejs_mods = (typeof lib !== "undefined" && lib && lib.lib) ? lib.lib : (typeof lib !== "undefined" ? lib : {});
var require = function(name) {
  if (__ejs_mods && Object.prototype.hasOwnProperty.call(__ejs_mods, name)) return __ejs_mods[name];
  throw new Error("Unknown module: " + name);
};
Object.assign(globalThis, __ejs_mods);"#;

const EJS_UNWRAP: &str = r#"if (typeof jsc === "object" && jsc && typeof jsc.default === "function") { jsc = jsc.default; }"#;

/// The whole script the Deno process runs.
pub(super) fn solver_script() -> String {
    format!("{SOLVER_LIB}\n{EJS_PRELUDE}\n{SOLVER_CORE}\n{EJS_UNWRAP}\n{SOLVER_WORKER}\n")
}

pub fn web_solver_bundle() -> String {
    const SANDBOX_PREAMBLE: &str = r#"var __yt_real = Function("return this")(); var location = typeof URL !== "undefined" ? new URL("https://www.youtube.com/watch?v=yt-dlp-wins") : { hash: "", host: "www.youtube.com", hostname: "www.youtube.com", href: "https://www.youtube.com/watch?v=yt-dlp-wins", origin: "https://www.youtube.com", password: "", pathname: "/watch", port: "", protocol: "https:", search: "?v=yt-dlp-wins", username: "" }; var document = {}; var navigator = { userAgent: "Mozilla/5.0" }; var XMLHttpRequest = function(){}; XMLHttpRequest.prototype = {}; var globalThis = {}; var __yt_names = ["Object","Array","String","Number","Boolean","Function","Symbol","BigInt","Math","Date","RegExp","Error","TypeError","RangeError","SyntaxError","URIError","EvalError","ReferenceError","Map","Set","WeakMap","WeakSet","Promise","Proxy","Reflect","JSON","Intl","ArrayBuffer","SharedArrayBuffer","Atomics","DataView","Int8Array","Uint8Array","Uint8ClampedArray","Int16Array","Uint16Array","Int32Array","Uint32Array","Float32Array","Float64Array","BigInt64Array","BigUint64Array","encodeURI","encodeURIComponent","decodeURI","decodeURIComponent","escape","unescape","isNaN","isFinite","parseInt","parseFloat","NaN","Infinity","undefined","URL","URLSearchParams","TextEncoder","TextDecoder","console"]; for (var __i = 0; __i < __yt_names.length; __i++) { var __k = __yt_names[__i]; if (__k in __yt_real) { globalThis[__k] = __yt_real[__k]; } } var __yt_fns = ["setTimeout","clearTimeout","setInterval","clearInterval","atob","btoa","queueMicrotask","structuredClone"]; for (var __j = 0; __j < __yt_fns.length; __j++) { var __fk = __yt_fns[__j]; if (typeof __yt_real[__fk] === "function") { globalThis[__fk] = __yt_real[__fk].bind(__yt_real); } } globalThis["location"] = location; globalThis["document"] = document; globalThis["navigator"] = navigator; globalThis["XMLHttpRequest"] = XMLHttpRequest; globalThis.self = globalThis; globalThis.window = globalThis; globalThis.globalThis = globalThis; var window = globalThis; var self = globalThis;"#;

    let core = if let Some(start) = SOLVER_CORE.find("w=(0,v.parse)(`") {
        if let Some(rel_end) = SOLVER_CORE[start..].find("`).body;") {
            let end = start + rel_end + "`).body;".len();
            format!("{}w=(0,v.parse)('{SANDBOX_PREAMBLE}').body;{}", &SOLVER_CORE[..start], &SOLVER_CORE[end..])
        } else {
            SOLVER_CORE.to_owned()
        }
    } else if let (Some(start), Some(end)) = (SOLVER_CORE.find("const l=e.parse('"), SOLVER_CORE.find("').body;")) {
        format!("{}const l=e.parse('{SANDBOX_PREAMBLE}').body;{}", &SOLVER_CORE[..start], &SOLVER_CORE[end + "').body;".len()..])
    } else {
        SOLVER_CORE.to_owned()
    };
    let core = core
        .replace(
            "return Function(\"_result\",e)(r),r",
            "return Function(\"_result\",e).call({location:{hostname:\"www.youtube.com\",href:\"https://www.youtube.com/watch?v=yt-dlp-wins\"}},r),r",
        )
        .replace(
            "return Function(\"_result\",e)(n),n",
            "return Function(\"_result\",e).call({location:{hostname:\"www.youtube.com\",href:\"https://www.youtube.com/watch?v=yt-dlp-wins\"}},n),n",
        )
        .replace(
            "e.type===\"player\"&&e.output_preprocessed&&(t.preprocessed_player=r)",
            "e.type===\"player\"&&e.output_preprocessed&&(t.preprocessed_player=r,t.functions=n)",
        )
        .replace(
            "e.output_preprocessed&&(o.preprocessed_player=n)",
            "e.output_preprocessed&&(o.preprocessed_player=n,o.functions=t)",
        );
    format!("{SOLVER_LIB}\n{EJS_PRELUDE}\n{core}\n{EJS_UNWRAP}\n")
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) fn deno_cache_dir_for_script(script: &Path) -> PathBuf {
    let script_parent = script
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    script_parent.join("deno_cache")
}

pub(super) fn build_deno_command(deno: &Path, script: &Path) -> Command {
    let deno_dir = deno_cache_dir_for_script(script);
    let mut command = Command::new(deno);
    // No permission is granted: the script can only talk through its standard streams,
    // while DENO_DIR is strictly confined inside Seaow/<channel>/native/deno_cache.
    command
        .env("DENO_DIR", deno_dir)
        .env("NO_UPDATE_CHECK", "1")
        .env("DENO_NO_UPDATE_CHECK", "1")
        .args([
            "run",
            "--quiet",
            "--no-prompt",
            "--no-lock",
            "--no-config",
            "--no-remote",
            "--no-npm",
        ])
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn spawn_worker(deno: &Path, script: &Path) -> Result<Worker, String> {
    let text = solver_script();
    if std::fs::read_to_string(script).map_or(true, |old| old != text) {
        fs_secure::write_private_atomic(script, text.as_bytes()).map_err(|e| format!("solver script: {e}"))?;
    }
    let _ = fs_secure::ensure_private_dir(&deno_cache_dir_for_script(script));
    let mut command = build_deno_command(deno, script);
    let mut child = command.spawn().map_err(|e| format!("deno could not start: {e}"))?;
    let stdin = child.stdin.take().ok_or("deno has no input")?;
    let stdout = child.stdout.take().ok_or("deno has no output")?;
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    Ok(Worker { child, stdin, lines })
}

pub(super) struct Solver {
    script: PathBuf,
    worker: Mutex<Option<Worker>>,
}

impl Solver {
    pub(super) fn new(script: PathBuf) -> Self {
        Self { script, worker: Mutex::new(None) }
    }

    /// Sends one request and waits for its answer. A process that fails or stays silent is dropped.
    fn exchange(&self, deno: &Path, message: &Value) -> Result<Value, String> {
        let mut slot = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(spawn_worker(deno, &self.script)?);
        }
        let Some(worker) = slot.as_mut() else { return Err("no solver".into()) };
        let outcome = (|| -> Result<String, String> {
            writeln!(worker.stdin, "{message}").and_then(|()| worker.stdin.flush()).map_err(|e| format!("solver input: {e}"))?;
            worker.lines.recv_timeout(SOLVER_TIMEOUT).map_err(|_| "solver gave no answer".to_owned())
        })();
        match outcome {
            Ok(line) => serde_json::from_str(&line).map_err(|_| "solver answer unreadable".to_owned()),
            Err(e) => {
                *slot = None;
                Err(e)
            }
        }
    }

    pub(super) fn load(&self, deno: &Path, player: &str, code: &str) -> Result<(), String> {
        let answer = self.exchange(deno, &json!({"op": "load", "player": player, "code": code}))?;
        if answer["ok"] == true {
            Ok(())
        } else {
            Err(format!("player script not understood: {}", answer["error"].as_str().unwrap_or("?")))
        }
    }

    pub(super) fn solve(&self, deno: &Path, player: &str, sig: &[String], n: &[String]) -> Result<Value, String> {
        let answer = self.exchange(deno, &json!({"op": "solve", "player": player, "sig": sig, "n": n}))?;
        if answer["ok"] == true {
            Ok(answer)
        } else {
            Err(answer["error"].as_str().unwrap_or("solver failed").to_owned())
        }
    }
}

/// Preprocesses and caches `code` inside the pure-Rust in-process `boa_engine` solver.
pub(super) fn inprocess_load(
    inprocess: &JsChallengeSolver,
    player: &str,
    code: &str,
) -> Result<(), String> {
    inprocess.load_player(player, code).map_err(|e| e.to_string())
}

/// Solves `(signature, n)` in-process via `boa_engine`, transparently reloading `code` if the
/// player cache was cleared or evicted.
pub(super) fn inprocess_solve_pair(
    inprocess: &JsChallengeSolver,
    player: &str,
    code: &str,
    signature: Option<&str>,
    n: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
    match inprocess.solve_pair(player, signature, n) {
        Ok(pair) => Ok(pair),
        Err(SolverError::UnknownPlayer(_)) => {
            inprocess.load_player(player, code).map_err(|e| e.to_string())?;
            inprocess
                .solve_pair(player, signature, n)
                .map_err(|e| e.to_string())
        }
        Err(err) => Err(err.to_string()),
    }
}

fn extract_solved_pair(
    answer: &Value,
    signature: &Option<String>,
    n: &Option<String>,
) -> Result<(Option<String>, Option<String>), String> {
    let pick = |kind: &str, input: &Option<String>| {
        input
            .as_ref()
            .and_then(|i| answer.get(kind)?.get(i.as_str())?.as_str().map(str::to_owned))
    };
    let (sig, n_out) = (pick("sig", signature), pick("n", n));
    if signature.is_some() && sig.is_none() || n.is_some() && n_out.is_none() {
        return Err("challenge not solved".into());
    }
    Ok((sig, n_out))
}

/// Loads a player script preferring the in-app WebWorker solver when `has_app` is true
/// (spawning zero external `deno.exe` processes), falling back to confined `deno_load` only in
/// headless contexts or if the in-app WebWorker fails.
pub(super) async fn load_with_priority<WL, WF, DL, DF>(
    has_app: bool,
    has_deno: bool,
    web_load: WL,
    deno_load: DL,
) -> Result<(), String>
where
    WL: FnOnce() -> WF,
    WF: std::future::Future<Output = Result<(), String>>,
    DL: FnOnce() -> DF,
    DF: std::future::Future<Output = Result<(), String>>,
{
    if has_app {
        match web_load().await {
            Ok(()) => return Ok(()),
            Err(web_err) if !has_deno => return Err(web_err),
            Err(web_err) => {
                log::warn!("in-app web solver load failed ({web_err}); falling back to confined deno");
            }
        }
    }
    if has_deno {
        deno_load().await
    } else {
        Err("no JavaScript runtime".to_owned())
    }
}

/// Solves `sig` and `n` challenges preferring the in-app WebWorker solver when `has_app` is true
/// (including one automatic player reload on `"unknown player"`), falling back to confined `deno`
/// only in headless contexts or if the in-app WebWorker fails.
#[allow(clippy::too_many_arguments)]
pub(super) async fn solve_with_priority<WS, WSF, WL, WLF, DS, DSF, DL, DLF>(
    has_app: bool,
    has_deno: bool,
    signature: &Option<String>,
    n: &Option<String>,
    mut web_solve: WS,
    web_load: WL,
    mut deno_solve: DS,
    deno_load: DL,
) -> Result<(Option<String>, Option<String>), String>
where
    WS: FnMut() -> WSF,
    WSF: std::future::Future<Output = Result<Value, String>>,
    WL: FnOnce() -> WLF,
    WLF: std::future::Future<Output = Result<(), String>>,
    DS: FnMut() -> DSF,
    DSF: std::future::Future<Output = Result<Value, String>>,
    DL: FnOnce() -> DLF,
    DLF: std::future::Future<Output = Result<(), String>>,
{
    if has_app {
        let mut web_load = Some(web_load);
        let mut last_web_err = None;
        for attempt in 0..2 {
            match web_solve().await {
                Ok(answer) => match extract_solved_pair(&answer, signature, n) {
                    Ok(solved) => return Ok(solved),
                    Err(err) => {
                        last_web_err = Some(err);
                        break;
                    }
                },
                Err(err) if attempt == 0 && err == "unknown player" => {
                    if let Some(loader) = web_load.take() {
                        if let Err(load_err) = loader().await {
                            last_web_err = Some(load_err);
                            break;
                        }
                    }
                }
                Err(err) => {
                    last_web_err = Some(err);
                    break;
                }
            }
        }
        let err = last_web_err.unwrap_or_else(|| "challenge not solved".into());
        if !has_deno {
            return Err(err);
        }
        log::warn!("in-app web solver failed ({err}); falling back to confined deno");
    }
    if !has_deno {
        return Err("no JavaScript runtime".to_owned());
    }
    let mut deno_load = Some(deno_load);
    for attempt in 0..2 {
        match deno_solve().await {
            Ok(answer) => return extract_solved_pair(&answer, signature, n),
            Err(err) if attempt == 0 && err == "unknown player" => {
                if let Some(loader) = deno_load.take() {
                    loader().await?;
                }
            }
            Err(err) => return Err(err),
        }
    }
    Err("challenge not solved".into())
}
