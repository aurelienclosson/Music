//! Scope-aware transitive dependency BFS tree-shaker for YouTube player IIFE scripts.
//!
//! Indexes top-level symbol definitions (`Ident`, `g.<prop>`), Closure prototype alias blocks
//! (`g.k = Foo.prototype; g.k.m = ...;`), `z` prototype inheritance calls keyed by `args[0]`,
//! shallow control-flow definitions, and uninitialized hoisted `var` lists, then computes the
//! minimal dependency-closed statement set reachable from the matched challenge solver(s) via
//! [`super::scope_refs`].

use std::collections::{HashMap, HashSet, VecDeque};

use oxc_ast::ast::{
    Argument, AssignmentOperator, AssignmentTarget, BindingPattern, Expression, Statement,
    VariableDeclaration, VariableDeclarationKind,
};

use super::scope_refs::{
    collect_assignment_target_syms, collect_binding_names, collect_free_refs, collect_shallow_defs,
    expr_root_sym, Sym,
};

/// Ordered result of transitive dependency tree-shaking on an `H`-filtered IIFE statement list.
#[derive(Debug)]
pub(super) struct ShakenPlan {
    /// Minimal sorted list of hoisted uninitialized `var` names required by kept statements.
    pub hoisted_vars: Vec<String>,
    /// Strictly ascending indices into the `H`-filtered statement slice to emit verbatim.
    pub kept_indices: Vec<usize>,
}

struct ShakeIndex<'a> {
    hoisted_vars: HashSet<&'a str>,
    is_uninit_var_stmt: Vec<bool>,
    defs: HashMap<Sym<'a>, Vec<usize>>,
    stmt_alias_skip: Vec<Option<Sym<'a>>>,
    stmt_assigned_idents: Vec<Vec<&'a str>>,
    always_keep: Vec<usize>,
    active_proto_alias: HashMap<Sym<'a>, Sym<'a>>,
}

/// Performs scope-aware BFS tree-shaking from `seed_indices` over `stmts`.
pub(super) fn shake_dependencies<'a>(
    stmts: &[&'a Statement<'a>],
    outer_param: Option<&'a str>,
    seed_indices: &[usize],
) -> ShakenPlan {
    let mut index = ShakeIndex {
        hoisted_vars: HashSet::with_capacity(4096),
        is_uninit_var_stmt: vec![false; stmts.len()],
        defs: HashMap::with_capacity(stmts.len()),
        stmt_alias_skip: vec![None; stmts.len()],
        stmt_assigned_idents: vec![Vec::new(); stmts.len()],
        always_keep: Vec::new(),
        active_proto_alias: HashMap::with_capacity(8),
    };

    for (idx, stmt) in stmts.iter().enumerate() {
        index_statement(idx, stmt, outer_param, &mut index);
    }

    let mut kept = vec![false; stmts.len()];
    let mut visited_syms: HashSet<Sym<'a>> = HashSet::with_capacity(1024);
    let mut queue: VecDeque<usize> = VecDeque::with_capacity(256);

    for &idx in seed_indices.iter().chain(index.always_keep.iter()) {
        if idx < stmts.len() && !index.is_uninit_var_stmt[idx] && !kept[idx] {
            kept[idx] = true;
            queue.push_back(idx);
        }
    }

    while let Some(idx) = queue.pop_front() {
        let mut refs = collect_free_refs(stmts[idx], outer_param, index.stmt_alias_skip[idx]);
        for &assigned in &index.stmt_assigned_idents[idx] {
            if index.stmt_alias_skip[idx] != Some(Sym::Ident(assigned)) {
                refs.push(Sym::Ident(assigned));
            }
        }

        for sym in refs {
            if visited_syms.insert(sym) {
                if let Some(def_list) = index.defs.get(&sym) {
                    for &def_idx in def_list {
                        if !kept[def_idx] && !index.is_uninit_var_stmt[def_idx] {
                            kept[def_idx] = true;
                            queue.push_back(def_idx);
                        }
                    }
                }
            }
        }
    }

    let kept_indices: Vec<usize> = kept
        .iter()
        .enumerate()
        .filter_map(|(idx, &keep)| keep.then_some(idx))
        .collect();

    let mut needed_hoisted: HashSet<&'a str> = HashSet::new();
    for sym in &visited_syms {
        if let Sym::Ident(name) = *sym {
            if index.hoisted_vars.contains(name) {
                needed_hoisted.insert(name);
            }
        }
    }
    for &idx in &kept_indices {
        for &name in &index.stmt_assigned_idents[idx] {
            if index.hoisted_vars.contains(name) {
                needed_hoisted.insert(name);
            }
        }
    }
    let mut hoisted_vars: Vec<String> = needed_hoisted.into_iter().map(str::to_owned).collect();
    hoisted_vars.sort_unstable();

    ShakenPlan {
        hoisted_vars,
        kept_indices,
    }
}

