//! Isolated `boa_engine::Context` realms for YouTube player AST preprocessing and sandboxed
//! `sig` / `n` challenge evaluation.
//!
//! Owns the Boa virtual machine lifecycles backing [`super::JsChallengeSolver`] and enforces:
//! - Strict realm separation: AST extraction (`jsc` / `meriyah` / `astring`) runs in a transient
//!   preprocessor context, while challenge execution runs inside a fresh per-player [`PlayerSandbox`]
//!   containing zero extractor or host globals.
//! - Bounded execution: loop iteration, call recursion, and VM stack limits prevent infinite-loop
//!   or stack-exhaustion denial of service from malformed player scripts.

use std::{collections::HashMap, sync::OnceLock};

use boa_engine::{js_string, object::builtins::JsArray, Context, JsObject, JsValue, Source};

use super::{
    bundle::{web_solver_bundle, BOA_SANDBOX_BOOTSTRAP},
    js_solver::{SolvedChallenges, SolverError},
};

const PREPROCESSOR_LOOP_LIMIT: u64 = 100_000_000;
const PREPROCESSOR_RECURSION_LIMIT: usize = 4_096;
const PREPROCESSOR_STACK_LIMIT: usize = 65_536;

const SANDBOX_LOOP_LIMIT: u64 = 2_000_000;
const SANDBOX_RECURSION_LIMIT: usize = 1_024;
const SANDBOX_STACK_LIMIT: usize = 16_384;

const ERROR_REASON_MAX_CHARS: usize = 300;

static SOLVER_BUNDLE: OnceLock<String> = OnceLock::new();

fn cached_solver_bundle() -> &'static str {
    SOLVER_BUNDLE.get_or_init(web_solver_bundle)
}

pub(super) struct PlayerSandbox {
    ctx: Context,
    sig_fn: Option<JsObject>,
    n_fn: Option<JsObject>,
}

