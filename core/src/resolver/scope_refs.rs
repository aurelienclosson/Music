//! Scope-aware AST visitors collecting free references and shallow definitions for tree-shaking.
//!
//! Tracks JavaScript lexical and function scopes (`function`, arrow functions, `block`, `catch`,
//! `for`/`for-in`/`for-of`, and `class`) using `oxc_ast_visit::VisitJs` so shadowed parameters
//! and local variables never create false top-level dependency edges during BFS tree-shaking.

use std::collections::HashSet;

use oxc_ast::{
    ast::{
        ArrayAssignmentTargetElement, ArrayPattern, ArrayPatternElement, AssignmentTarget,
        AssignmentTargetMaybeDefault, AssignmentTargetProperty, ArrowFunctionBody, BindingPattern,
        Expression, ForStatementInit, ForStatementLeft, FunctionBody, Statement,
        VariableDeclaration, VariableDeclarationKind,
    },
    ast_kind::AstKind,
};
use oxc_ast_visit::{walk_js, VisitJs};

/// Symbol key in the outer IIFE scope: either a top-level identifier or a property on `g`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Sym<'a> {
    Ident(&'a str),
    GProp(&'a str),
}

/// Collects free top-level `Ident` and `g.<prop>` references inside `stmt`, excluding `skip_sym`.
pub(super) fn collect_free_refs<'a>(
    stmt: &'a Statement<'a>,
    outer_param: Option<&'a str>,
    skip_sym: Option<Sym<'a>>,
) -> Vec<Sym<'a>> {
    let mut collector = FreeRefCollector {
        outer_param,
        skip_sym,
        scopes: Vec::new(),
        refs: Vec::new(),
    };
    collector.visit_statement(stmt);
    collector.refs
}

/// Collects top-level definitions/assignments inside a control-flow statement without descending
/// into nested functions, arrows, or classes.
pub(super) fn collect_shallow_defs<'a>(
    stmt: &'a Statement<'a>,
    outer_param: Option<&'a str>,
) -> (Vec<Sym<'a>>, bool) {
    let mut collector = ShallowDefCollector {
        outer_param,
        syms: Vec::new(),
        has_dynamic_outer: false,
    };
    collector.visit_statement(stmt);
    (collector.syms, collector.has_dynamic_outer)
}

/// Peels member-expression layers off `expr` to find the root top-level symbol (`ident` or `g.p`).
pub(super) fn expr_root_sym<'a>(
    expr: &Expression<'a>,
    outer_param: Option<&'a str>,
) -> Option<Sym<'a>> {
    let mut cur = expr.without_parentheses();
    loop {
        match cur {
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                return (Some(name) != outer_param).then_some(Sym::Ident(name));
            }
            Expression::StaticMemberExpression(m) => {
                if let Expression::Identifier(obj) = m.object.without_parentheses() {
                    if Some(obj.name.as_str()) == outer_param {
                        return Some(Sym::GProp(m.property.name.as_str()));
                    }
                }
                cur = m.object.without_parentheses();
            }
            Expression::ComputedMemberExpression(m) => {
                cur = m.object.without_parentheses();
            }
            _ => return None,
        }
    }
}

