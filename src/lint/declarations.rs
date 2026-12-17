//! The declaration a simple name refers to, found by searching the code enclosing its use: local variables,
//! parameters, fields of the enclosing classes, catch parameters and the logger fields that Lombok generates.

use crate::lint::names::has_annotation_of_type;
use crate::lint::tree::Context;
use jtk_parser::ast::{ClassDecl, ClassKind, K, LitKind, Tree, VarDecl};

pub(in crate::lint) const LOMBOK_SLF4J: &str = "lombok.extern.slf4j.Slf4j";
pub(in crate::lint) const LOMBOK_LOG4J2: &str = "lombok.extern.log4j.Log4j2";
pub(in crate::lint) const LOMBOK_JUL: &str = "lombok.extern.java.Log";
pub(in crate::lint) const LOMBOK_JBOSS: &str = "lombok.extern.jbosslog.JBossLog";

/// The Lombok annotations whose generated logger field `log` is recognized.
const LOMBOK_LOGGERS: &[&str] = &[LOMBOK_SLF4J, LOMBOK_LOG4J2, LOMBOK_JUL, LOMBOK_JBOSS];

/// The declaration a name refers to.
pub(in crate::lint) enum Declared<'t> {
    /// A local variable, parameter or field.
    Var(&'t VarDecl),
    /// The parameter of a `catch`: a throwable.
    CatchParameter,
    /// The logger field `log` that the Lombok annotation (qualified name, one of `LOMBOK_LOGGERS`) of the class
    /// generates.
    Lombok(&'static str),
}

/// The declaration of the local variable, parameter or field `name` visible at `tree`, below `ancestors` (outermost
/// first). `None` if no declaration is found in the enclosing code, if the name is declared with extra array
/// dimensions (`int a[]`) or as a variable arity parameter, and if it may be a field inherited by an enclosing class
/// (which has a supertype and does not declare the name itself).
pub(in crate::lint) fn declaration<'t>(
    tree: &'t Tree,
    ancestors: &[&'t Tree],
    name: &str,
    context: &Context,
) -> Option<Declared<'t>> {
    let unit = ancestors.first()?;
    let mut child = tree;
    for &parent in ancestors.iter().rev() {
        if let Some(found) = declaration_in(parent, child, name, unit, context) {
            return found;
        }
        child = parent;
    }
    None
}

/// The declaration of `name` that `parent` makes visible to its child `child`: `Some(None)` if the declaration is
/// not usable, or if the name may be inherited, so that the search stops there.
fn declaration_in<'t>(
    parent: &'t Tree,
    child: &Tree,
    name: &str,
    unit: &Tree,
    context: &Context,
) -> Option<Option<Declared<'t>>> {
    let before = |s: &&Tree| s.end <= child.start;
    let is_child = |t: &Tree| std::ptr::eq(t, child);
    let var = |v: &'t VarDecl| usable(v).then_some(Declared::Var(v));
    match &parent.kind {
        K::Block { stmts, .. } => stmts.iter().filter(before).filter_map(|s| declared_in(s, name)).next_back().map(var),
        K::Switch { cases, .. } | K::SwitchExpr { cases, .. } => {
            cases.iter().flat_map(|c| &c.stmts).filter(before).filter_map(|s| declared_in(s, name)).next_back().map(var)
        }
        K::For { init, .. } => init.iter().find_map(|s| declared_in(s, name)).map(var),
        K::ForEach { var: v, .. } if v.name == name => Some(var(v)),
        K::Try { resources, catches, .. } => {
            let resource = |r: &'t Tree| match &r.kind {
                K::Var(v) if v.name == name => Some(var(v)),
                _ => None,
            };
            let catch = catches.iter().find(|c| c.start <= child.start && child.end <= c.block.end);
            if catch.is_some_and(|c| c.param.name == name) {
                return Some(Some(Declared::CatchParameter));
            }
            let earlier =
                if resources.iter().any(is_child) { resources.iter().filter(before).find_map(resource) } else { None };
            earlier.or_else(|| resources.iter().find_map(resource))
        }
        K::Method(method) => method.params.iter().find(|p| p.name == name).map(|p| parameter(p, context)),
        K::Lambda { params, .. } => params.iter().find(|p| p.name == name).map(|p| parameter(p, context)),
        K::Class(class) => {
            let constant_body =
                class.enum_constants.iter().find_map(|c| c.body.as_deref().filter(|b| b.iter().any(is_child)));
            let body: &[Tree] = match constant_body {
                Some(body) => body,
                None if class.kind != ClassKind::Annotation && class.members.iter().any(is_child) => &class.members,
                None => &[],
            };
            let components = if class.kind == ClassKind::Record { &class.record_components[..] } else { &[] };
            let found = body
                .iter()
                .find_map(|m| declared_in(m, name))
                .map(var)
                .or_else(|| components.iter().find(|p| p.name == name).map(|p| parameter(p, context)));
            let lombok = || {
                let annotation = LOMBOK_LOGGERS.iter().find(|a| has_annotation_of_type(&class.mods, a, unit));
                annotation.filter(|_| name == "log" && constant_body.is_none()).map(|a| Some(Declared::Lombok(a)))
            };
            found.or_else(lombok).or(may_inherit(class).then_some(None))
        }
        // An anonymous class may inherit the name.
        K::NewClass { body: Some(body), .. } if body.iter().any(is_child) => {
            Some(body.iter().find_map(|m| declared_in(m, name)).and_then(var))
        }
        _ => None,
    }
}

fn may_inherit(class: &ClassDecl) -> bool {
    match class.kind {
        ClassKind::Class | ClassKind::Enum | ClassKind::Record => {
            class.extends.is_some() || !class.implements.is_empty()
        }
        ClassKind::Interface => !class.implements.is_empty(),
        ClassKind::Annotation => false,
    }
}

/// The variable of a local variable or field declaration that declares `name`.
fn declared_in<'t>(declaration: &'t Tree, name: &str) -> Option<&'t VarDecl> {
    let K::Vars(vars) = &declaration.kind else { return None };
    vars.iter().find(|v| v.name == name)
}

/// Whether the declared type of a variable is its type: it has no extra array dimensions after the name.
fn usable(var: &VarDecl) -> bool {
    var.ty.as_deref().is_none_or(|ty| ty.end <= var.name_pos)
}

/// A parameter, unless it is a variable arity one.
fn parameter<'t>(param: &'t VarDecl, context: &Context) -> Option<Declared<'t>> {
    let is_variable_arity = context.tokens().previous(param.name_pos).is_some_and(|t| &context.text[t] == "...");
    (usable(param) && !is_variable_arity).then_some(Declared::Var(param))
}

/// Whether the expression's type is known not to be an array type: a literal other than `null`, the creation of an
/// object, or a variable declared with another type.
pub(in crate::lint) fn is_certainly_no_array(expression: &Tree, call: &Tree, context: &Context) -> bool {
    match &expression.kind {
        K::Literal(kind) => *kind != LitKind::Null,
        K::NewClass { .. } => true,
        K::Ident(name) => declared_variable(name, call, context)
            .and_then(|var| var.ty.as_deref())
            .is_some_and(|ty| !matches!(ty.kind, K::ArrayType { .. })),
        _ => false,
    }
}

/// The declaration of the local variable, parameter or field `name` used in `call`, if [`declaration`] finds one.
pub(in crate::lint) fn declared_variable<'t>(name: &str, call: &'t Tree, context: &Context<'t>) -> Option<&'t VarDecl> {
    match declaration(call, &context.ancestors, name, context) {
        Some(Declared::Var(var)) => Some(var),
        _ => None,
    }
}