fn index_statement<'a>(
    idx: usize,
    stmt: &'a Statement<'a>,
    outer_param: Option<&'a str>,
    index: &mut ShakeIndex<'a>,
) {
    match stmt {
        Statement::VariableDeclaration(vd) => index_var_decl(idx, vd, outer_param, index),
        Statement::FunctionDeclaration(func) => {
            if let Some(id) = &func.id {
                let sym = Sym::Ident(id.name.as_str());
                index.active_proto_alias.remove(&sym);
                index.defs.entry(sym).or_default().push(idx);
            }
        }
        Statement::ClassDeclaration(class) => {
            if let Some(id) = &class.id {
                let sym = Sym::Ident(id.name.as_str());
                index.active_proto_alias.remove(&sym);
                index.defs.entry(sym).or_default().push(idx);
            }
        }
        Statement::ExpressionStatement(es) => match es.expression.without_parentheses() {
            Expression::AssignmentExpression(ae) => {
                index_assignment(idx, ae, outer_param, index);
            }
            Expression::CallExpression(call) => {
                // `H` retains top-level calls solely for `z` prototype inheritance helpers.
                if let Some(first_expr) = call.arguments.first().and_then(Argument::as_expression) {
                    if let Some(sym) = expr_root_sym(first_expr, outer_param) {
                        index.defs.entry(sym).or_default().push(idx);
                    } else {
                        index.always_keep.push(idx);
                    }
                } else {
                    index.always_keep.push(idx);
                }
            }
            _ => {}
        },
        Statement::IfStatement(_)
        | Statement::ForStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::WhileStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::TryStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::LabeledStatement(_)
        | Statement::BlockStatement(_)
        | Statement::WithStatement(_) => {
            let (syms, has_dynamic_outer) = collect_shallow_defs(stmt, outer_param);
            for sym in syms {
                index.defs.entry(sym).or_default().push(idx);
                if let Sym::Ident(name) = sym {
                    index.stmt_assigned_idents[idx].push(name);
                }
            }
            if has_dynamic_outer {
                index.always_keep.push(idx);
            }
        }
        _ => {}
    }
}

fn index_var_decl<'a>(
    idx: usize,
    vd: &'a VariableDeclaration<'a>,
    outer_param: Option<&'a str>,
    index: &mut ShakeIndex<'a>,
) {
    if is_uninitialized_var_decl(vd) {
        index.is_uninit_var_stmt[idx] = true;
        for decl in &vd.declarations {
            if let BindingPattern::BindingIdentifier(id) = &decl.id {
                index.hoisted_vars.insert(id.name.as_str());
            }
        }
        return;
    }
    if vd.declarations.len() == 1 {
        let decl = &vd.declarations[0];
        if let (BindingPattern::BindingIdentifier(alias_id), Some(init)) =
            (&decl.id, decl.init.as_ref())
        {
            if let Some(target_sym) = prototype_target_sym(init, outer_param) {
                let alias_sym = Sym::Ident(alias_id.name.as_str());
                index.active_proto_alias.insert(alias_sym, target_sym);
                index.defs.entry(target_sym).or_default().push(idx);
                index.stmt_alias_skip[idx] = Some(alias_sym);
                return;
            }
        }
    }
    let mut names = Vec::new();
    for decl in &vd.declarations {
        collect_binding_names(&decl.id, &mut names);
    }
    for name in names {
        let sym = Sym::Ident(name);
        index.active_proto_alias.remove(&sym);
        index.defs.entry(sym).or_default().push(idx);
        index.stmt_assigned_idents[idx].push(name);
    }
}