/// Collects all top-level target symbols assigned by `target` (including destructuring patterns).
pub(super) fn collect_assignment_target_syms<'a>(
    target: &AssignmentTarget<'a>,
    outer_param: Option<&'a str>,
    out: &mut Vec<Sym<'a>>,
    has_dynamic_outer: &mut bool,
) {
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(id) => {
            let name = id.name.as_str();
            if Some(name) != outer_param {
                out.push(Sym::Ident(name));
            }
        }
        AssignmentTarget::StaticMemberExpression(m) => {
            if let Expression::Identifier(obj) = m.object.without_parentheses() {
                if Some(obj.name.as_str()) == outer_param {
                    out.push(Sym::GProp(m.property.name.as_str()));
                    return;
                }
            }
            if let Some(sym) = expr_root_sym(&m.object, outer_param) {
                out.push(sym);
            }
        }
        AssignmentTarget::ComputedMemberExpression(m) => {
            if let Expression::Identifier(obj) = m.object.without_parentheses() {
                if Some(obj.name.as_str()) == outer_param {
                    *has_dynamic_outer = true;
                    return;
                }
            }
            if let Some(sym) = expr_root_sym(&m.object, outer_param) {
                out.push(sym);
            }
        }
        AssignmentTarget::ArrayAssignmentTarget(arr) => {
            for elem in &arr.elements {
                match elem {
                    ArrayAssignmentTargetElement::Elision(_) => {}
                    ArrayAssignmentTargetElement::AssignmentTargetWithDefault(d) => {
                        collect_assignment_target_syms(
                            &d.binding,
                            outer_param,
                            out,
                            has_dynamic_outer,
                        );
                    }
                    _ => {
                        if let Some(at) = elem.as_assignment_target() {
                            collect_assignment_target_syms(at, outer_param, out, has_dynamic_outer);
                        }
                    }
                }
            }
            if let Some(rest) = &arr.rest {
                collect_assignment_target_syms(&rest.target, outer_param, out, has_dynamic_outer);
            }
        }
        AssignmentTarget::ObjectAssignmentTarget(obj) => {
            for prop in &obj.properties {
                match prop {
                    AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(id) => {
                        let name = id.binding.name.as_str();
                        if Some(name) != outer_param {
                            out.push(Sym::Ident(name));
                        }
                    }
                    AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                        collect_maybe_default_target(&p.binding, outer_param, out, has_dynamic_outer);
                    }
                }
            }
            if let Some(rest) = &obj.rest {
                collect_assignment_target_syms(&rest.target, outer_param, out, has_dynamic_outer);
            }
        }
        _ => {}
    }
}

fn collect_maybe_default_target<'a>(
    target: &AssignmentTargetMaybeDefault<'a>,
    outer_param: Option<&'a str>,
    out: &mut Vec<Sym<'a>>,
    has_dynamic_outer: &mut bool,
) {
    match target {
        AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
            collect_assignment_target_syms(&d.binding, outer_param, out, has_dynamic_outer);
        }
        _ => {
            if let Some(at) = target.as_assignment_target() {
                collect_assignment_target_syms(at, outer_param, out, has_dynamic_outer);
            }
        }
    }
}

/// Collects all bound identifier names inside a JavaScript binding pattern.
pub(super) fn collect_binding_names<'a>(pattern: &BindingPattern<'a>, out: &mut Vec<&'a str>) {
    match pattern {
        BindingPattern::BindingIdentifier(id) => out.push(id.name.as_str()),
        BindingPattern::AssignmentPattern(ap) => collect_binding_names(&ap.left, out),
        BindingPattern::ObjectPattern(obj) => {
            for prop in &obj.properties {
                collect_binding_names(&prop.value, out);
            }
            if let Some(rest) = &obj.rest {
                collect_binding_names(&rest.argument, out);
            }
        }
        BindingPattern::ArrayPattern(arr) => collect_array_pattern_names(arr, out),
    }
}

fn collect_array_pattern_names<'a>(arr: &ArrayPattern<'a>, out: &mut Vec<&'a str>) {
    for elem in &arr.elements {
        match elem {
            ArrayPatternElement::Elision(_) => {}
            ArrayPatternElement::BindingIdentifier(id) => out.push(id.name.as_str()),
            ArrayPatternElement::AssignmentPattern(ap) => collect_binding_names(&ap.left, out),
            ArrayPatternElement::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    collect_binding_names(&prop.value, out);
                }
                if let Some(rest) = &obj.rest {
                    collect_binding_names(&rest.argument, out);
                }
            }
            ArrayPatternElement::ArrayPattern(inner) => collect_array_pattern_names(inner, out),
        }
    }
    if let Some(rest) = &arr.rest {
        collect_binding_names(&rest.argument, out);
    }
}