pub(super) fn sanitize_js_error(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_space = true;
    for ch in raw.chars() {
        let normalized = if ch.is_control() || ch.is_whitespace() { ' ' } else { ch };
        if normalized == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(normalized);
            prev_space = false;
        }
        if out.chars().count() >= ERROR_REASON_MAX_CHARS {
            break;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "unknown JavaScript error".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(super) fn detect_extracted_generators(preprocessed_js: &str) -> (bool, bool) {
    let check_kind = |marker: &str| -> bool {
        let Some(pos) = preprocessed_js.find(marker) else {
            return false;
        };
        let tail = &preprocessed_js[pos + marker.len()..];
        let Some(loop_pos) = tail.find("for (const _generator of [") else {
            return true;
        };
        let after_bracket = &tail[loop_pos + "for (const _generator of [".len()..];
        !after_bracket.trim_start().starts_with(']')
    };
    (check_kind("_result.sig ="), check_kind("_result.n ="))
}

pub(super) fn preprocess_player_script(player_js: &str) -> Result<String, SolverError> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(PREPROCESSOR_LOOP_LIMIT);
    ctx.runtime_limits_mut().set_recursion_limit(PREPROCESSOR_RECURSION_LIMIT);
    ctx.runtime_limits_mut().set_stack_size_limit(PREPROCESSOR_STACK_LIMIT);

    ctx.eval(Source::from_bytes(BOA_SANDBOX_BOOTSTRAP.as_bytes()))
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    ctx.eval(Source::from_bytes(cached_solver_bundle().as_bytes()))
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;

    let jsc_val = ctx
        .global_object()
        .get(js_string!("jsc"), &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    let Some(jsc_fn) = jsc_val.as_callable() else {
        return Err(SolverError::InvalidPlayerScript(
            "embedded jsc extractor entrypoint missing".into(),
        ));
    };

    let req = JsObject::with_object_proto(ctx.intrinsics());
    req.set(js_string!("type"), js_string!("player"), true, &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    req.set(js_string!("player"), js_string!(player_js), true, &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    let empty_requests = JsArray::from_iter([], &mut ctx);
    req.set(js_string!("requests"), empty_requests, true, &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    req.set(js_string!("output_preprocessed"), true, true, &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;

    let out = jsc_fn
        .call(&JsValue::undefined(), &[req.into()], &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    let Some(out_obj) = out.as_object() else {
        return Err(SolverError::InvalidPlayerScript(
            "extractor returned non-object response".into(),
        ));
    };

    let pre_val = out_obj
        .get(js_string!("preprocessed_player"), &mut ctx)
        .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
    let Some(pre_str) = pre_val.as_string() else {
        return Err(SolverError::InvalidPlayerScript(
            "extractor omitted preprocessed_player script".into(),
        ));
    };

    let preprocessed = pre_str.to_std_string().map_err(|_| {
        SolverError::InvalidPlayerScript("preprocessed script contained invalid UTF-16".into())
    })?;
    if preprocessed.trim().is_empty() {
        return Err(SolverError::InvalidPlayerScript("preprocessed script was empty".into()));
    }
    Ok(preprocessed)
}

impl PlayerSandbox {
    pub(super) fn from_preprocessed(preprocessed_js: &str) -> Result<Self, SolverError> {
        const INSTANTIATE_RUNNER: &str = r#"(function (code) {
          var fns = { n: null, sig: null };
          Function("_result", code).call({ location: globalThis.location }, fns);
          return fns;
        })"#;

        let mut ctx = Context::default();
        ctx.runtime_limits_mut().set_loop_iteration_limit(SANDBOX_LOOP_LIMIT);
        ctx.runtime_limits_mut().set_recursion_limit(SANDBOX_RECURSION_LIMIT);
        ctx.runtime_limits_mut().set_stack_size_limit(SANDBOX_STACK_LIMIT);

        ctx.eval(Source::from_bytes(BOA_SANDBOX_BOOTSTRAP.as_bytes()))
            .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;

        let runner_val = ctx
            .eval(Source::from_bytes(INSTANTIATE_RUNNER.as_bytes()))
            .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
        let Some(runner_fn) = runner_val.as_callable() else {
            return Err(SolverError::InvalidPlayerScript(
                "sandbox function loader was not callable".into(),
            ));
        };

        let fns_val = runner_fn
            .call(&JsValue::undefined(), &[JsValue::from(js_string!(preprocessed_js))], &mut ctx)
            .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?;
        let Some(fns_obj) = fns_val.as_object() else {
            return Err(SolverError::InvalidPlayerScript(
                "sandbox function loader returned non-object".into(),
            ));
        };

        let sig_fn = fns_obj
            .get(js_string!("sig"), &mut ctx)
            .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?
            .as_callable();
        let n_fn = fns_obj
            .get(js_string!("n"), &mut ctx)
            .map_err(|e| SolverError::InvalidPlayerScript(sanitize_js_error(&e.to_string())))?
            .as_callable();

        Ok(Self { ctx, sig_fn, n_fn })
    }

    pub(super) const fn has_sig(&self) -> bool {
        self.sig_fn.is_some()
    }

    pub(super) const fn has_n(&self) -> bool {
        self.n_fn.is_some()
    }

    pub(super) fn solve_batches(
        &mut self,
        player_id: &str,
        sig: &[String],
        n: &[String],
    ) -> Result<SolvedChallenges, SolverError> {
        let mut out = SolvedChallenges {
            sig: HashMap::with_capacity(sig.len()),
            n: HashMap::with_capacity(n.len()),
        };

        if !sig.is_empty() {
            let sig_fn = self
                .sig_fn
                .clone()
                .ok_or_else(|| SolverError::MissingChallengeFunction {
                    player_id: player_id.to_owned(),
                    kind: "sig",
                })?;
            for token in sig {
                if !out.sig.contains_key(token) {
                    let solved = eval_single_challenge(&mut self.ctx, &sig_fn, "sig", token)?;
                    out.sig.insert(token.clone(), solved);
                }
            }
        }

        if !n.is_empty() {
            let n_fn = self
                .n_fn
                .clone()
                .ok_or_else(|| SolverError::MissingChallengeFunction {
                    player_id: player_id.to_owned(),
                    kind: "n",
                })?;
            for token in n {
                if !out.n.contains_key(token) {
                    let solved = eval_single_challenge(&mut self.ctx, &n_fn, "n", token)?;
                    out.n.insert(token.clone(), solved);
                }
            }
        }

        Ok(out)
    }
}

fn eval_single_challenge(
    ctx: &mut Context,
    func: &JsObject,
    kind: &'static str,
    challenge: &str,
) -> Result<String, SolverError> {
    let val = func
        .call(&JsValue::undefined(), &[JsValue::from(js_string!(challenge))], ctx)
        .map_err(|e| SolverError::ExecutionFailed {
            kind,
            reason: sanitize_js_error(&e.to_string()),
        })?;
    let Some(js_str) = val.as_string() else {
        return Err(SolverError::ExecutionFailed {
            kind,
            reason: "challenge function did not return a string".into(),
        });
    };
    js_str.to_std_string().map_err(|_| SolverError::ExecutionFailed {
        kind,
        reason: "challenge output contained invalid UTF-16".into(),
    })
}
