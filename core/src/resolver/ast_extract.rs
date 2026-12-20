//! Native Rust `oxc_parser` AST extractor and zero-codegen script assembler for YouTube players.
//!
//! Direct Rust port of YouTube's outer IIFE unwrapper (`H`), prototype helper detector (`z`),
//! obfuscated string table scanner (`S`), and consensus generator wrapper (`m`, `A`, `J`),
//! paired with [`super::ast_match`] (`T`/`V`/`q`/`X`/`B`/`U`) and [`super::tree_shake`] to slice
//! minimal verbatim JavaScript bytes directly from `player_js` without JS codegen.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, BindingPattern, Expression,
    FormalParameters, Statement,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};

use super::{
    ast_match::{match_solver_stmt, MatchedSolver},
    js_solver::SolverError,
    tree_shake::shake_dependencies,
};

/// Extracted executable script ready for QuickJS-NG sandbox instantiation.
#[derive(Debug, Clone)]
pub(super) struct ExtractedPlayer {
    /// Scope-aware tree-shaken script sliced verbatim from original `player_js`.
    pub shaken_js: String,
    /// Original `player_js` retained only when `shaken_js` pruned statements, used to lazily
    /// assemble the full raw `H`-filtered fallback script if dynamic `g[expr]` access fails.
    pub fallback_source: Option<String>,
    /// True if at least one `sig` generator was extracted.
    pub has_sig: bool,
    /// True if at least one `n` generator was extracted.
    pub has_n: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CalleeKey {
    Ident(String),
    Member(Box<CalleeKey>, Box<CalleeKey>),
}

enum IifeWrapper {
    SingleCall {
        params_src: String,
        call_suffix_src: String,
    },
    TwoStmt {
        preamble_stmt: String,
        params_src: String,
        args_src: String,
    },
}

/// Parses `player_js` with `oxc_parser`, extracts YouTube challenge functions, and builds the
/// minimal scope-aware tree-shaken script (retaining `player_js` for lazy raw `H`-filtered
/// fallback only when statements were pruned).
pub(super) fn extract_player_scripts(player_js: &str) -> Result<ExtractedPlayer, SolverError> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, player_js, SourceType::default()).parse();
    if parsed.fatal_error || !parsed.diagnostics.is_empty() {
        let msg = parsed
            .diagnostics
            .first()
            .map(ToString::to_string)
            .unwrap_or_else(|| "syntax error while parsing player script".to_owned());
        return Err(SolverError::InvalidPlayerScript(msg));
    }

    let (wrapper, outer_param, raw_stmts) = unwrap_outer_iife(player_js, &parsed.program.body)?;
    let proto_helpers = find_proto_helpers(raw_stmts);
    let filtered_stmts: Vec<&Statement<'_>> = raw_stmts
        .iter()
        .filter(|stmt| keep_statement(stmt, &proto_helpers))
        .collect();

    let xor_table = find_lookup_table_xor(&filtered_stmts);
    let mut matches = Vec::new();
    let mut seed_indices = Vec::new();
    for (idx, stmt) in filtered_stmts.iter().enumerate() {
        let found = match_solver_stmt(player_js, stmt, xor_table, &filtered_stmts);
        if !found.is_empty() {
            seed_indices.push(idx);
            matches.extend(found);
        }
    }

    if matches.is_empty() {
        return Err(SolverError::InvalidPlayerScript(
            "no challenge solver function found in player script".into(),
        ));
    }

    let exports_js = build_exports_tail(&matches);
    let plan = shake_dependencies(&filtered_stmts, outer_param, &seed_indices);

    let shaken_js = assemble_script(
        player_js,
        &wrapper,
        &plan.hoisted_vars,
        plan.kept_indices.iter().map(|&idx| filtered_stmts[idx]),
        &exports_js,
        256 * 1024,
    );

    let fallback_source = (plan.kept_indices.len() < filtered_stmts.len())
        .then(|| player_js.to_owned());

    Ok(ExtractedPlayer {
        shaken_js,
        fallback_source,
        has_sig: true,
        has_n: true,
    })
}