struct ShallowDefCollector<'a> {
    outer_param: Option<&'a str>,
    syms: Vec<Sym<'a>>,
    has_dynamic_outer: bool,
}

impl<'a> VisitJs<'a> for ShallowDefCollector<'a> {
    fn visit_variable_declarator(&mut self, it: &oxc_ast::ast::VariableDeclarator<'a>) {
        let mut names = Vec::new();
        collect_binding_names(&it.id, &mut names);
        for name in names {
            self.syms.push(Sym::Ident(name));
        }
        if let Some(init) = &it.init {
            self.visit_expression(init);
        }
    }

    fn visit_assignment_expression(&mut self, it: &oxc_ast::ast::AssignmentExpression<'a>) {
        collect_assignment_target_syms(
            &it.left,
            self.outer_param,
            &mut self.syms,
            &mut self.has_dynamic_outer,
        );
        self.visit_expression(&it.right);
    }

    fn visit_statement(&mut self, it: &Statement<'a>) {
        match it {
            Statement::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    self.syms.push(Sym::Ident(id.name.as_str()));
                }
            }
            Statement::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    self.syms.push(Sym::Ident(id.name.as_str()));
                }
            }
            _ => walk_js::walk_statement(self, it),
        }
    }

    fn visit_expression(&mut self, it: &Expression<'a>) {
        match it {
            Expression::FunctionExpression(_)
            | Expression::ArrowFunctionExpression(_)
            | Expression::ClassExpression(_) => {}
            _ => walk_js::walk_expression(self, it),
        }
    }
}

struct HoistedLocalCollector<'a> {
    locals: HashSet<&'a str>,
}

impl<'a> VisitJs<'a> for HoistedLocalCollector<'a> {
    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        if it.kind == VariableDeclarationKind::Var {
            let mut names = Vec::new();
            for d in &it.declarations {
                collect_binding_names(&d.id, &mut names);
            }
            self.locals.extend(names);
        }
    }

    fn visit_statement(&mut self, it: &Statement<'a>) {
        match it {
            Statement::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    self.locals.insert(id.name.as_str());
                }
            }
            Statement::ClassDeclaration(_) => {}
            _ => walk_js::walk_statement(self, it),
        }
    }

    fn visit_expression(&mut self, it: &Expression<'a>) {
        match it {
            Expression::FunctionExpression(_)
            | Expression::ArrowFunctionExpression(_)
            | Expression::ClassExpression(_) => {}
            _ => walk_js::walk_expression(self, it),
        }
    }
}

fn collect_function_scope<'a>(
    id: Option<&oxc_ast::ast::BindingIdentifier<'a>>,
    params: &oxc_ast::ast::FormalParameters<'a>,
    body: Option<&FunctionBody<'a>>,
) -> HashSet<&'a str> {
    let mut locals = HashSet::new();
    if let Some(id) = id {
        locals.insert(id.name.as_str());
    }
    let mut param_names = Vec::new();
    for item in &params.items {
        collect_binding_names(&item.pattern, &mut param_names);
    }
    if let Some(rest) = &params.rest {
        collect_binding_names(&rest.rest.argument, &mut param_names);
    }
    locals.extend(param_names);

    if let Some(body) = body {
        let mut hoist = HoistedLocalCollector { locals };
        for stmt in &body.statements {
            hoist.visit_statement(stmt);
        }
        hoist.locals
    } else {
        locals
    }
}

fn collect_block_lexical_scope<'a>(stmts: &[Statement<'a>]) -> HashSet<&'a str> {
    let mut locals = HashSet::new();
    let mut names = Vec::new();
    for stmt in stmts {
        match stmt {
            Statement::VariableDeclaration(vd) if vd.kind != VariableDeclarationKind::Var => {
                for decl in &vd.declarations {
                    collect_binding_names(&decl.id, &mut names);
                }
            }
            Statement::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    locals.insert(id.name.as_str());
                }
            }
            Statement::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    locals.insert(id.name.as_str());
                }
            }
            _ => {}
        }
    }
    locals.extend(names);
    locals
}

