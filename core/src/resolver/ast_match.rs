//! AST pattern matchers for YouTube challenge solver functions (`T`, `V`, `q`, `X`, `B`, `U`).
//!
//! Matches non-async solver declarations/assignments via either:
//! - Direct `.set("alr", "yes")` calls inside the candidate function body, or
//! - Obfuscated `new X(a, true/!0)` (`q`) + XOR lookup-table call (`X`), recovering call-site
//!   numeric arguments (`B`) or first-5-statement pre-assignment (`U`).

use oxc_ast::ast::{
    Argument, AssignmentOperator, AssignmentTarget, BinaryOperator, BindingPattern,
    CallExpression, Expression, NewExpression, Statement, UnaryOperator,
};
use oxc_ast_visit::{walk_js, VisitJs};
use oxc_span::{GetSpan, Span};

/// Matched challenge solver function with optional call-site prefix args (`B`) or pre-assignment (`U`).
#[derive(Debug)]
pub(super) struct MatchedSolver {
    pub target_src: String,
    pub prefix_args: Vec<i64>,
    pub pre_stmt: Option<String>,
}

/// Port of `T`: inspects candidate non-async functions declared or assigned by `stmt`.
pub(super) fn match_solver_stmt<'a>(
    src: &str,
    stmt: &'a Statement<'a>,
    xor_table: Option<[i32; 3]>,
    all_stmts: &[&'a Statement<'a>],
) -> Vec<MatchedSolver> {
    let mut candidates: Vec<(String, Option<&'a str>, &'a [Statement<'a>])> = Vec::new();
    match stmt {
        Statement::FunctionDeclaration(func) if !func.r#async => {
            if let (Some(id), Some(body)) = (&func.id, &func.body) {
                let name = id.name.as_str();
                candidates.push((name.to_owned(), Some(name), &body.statements));
            }
        }
        Statement::ExpressionStatement(es) => {
            if let Expression::AssignmentExpression(ae) = es.expression.without_parentheses() {
                if ae.operator == AssignmentOperator::Assign {
                    if let Expression::FunctionExpression(func) = ae.right.without_parentheses() {
                        if !func.r#async {
                            if let Some(body) = &func.body {
                                let valid_lhs = matches!(
                                    ae.left,
                                    AssignmentTarget::AssignmentTargetIdentifier(_)
                                        | AssignmentTarget::StaticMemberExpression(_)
                                        | AssignmentTarget::ComputedMemberExpression(_)
                                );
                                if valid_lhs {
                                    let target_src = slice_span(src, ae.left.span()).to_owned();
                                    let callee_name = match &ae.left {
                                        AssignmentTarget::AssignmentTargetIdentifier(id) => {
                                            Some(id.name.as_str())
                                        }
                                        AssignmentTarget::StaticMemberExpression(m) => {
                                            Some(m.property.name.as_str())
                                        }
                                        _ => None,
                                    };
                                    candidates.push((target_src, callee_name, &body.statements));
                                }
                            }
                        }
                    }
                }
            }
        }
        Statement::VariableDeclaration(vd) => {
            for decl in &vd.declarations {
                if let (BindingPattern::BindingIdentifier(id), Some(init)) =
                    (&decl.id, decl.init.as_ref())
                {
                    if let Expression::FunctionExpression(func) = init.without_parentheses() {
                        if !func.r#async {
                            if let Some(body) = &func.body {
                                let name = id.name.as_str();
                                candidates.push((name.to_owned(), Some(name), &body.statements));
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    let mut out = Vec::new();
    for (target_src, callee_name, fn_stmts) in candidates {
        if has_direct_alr_yes_call(fn_stmts) {
            out.push(MatchedSolver {
                target_src,
                prefix_args: Vec::new(),
                pre_stmt: None,
            });
            continue;
        }
        if let Some(xor) = xor_table {
            if let Some(matched) =
                match_obfuscated_solver(src, &target_src, callee_name, fn_stmts, xor, all_stmts)
            {
                out.push(matched);
            }
        }
    }
    out
}

/// Direct matcher `_`: top-level `ident.<prop>("alr", "yes")` call inside the candidate function.
fn has_direct_alr_yes_call(fn_stmts: &[Statement<'_>]) -> bool {
    for stmt in fn_stmts {
        let Statement::ExpressionStatement(es) = stmt else {
            continue;
        };
        let Expression::CallExpression(call) = es.expression.without_parentheses() else {
            continue;
        };
        if call.optional || call.arguments.len() != 2 {
            continue;
        }
        let callee_ok = match call.callee.without_parentheses() {
            Expression::StaticMemberExpression(m) => {
                !m.optional && matches!(m.object.without_parentheses(), Expression::Identifier(_))
            }
            Expression::ComputedMemberExpression(m) => {
                !m.optional && matches!(m.object.without_parentheses(), Expression::Identifier(_))
            }
            _ => false,
        };
        if !callee_ok {
            continue;
        }
        let arg0_ok = matches!(
            call.arguments[0].as_expression().map(Expression::without_parentheses),
            Some(Expression::StringLiteral(s)) if s.value.as_str() == Some("alr")
        );
        let arg1_ok = matches!(
            call.arguments[1].as_expression().map(Expression::without_parentheses),
            Some(Expression::StringLiteral(s)) if s.value.as_str() == Some("yes")
        );
        if arg0_ok && arg1_ok {
            return true;
        }
    }
    false
}

/// Port of `V`: matches `new X(a, true/!0)` (`q`) + XOR lookup call (`X`), recovering call-site
/// numeric arguments (`B`) or first-5-stmt pre-assignment (`U`).
fn match_obfuscated_solver<'a>(
    src: &str,
    target_src: &str,
    callee_name: Option<&str>,
    fn_stmts: &'a [Statement<'a>],
    xor: [i32; 3],
    all_stmts: &[&'a Statement<'a>],
) -> Option<MatchedSolver> {
    if !has_new_with_true_second_arg(fn_stmts) {
        return None;
    }
    let xor_match = find_xor_call(fn_stmts, xor)?;
    if xor_match.is_direct {
        return Some(MatchedSolver {
            target_src: target_src.to_owned(),
            prefix_args: Vec::new(),
            pre_stmt: None,
        });
    }
    if let Some(name) = callee_name {
        if let Some(args) = find_callsite_args(all_stmts, name, xor_match.key) {
            return Some(MatchedSolver {
                target_src: target_src.to_owned(),
                prefix_args: args,
                pre_stmt: None,
            });
        }
    }
    for stmt in fn_stmts.iter().take(5) {
        if let Some(pre) = find_pre_assignment(src, stmt, xor_match.key) {
            return Some(MatchedSolver {
                target_src: target_src.to_owned(),
                prefix_args: Vec::new(),
                pre_stmt: Some(pre),
            });
        }
    }
    None
}

/// Port of `q`: searches `fn_stmts` for `new X(a, true)` or `new X(a, !0)`.
fn has_new_with_true_second_arg<'a>(fn_stmts: &'a [Statement<'a>]) -> bool {
    struct NewTrueFinder {
        found: bool,
    }
    impl<'a> VisitJs<'a> for NewTrueFinder {
        fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
            if self.found {
                return;
            }
            if let Some(arg1) = it.arguments.get(1).and_then(Argument::as_expression) {
                match arg1.without_parentheses() {
                    Expression::BooleanLiteral(b) if b.value => {
                        self.found = true;
                        return;
                    }
                    Expression::UnaryExpression(u)
                        if u.operator == UnaryOperator::LogicalNot =>
                    {
                        if matches!(
                            u.argument.without_parentheses(),
                            Expression::NumericLiteral(n) if n.value == 0.0
                        ) {
                            self.found = true;
                            return;
                        }
                    }
                    _ => {}
                }
            }
            walk_js::walk_new_expression(self, it);
        }
    }

    let mut finder = NewTrueFinder { found: false };
    for stmt in fn_stmts {
        finder.visit_statement(stmt);
        if finder.found {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Copy)]
struct NumToken {
    val: i32,
    is_xor: bool,
}

#[derive(Debug, Clone, Copy)]
struct XorCallMatch {
    key: i32,
    is_direct: bool,
}

/// Port of `f(e)` for XOR index extraction.
fn extract_num_token(expr: &Expression<'_>) -> Option<NumToken> {
    match expr.without_parentheses() {
        Expression::NumericLiteral(n) => Some(NumToken {
            val: js_to_int32(n.value),
            is_xor: false,
        }),
        Expression::ComputedMemberExpression(m) => extract_num_token(&m.expression),
        Expression::BinaryExpression(b) if b.operator == BinaryOperator::BitwiseXOR => {
            if let Expression::NumericLiteral(n) = b.right.without_parentheses() {
                return Some(NumToken {
                    val: js_to_int32(n.value),
                    is_xor: true,
                });
            }
            if let Expression::NumericLiteral(n) = b.left.without_parentheses() {
                return Some(NumToken {
                    val: js_to_int32(n.value),
                    is_xor: true,
                });
            }
            None
        }
        _ => None,
    }
}

/// Port of `X`: finds `obj[s](i, p)` whose numeric tokens satisfy `(s ^ i) == r1 && (i ^ p) == r2`.
fn find_xor_call<'a>(fn_stmts: &'a [Statement<'a>], xor: [i32; 3]) -> Option<XorCallMatch> {
    struct XorFinder {
        xor: [i32; 3],
        found: Option<XorCallMatch>,
    }
    impl<'a> VisitJs<'a> for XorFinder {
        fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
            if self.found.is_some() {
                return;
            }
            if it.arguments.len() >= 2 {
                if let Expression::ComputedMemberExpression(m) = it.callee.without_parentheses() {
                    if let (Some(s), Some(i), Some(p)) = (
                        extract_num_token(&m.expression),
                        it.arguments[0].as_expression().and_then(extract_num_token),
                        it.arguments[1].as_expression().and_then(extract_num_token),
                    ) {
                        if (s.val ^ i.val) == self.xor[1] && (i.val ^ p.val) == self.xor[2] {
                            self.found = Some(if !s.is_xor && !i.is_xor && !p.is_xor {
                                XorCallMatch {
                                    key: 0,
                                    is_direct: true,
                                }
                            } else {
                                XorCallMatch {
                                    key: s.val ^ self.xor[0],
                                    is_direct: false,
                                }
                            });
                            return;
                        }
                    }
                }
            }
            walk_js::walk_call_expression(self, it);
        }
    }

    let mut finder = XorFinder { xor, found: None };
    for stmt in fn_stmts {
        finder.visit_statement(stmt);
        if finder.found.is_some() {
            break;
        }
    }
    finder.found
}

/// Port of `h`: extracts simple callee name from identifier, member property, or sequence tail.
fn simple_callee_name<'a>(expr: &Expression<'a>) -> Option<&'a str> {
    match expr.without_parentheses() {
        Expression::Identifier(id) => Some(id.name.as_str()),
        Expression::StaticMemberExpression(m) => Some(m.property.name.as_str()),
        Expression::SequenceExpression(seq) => seq.expressions.last().and_then(simple_callee_name),
        _ => None,
    }
}

/// Port of `B`: scans `all_stmts` for a call to `callee_name` with numeric args producing `key`.
fn find_callsite_args<'a>(
    all_stmts: &[&'a Statement<'a>],
    callee_name: &str,
    key: i32,
) -> Option<Vec<i64>> {
    struct CallsiteFinder<'b> {
        callee_name: &'b str,
        key: i32,
        found: Option<Vec<i64>>,
    }
    impl<'a> VisitJs<'a> for CallsiteFinder<'_> {
        fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
            if self.found.is_some() {
                return;
            }
            if !it.arguments.is_empty() && simple_callee_name(&it.callee) == Some(self.callee_name)
            {
                let a0 = it
                    .arguments
                    .first()
                    .and_then(Argument::as_expression)
                    .and_then(numeric_literal_i64);
                let a1 = it
                    .arguments
                    .get(1)
                    .and_then(Argument::as_expression)
                    .and_then(numeric_literal_i64);
                let target = i64::from(self.key);
                if let (Some(v0), Some(v1)) = (a0, a1) {
                    if (v0 ^ v1) == target || (v0 + v1) == target || (v0 - v1) == target {
                        self.found = Some(vec![v0, v1]);
                        return;
                    }
                }
                if let Some(v0) = a0 {
                    if v0 == target {
                        self.found = Some(vec![v0]);
                        return;
                    }
                }
            }
            walk_js::walk_call_expression(self, it);
        }
    }

    let mut finder = CallsiteFinder {
        callee_name,
        key,
        found: None,
    };
    for stmt in all_stmts {
        finder.visit_statement(stmt);
        if finder.found.is_some() {
            break;
        }
    }
    finder.found
}