/// Lazily assembles the complete raw `H`-filtered fallback script from `player_js`.
pub(super) fn extract_raw_fallback_script(player_js: &str) -> Result<String, SolverError> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, player_js, SourceType::default()).parse();
    if parsed.fatal_error || !parsed.diagnostics.is_empty() {
        return Err(SolverError::InvalidPlayerScript(
            "syntax error while building fallback script".into(),
        ));
    }
    let (wrapper, _, raw_stmts) = unwrap_outer_iife(player_js, &parsed.program.body)?;
    let proto_helpers = find_proto_helpers(raw_stmts);
    let filtered_stmts: Vec<&Statement<'_>> = raw_stmts
        .iter()
        .filter(|stmt| keep_statement(stmt, &proto_helpers))
        .collect();
    let xor_table = find_lookup_table_xor(&filtered_stmts);
    let mut matches = Vec::new();
    for stmt in &filtered_stmts {
        matches.extend(match_solver_stmt(player_js, stmt, xor_table, &filtered_stmts));
    }
    if matches.is_empty() {
        return Err(SolverError::InvalidPlayerScript(
            "no challenge solver function found in player script".into(),
        ));
    }
    let exports_js = build_exports_tail(&matches);
    Ok(assemble_script(
        player_js,
        &wrapper,
        &[],
        filtered_stmts.iter().copied(),
        &exports_js,
        player_js.len() + exports_js.len() + 256,
    ))
}

/// Port of `H` outer IIFE unwrapper: accepts 1-stmt `(function(g){...}).call(...)` or 2-stmt
/// `var _yt_player={};(function(g){var window=this;...})(_yt_player);`.
fn unwrap_outer_iife<'a>(
    src: &str,
    body: &'a [Statement<'a>],
) -> Result<(IifeWrapper, Option<&'a str>, &'a [Statement<'a>]), SolverError> {
    match body.len() {
        1 => {
            let Statement::ExpressionStatement(es) = &body[0] else {
                return Err(unexpected_structure());
            };
            let Expression::CallExpression(call) = es.expression.without_parentheses() else {
                return Err(unexpected_structure());
            };
            let (func, suffix) = match call.callee.without_parentheses() {
                Expression::StaticMemberExpression(m) => {
                    let Expression::FunctionExpression(f) = m.object.without_parentheses() else {
                        return Err(unexpected_structure());
                    };
                    let args = format_call_args(src, &call.arguments);
                    (f.as_ref(), format!(".{}({args})", m.property.name.as_str()))
                }
                Expression::ComputedMemberExpression(m) => {
                    let Expression::FunctionExpression(f) = m.object.without_parentheses() else {
                        return Err(unexpected_structure());
                    };
                    let prop = slice_span(src, m.expression.span());
                    let args = format_call_args(src, &call.arguments);
                    (f.as_ref(), format!("[{prop}]({args})"))
                }
                _ => return Err(unexpected_structure()),
            };
            let fn_body = func.body.as_deref().ok_or_else(unexpected_structure)?;
            let outer_param = first_param_ident(&func.params);
            let params_src = format_formal_params(src, &func.params);
            Ok((
                IifeWrapper::SingleCall {
                    params_src,
                    call_suffix_src: suffix,
                },
                outer_param,
                &fn_body.statements,
            ))
        }
        2 => {
            let Statement::ExpressionStatement(es) = &body[1] else {
                return Err(unexpected_structure());
            };
            let Expression::CallExpression(call) = es.expression.without_parentheses() else {
                return Err(unexpected_structure());
            };
            let Expression::FunctionExpression(func) = call.callee.without_parentheses() else {
                return Err(unexpected_structure());
            };
            let fn_body = func.body.as_deref().ok_or_else(unexpected_structure)?;
            let outer_param = first_param_ident(&func.params);
            let params_src = format_formal_params(src, &func.params);
            let args_src = format_call_args(src, &call.arguments);
            let preamble_stmt = ensure_terminated(slice_span(src, body[0].span()), &body[0]);

            // Match `yt-dlp/ejs`'s `t.body.splice(0, 1)`: when directives (like `"use strict"`)
            // lead the IIFE body, dropping item 0 drops the directive; otherwise item 0 is
            // `statements[0]` (e.g. `var window = this;`) and is skipped.
            let stmts: &'a [Statement<'a>] = if fn_body.directives.is_empty() {
                fn_body.statements.get(1..).unwrap_or(&[])
            } else {
                &fn_body.statements
            };

            Ok((
                IifeWrapper::TwoStmt {
                    preamble_stmt,
                    params_src,
                    args_src,
                },
                outer_param,
                stmts,
            ))
        }
        _ => Err(unexpected_structure()),
    }
}