fn collect_lexical_var_decl<'a>(vd: &VariableDeclaration<'a>) -> HashSet<&'a str> {
    let mut locals = HashSet::new();
    if vd.kind != VariableDeclarationKind::Var {
        let mut names = Vec::new();
        for decl in &vd.declarations {
            collect_binding_names(&decl.id, &mut names);
        }
        locals.extend(names);
    }
    locals
}

struct FreeRefCollector<'a> {
    outer_param: Option<&'a str>,
    skip_sym: Option<Sym<'a>>,
    scopes: Vec<HashSet<&'a str>>,
    refs: Vec<Sym<'a>>,
}

impl<'a> FreeRefCollector<'a> {
    fn is_shadowed(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(name))
    }

    fn record(&mut self, sym: Sym<'a>) {
        if self.skip_sym != Some(sym) {
            self.refs.push(sym);
        }
    }
}

impl<'a> VisitJs<'a> for FreeRefCollector<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        match kind {
            AstKind::Function(f) => {
                self.scopes
                    .push(collect_function_scope(f.id.as_ref(), &f.params, f.body.as_deref()));
            }
            AstKind::ArrowFunctionExpression(a) => {
                let body = match &a.body {
                    ArrowFunctionBody::FunctionBody(fb) => Some(fb.as_ref()),
                    _ => None,
                };
                self.scopes
                    .push(collect_function_scope(None, &a.params, body));
            }
            AstKind::BlockStatement(b) => {
                self.scopes.push(collect_block_lexical_scope(&b.body));
            }
            AstKind::CatchClause(c) => {
                let mut locals = HashSet::new();
                if let Some(param) = &c.param {
                    let mut names = Vec::new();
                    collect_binding_names(&param.pattern, &mut names);
                    locals.extend(names);
                }
                self.scopes.push(locals);
            }
            AstKind::ForStatement(f) => {
                let locals = match &f.init {
                    Some(ForStatementInit::VariableDeclaration(vd)) => collect_lexical_var_decl(vd),
                    _ => HashSet::new(),
                };
                self.scopes.push(locals);
            }
            AstKind::ForInStatement(f) => {
                let locals = match &f.left {
                    ForStatementLeft::VariableDeclaration(vd) => collect_lexical_var_decl(vd),
                    _ => HashSet::new(),
                };
                self.scopes.push(locals);
            }
            AstKind::ForOfStatement(f) => {
                let locals = match &f.left {
                    ForStatementLeft::VariableDeclaration(vd) => collect_lexical_var_decl(vd),
                    _ => HashSet::new(),
                };
                self.scopes.push(locals);
            }
            AstKind::Class(c) => {
                let mut locals = HashSet::new();
                if let Some(id) = &c.id {
                    locals.insert(id.name.as_str());
                }
                self.scopes.push(locals);
            }
            _ => {}
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        match kind {
            AstKind::Function(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::BlockStatement(_)
            | AstKind::CatchClause(_)
            | AstKind::ForStatement(_)
            | AstKind::ForInStatement(_)
            | AstKind::ForOfStatement(_)
            | AstKind::Class(_) => {
                self.scopes.pop();
            }
            _ => {}
        }
    }

    fn visit_static_member_expression(&mut self, it: &oxc_ast::ast::StaticMemberExpression<'a>) {
        if let Expression::Identifier(obj) = it.object.without_parentheses() {
            if Some(obj.name.as_str()) == self.outer_param && !self.is_shadowed(obj.name.as_str())
            {
                self.record(Sym::GProp(it.property.name.as_str()));
                return;
            }
        }
        walk_js::walk_static_member_expression(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &oxc_ast::ast::IdentifierReference<'a>) {
        let name = it.name.as_str();
        if Some(name) != self.outer_param && !self.is_shadowed(name) {
            self.record(Sym::Ident(name));
        }
    }
}