fn index_assignment<'a>(
    idx: usize,
    ae: &'a oxc_ast::ast::AssignmentExpression<'a>,
    outer_param: Option<&'a str>,
    index: &mut ShakeIndex<'a>,
) {
    if ae.operator == AssignmentOperator::Assign {
        if let Some(alias_sym) = direct_target_sym(&ae.left, outer_param) {
            if let Some(target_sym) = prototype_target_sym(&ae.right, outer_param) {
                index.active_proto_alias.insert(alias_sym, target_sym);
                index.defs.entry(target_sym).or_default().push(idx);
                index.stmt_alias_skip[idx] = Some(alias_sym);
                if let Sym::Ident(name) = alias_sym {
                    index.stmt_assigned_idents[idx].push(name);
                }
                return;
            }
            index.active_proto_alias.remove(&alias_sym);
        } else if let Some(base_sym) = member_base_sym(&ae.left, outer_param) {
            if let Some(&target_sym) = index.active_proto_alias.get(&base_sym) {
                index.defs.entry(target_sym).or_default().push(idx);
                index.stmt_alias_skip[idx] = Some(base_sym);
                return;
            }
        }
    }

    let mut targets = Vec::new();
    let mut has_dynamic_outer = false;
    collect_chained_assignment_targets(
        &ae.left,
        &ae.right,
        outer_param,
        &mut targets,
        &mut has_dynamic_outer,
    );
    for sym in targets {
        index.defs.entry(sym).or_default().push(idx);
        if let Sym::Ident(name) = sym {
            index.stmt_assigned_idents[idx].push(name);
        }
    }
    if has_dynamic_outer {
        index.always_keep.push(idx);
    }
}

fn is_uninitialized_var_decl(vd: &VariableDeclaration<'_>) -> bool {
    vd.kind == VariableDeclarationKind::Var
        && !vd.declarations.is_empty()
        && vd.declarations.iter().all(|d| {
            d.init.is_none() && matches!(d.id, BindingPattern::BindingIdentifier(_))
        })
}

fn prototype_target_sym<'a>(expr: &Expression<'a>, outer_param: Option<&'a str>) -> Option<Sym<'a>> {
    let Expression::StaticMemberExpression(member) = expr.without_parentheses() else {
        return None;
    };
    if member.property.name.as_str() != "prototype" {
        return None;
    }
    expr_direct_sym(&member.object, outer_param)
}

fn direct_target_sym<'a>(
    target: &AssignmentTarget<'a>,
    outer_param: Option<&'a str>,
) -> Option<Sym<'a>> {
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(id) => {
            let name = id.name.as_str();
            (Some(name) != outer_param).then_some(Sym::Ident(name))
        }
        AssignmentTarget::StaticMemberExpression(m) => {
            if let Expression::Identifier(obj) = m.object.without_parentheses() {
                if Some(obj.name.as_str()) == outer_param {
                    return Some(Sym::GProp(m.property.name.as_str()));
                }
            }
            None
        }
        _ => None,
    }
}

fn member_base_sym<'a>(
    target: &AssignmentTarget<'a>,
    outer_param: Option<&'a str>,
) -> Option<Sym<'a>> {
    match target {
        AssignmentTarget::StaticMemberExpression(m) => {
            if let Expression::Identifier(obj) = m.object.without_parentheses() {
                if Some(obj.name.as_str()) == outer_param {
                    return None;
                }
            }
            expr_root_sym(&m.object, outer_param)
        }
        AssignmentTarget::ComputedMemberExpression(m) => expr_root_sym(&m.object, outer_param),
        _ => None,
    }
}

fn expr_direct_sym<'a>(expr: &Expression<'a>, outer_param: Option<&'a str>) -> Option<Sym<'a>> {
    match expr.without_parentheses() {
        Expression::Identifier(id) => {
            let name = id.name.as_str();
            (Some(name) != outer_param).then_some(Sym::Ident(name))
        }
        Expression::StaticMemberExpression(m) => {
            if let Expression::Identifier(obj) = m.object.without_parentheses() {
                if Some(obj.name.as_str()) == outer_param {
                    return Some(Sym::GProp(m.property.name.as_str()));
                }
            }
            None
        }
        _ => None,
    }
}

fn collect_chained_assignment_targets<'a>(
    left: &AssignmentTarget<'a>,
    right: &Expression<'a>,
    outer_param: Option<&'a str>,
    out: &mut Vec<Sym<'a>>,
    has_dynamic_outer: &mut bool,
) {
    collect_assignment_target_syms(left, outer_param, out, has_dynamic_outer);
    if let Expression::AssignmentExpression(nested) = right.without_parentheses() {
        collect_chained_assignment_targets(
            &nested.left,
            &nested.right,
            outer_param,
            out,
            has_dynamic_outer,
        );
    }
}