fn unexpected_structure() -> SolverError {
    SolverError::InvalidPlayerScript("unexpected player script structure".into())
}

fn first_param_ident<'a>(params: &'a FormalParameters<'a>) -> Option<&'a str> {
    params.items.first().and_then(|p| match &p.pattern {
        BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
        _ => None,
    })
}

fn format_formal_params(src: &str, params: &FormalParameters<'_>) -> String {
    let mut parts: Vec<&str> = params.items.iter().map(|p| slice_span(src, p.span)).collect();
    if let Some(rest) = &params.rest {
        parts.push(slice_span(src, rest.span));
    }
    parts.join(", ")
}

fn format_call_args(src: &str, args: &[Argument<'_>]) -> String {
    args.iter()
        .map(|a| slice_span(src, a.span()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Port of `z`: collects callee keys of top-level functions assigning `<x>.prototype = ...`.
fn find_proto_helpers(stmts: &[Statement<'_>]) -> Vec<CalleeKey> {
    let mut helpers = Vec::new();
    for stmt in stmts {
        let Statement::ExpressionStatement(es) = stmt else {
            continue;
        };
        let Expression::AssignmentExpression(ae) = es.expression.without_parentheses() else {
            continue;
        };
        let Expression::FunctionExpression(func) = ae.right.without_parentheses() else {
            continue;
        };
        let Some(key) = assignment_target_to_key(&ae.left) else {
            continue;
        };
        let Some(body) = &func.body else {
            continue;
        };
        let assigns_proto = body.statements.iter().any(|inner| {
            let Statement::ExpressionStatement(inner_es) = inner else {
                return false;
            };
            let Expression::AssignmentExpression(inner_ae) =
                inner_es.expression.without_parentheses()
            else {
                return false;
            };
            matches!(
                &inner_ae.left,
                AssignmentTarget::StaticMemberExpression(m)
                    if m.property.name.as_str() == "prototype"
            )
        });
        if assigns_proto {
            helpers.push(key);
        }
    }
    helpers
}

/// Port of `H`'s statement filter predicate.
fn keep_statement(stmt: &Statement<'_>, proto_helpers: &[CalleeKey]) -> bool {
    let Statement::ExpressionStatement(es) = stmt else {
        return true;
    };
    match es.expression.without_parentheses() {
        Expression::CallExpression(call) => expr_to_key(&call.callee)
            .is_some_and(|key| proto_helpers.iter().any(|helper| helper == &key)),
        Expression::AssignmentExpression(_)
        | Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::BigIntLiteral(_) => true,
        _ => false,
    }
}

fn assignment_target_to_key(target: &AssignmentTarget<'_>) -> Option<CalleeKey> {
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(id) => {
            Some(CalleeKey::Ident(id.name.as_str().to_owned()))
        }
        AssignmentTarget::StaticMemberExpression(m) => Some(CalleeKey::Member(
            Box::new(expr_to_key(&m.object)?),
            Box::new(CalleeKey::Ident(m.property.name.as_str().to_owned())),
        )),
        AssignmentTarget::ComputedMemberExpression(m) => Some(CalleeKey::Member(
            Box::new(expr_to_key(&m.object)?),
            Box::new(expr_to_key(&m.expression)?),
        )),
        _ => None,
    }
}

fn expr_to_key(expr: &Expression<'_>) -> Option<CalleeKey> {
    match expr.without_parentheses() {
        Expression::Identifier(id) => Some(CalleeKey::Ident(id.name.as_str().to_owned())),
        Expression::StaticMemberExpression(m) => {
            if matches!(m.object.without_parentheses(), Expression::Super(_)) {
                return None;
            }
            Some(CalleeKey::Member(
                Box::new(expr_to_key(&m.object)?),
                Box::new(CalleeKey::Ident(m.property.name.as_str().to_owned())),
            ))
        }
        Expression::ComputedMemberExpression(m) => {
            if matches!(m.object.without_parentheses(), Expression::Super(_)) {
                return None;
            }
            Some(CalleeKey::Member(
                Box::new(expr_to_key(&m.object)?),
                Box::new(expr_to_key(&m.expression)?),
            ))
        }
        _ => None,
    }
}

/// Port of `S`: scans first 30 filtered statements for a string lookup table containing `"set"`,
/// `"alr"`, and `"yes"`, returning `[i_set, i_set ^ i_alr, i_alr ^ i_yes]`.
fn find_lookup_table_xor(stmts: &[&Statement<'_>]) -> Option<[i32; 3]> {
    for stmt in stmts.iter().take(30) {
        let inits: Vec<&Expression<'_>> = match *stmt {
            Statement::VariableDeclaration(vd) => {
                vd.declarations.iter().filter_map(|d| d.init.as_ref()).collect()
            }
            Statement::ExpressionStatement(es) => {
                if let Expression::AssignmentExpression(ae) = es.expression.without_parentheses() {
                    vec![&ae.right]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };

        for expr in inits {
            let values: Option<Vec<&str>> = match expr.without_parentheses() {
                Expression::ArrayExpression(arr) if arr.elements.len() > 500 => Some(
                    arr.elements
                        .iter()
                        .map(|el| match el {
                            ArrayExpressionElement::StringLiteral(s) => {
                                s.value.as_str().unwrap_or("")
                            }
                            _ => "",
                        })
                        .collect(),
                ),
                Expression::CallExpression(call) if call.arguments.len() == 1 => {
                    extract_split_table(call)
                }
                _ => None,
            };

            if let Some(table) = values {
                let i_set = table.iter().position(|&s| s == "set");
                let i_alr = table.iter().position(|&s| s == "alr");
                let i_yes = table.iter().position(|&s| s == "yes");
                if let (Some(t), Some(s), Some(i)) = (i_set, i_alr, i_yes) {
                    let (t, s, i) = (t as i32, s as i32, i as i32);
                    return Some([t, t ^ s, s ^ i]);
                }
            }
        }
    }
    None
}

fn extract_split_table<'a>(call: &'a oxc_ast::ast::CallExpression<'a>) -> Option<Vec<&'a str>> {
    let Expression::StaticMemberExpression(m) = call.callee.without_parentheses() else {
        return None;
    };
    if m.property.name.as_str() != "split" {
        return None;
    }
    let Expression::StringLiteral(haystack) = m.object.without_parentheses() else {
        return None;
    };
    let Some(Expression::StringLiteral(delim)) = call.arguments[0]
        .as_expression()
        .map(Expression::without_parentheses)
    else {
        return None;
    };
    let haystack_str = haystack.value.as_str()?;
    let delim_str = delim.value.as_str()?;
    Some(haystack_str.split(delim_str).collect())
}

/// Port of `m` + `A` + `J`: builds `_result.n` and `_result.sig` consensus wrappers.
fn build_exports_tail(matches: &[MatchedSolver]) -> String {
    let build_list = |field: &str| -> String {
        matches
            .iter()
            .map(|m| {
                let prefix = if m.prefix_args.is_empty() {
                    String::new()
                } else {
                    let joined = m
                        .prefix_args
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{joined}, ")
                };
                let pre = m
                    .pre_stmt
                    .as_deref()
                    .map(|s| format!("{s};\n  "))
                    .unwrap_or_default();
                format!(
                    r#"({field}) => (({{sig, n}}) => {{
  {pre}const url = ({target})({prefix}"https://youtube.com/watch?v=yt-dlp-wins", "s", sig ? encodeURIComponent(sig) : undefined);
  url.set("n", n);
  const proto = Object.getPrototypeOf(url);
  const keys = Object.keys(proto).concat(Object.getOwnPropertyNames(proto));
  for (const key of keys) {{
    if (!["constructor", "set", "get", "clone"].includes(key)) {{
      url[key]();
      break;
    }}
  }}
  const s = url.get("s");
  return {{
    sig: s ? decodeURIComponent(s) : null,
    n: url.get("n") ?? null,
  }};
}})({{{field}}}).{field}"#,
                    target = m.target_src,
                )
            })
            .collect::<Vec<_>>()
            .join(",\n")
    };

    let wrap_consensus = |field: &str, gens: &str| -> String {
        format!(
            r#"_result.{field} = (_input) => {{
  const _results = new Set();
  const errors = [];
  for (const _generator of [{gens}]) {{
    try {{
      _results.add(_generator(_input));
    }} catch (e) {{
      errors.push(e);
    }}
  }}
  if (!_results.size) {{
    throw `no solutions: ${{errors.join(", ")}}`;
  }}
  if (_results.size !== 1) {{
    throw `invalid solutions: ${{[..._results].map(x => JSON.stringify(x)).join(", ")}}`;
  }}
  return _results.values().next().value;
}};"#
        )
    };

    format!(
        "{}\n{}",
        wrap_consensus("n", &build_list("n")),
        wrap_consensus("sig", &build_list("sig"))
    )
}

fn assemble_script<'a>(
    src: &str,
    wrapper: &IifeWrapper,
    hoisted_vars: &[String],
    stmts: impl Iterator<Item = &'a Statement<'a>>,
    exports_js: &str,
    initial_capacity: usize,
) -> String {
    let mut out = String::with_capacity(initial_capacity);
    match wrapper {
        IifeWrapper::SingleCall { params_src, .. } => {
            out.push_str("(function(");
            out.push_str(params_src);
            out.push_str("){\n");
        }
        IifeWrapper::TwoStmt {
            preamble_stmt,
            params_src,
            ..
        } => {
            out.push_str(preamble_stmt);
            out.push_str("\n(function(");
            out.push_str(params_src);
            out.push_str("){\n");
        }
    }

    if !hoisted_vars.is_empty() {
        out.push_str("var ");
        out.push_str(&hoisted_vars.join(","));
        out.push_str(";\n");
    }

    for stmt in stmts {
        let raw = slice_span(src, stmt.span());
        if raw.trim().is_empty() {
            continue;
        }
        out.push_str(raw);
        if needs_semicolon(stmt, raw) {
            out.push(';');
        }
        out.push('\n');
    }

    out.push_str(exports_js);
    out.push('\n');

    match wrapper {
        IifeWrapper::SingleCall {
            call_suffix_src, ..
        } => {
            out.push_str("})");
            out.push_str(call_suffix_src);
            out.push(';');
        }
        IifeWrapper::TwoStmt { args_src, .. } => {
            out.push_str("})(");
            out.push_str(args_src);
            out.push_str(");");
        }
    }
    out
}

fn ensure_terminated(slice: &str, stmt: &Statement<'_>) -> String {
    if needs_semicolon(stmt, slice) {
        format!("{slice};")
    } else {
        slice.to_owned()
    }
}

fn needs_semicolon(stmt: &Statement<'_>, raw: &str) -> bool {
    matches!(
        stmt,
        Statement::ExpressionStatement(_) | Statement::VariableDeclaration(_)
    ) && !raw.trim_end().ends_with(';')
}

fn slice_span(src: &str, span: Span) -> &str {
    src.get(span.start as usize..span.end as usize).unwrap_or("")
}