/// Port of `U`: derives pre-assignment statement (`member = value`) from one of the first 5
/// statements inside an obfuscated solver body when call-site args were not recovered.
fn find_pre_assignment(src: &str, stmt: &Statement<'_>, key: i32) -> Option<String> {
    let init_expr: &Expression<'_> = match stmt {
        Statement::VariableDeclaration(vd) => vd.declarations.iter().find_map(|d| d.init.as_ref())?,
        Statement::ExpressionStatement(es) => {
            if let Expression::AssignmentExpression(ae) = es.expression.without_parentheses() {
                &ae.right
            } else {
                return None;
            }
        }
        _ => return None,
    };

    let target_key = i64::from(key);
    match init_expr.without_parentheses() {
        Expression::StaticMemberExpression(m) => {
            Some(format!("{} = {target_key}", slice_span(src, m.span)))
        }
        Expression::ComputedMemberExpression(m) => {
            Some(format!("{} = {target_key}", slice_span(src, m.span)))
        }
        Expression::BinaryExpression(b) => {
            let left = b.left.without_parentheses();
            let right = b.right.without_parentheses();
            let left_is_member = matches!(
                left,
                Expression::StaticMemberExpression(_) | Expression::ComputedMemberExpression(_)
            );
            let (member_expr, lit_expr) = if left_is_member {
                (left, right)
            } else {
                (right, left)
            };
            if !matches!(
                member_expr,
                Expression::StaticMemberExpression(_) | Expression::ComputedMemberExpression(_)
            ) {
                return None;
            }
            let lit = numeric_literal_i64(lit_expr)?;
            let member_src = slice_span(src, member_expr.span());
            let rhs = match b.operator {
                BinaryOperator::Remainder => {
                    if lit > target_key {
                        target_key
                    } else {
                        target_key + lit
                    }
                }
                BinaryOperator::BitwiseXOR => target_key ^ lit,
                BinaryOperator::Addition => target_key - lit,
                BinaryOperator::Subtraction => {
                    if left_is_member {
                        target_key + lit
                    } else {
                        lit - target_key
                    }
                }
                BinaryOperator::BitwiseAnd | BinaryOperator::BitwiseOR => target_key,
                _ => return None,
            };
            Some(format!("{member_src} = {rhs}"))
        }
        _ => None,
    }
}

fn numeric_literal_i64(expr: &Expression<'_>) -> Option<i64> {
    match expr.without_parentheses() {
        Expression::NumericLiteral(n) if n.value.is_finite() => Some(n.value as i64),
        _ => None,
    }
}

fn js_to_int32(val: f64) -> i32 {
    if !val.is_finite() || val == 0.0 {
        return 0;
    }
    (val.trunc() as i64) as i32
}

fn slice_span(src: &str, span: Span) -> &str {
    src.get(span.start as usize..span.end as usize).unwrap_or("")
}
