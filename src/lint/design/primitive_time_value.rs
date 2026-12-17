//! A056: a time value held in a number instead of a `java.time` type (Error Prone StronglyTypeTime), asked for in
//! GitHub issue #36; Java 8, not in the default set as it relies on names.
//!
//! Reported at the name: fields, record components, local variables (also of enhanced `for`) and parameters of type
//! `int`, `long`, `float` or `double` or their `java.lang` boxes that
//! - have a name ending in one of the option `suffixes` (default `Ms`, `Millis`, `Seconds`, `Nanos`) as a word: in
//!   camel case (`timeoutMs`), upper or lower snake case (`TIMEOUT_MS`, `timeout_ms`) or alone (`ms`, `MS`), but
//!   not inside a word (`items`); or
//! - are local variables, parameters or private fields used only, and at least once, as an argument of
//!   `Duration.of*(...)` or of a method of a `TimeUnit` constant (`TimeUnit.SECONDS.sleep(wait)`). Error Prone
//!   reports only fields that are used so; non-private fields may be used in other files, so only their names count.
//!
//! Uses are found by name and resolved to their declaration in the enclosing code; a name of a candidate that does
//! not resolve, such as a field of a class with a supertype, or that is the name of a field access (`this.pause`),
//! counts as another use, so that a doubtful variable is not reported. An expression around the variable
//! (`Duration.ofSeconds(interval + 1)`) is another use too.
//!
//! Skipped: parameters of `@Override` methods and of lambdas, whose names and types others choose. Record
//! components are reported like fields: they are part of the type's API, where a `Duration` says the unit.
//!
//! No fix: changing the type changes every use and, for fields and parameters, the callers.

use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{has_override, is_java_lang_type, names_type};
use crate::lint::tree::{Context, is_type_child};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Modifier, Tree, VarDecl};

/// The numeric types reported, the boxed ones by their `java.lang` name.
const PRIMITIVES: &[&str] = &["int", "long", "float", "double"];
const BOXED: &[&str] = &["java.lang.Integer", "java.lang.Long", "java.lang.Float", "java.lang.Double"];

pub fn check(unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let suffixes = &context.options.primitive_time_value.suffixes;
    let mut candidates = Vec::new();
    collect(unit, unit, unit, &mut candidates);
    let mut uses: Vec<Uses> = vec![Uses::None; candidates.len()];
    if context.text.contains("Duration") || context.text.contains("TimeUnit") {
        let mut ancestors = Vec::new();
        find_uses(unit, &mut ancestors, &candidates, &mut uses, context);
    }
    for ((var, may_count_uses), uses) in candidates.into_iter().zip(uses) {
        let Some(ty) = var.ty.as_deref() else { continue };
        let message = if suffixes.iter().any(|suffix| has_time_suffix(&var.name, suffix)) {
            format!(
                "'{}' holds a time value in a '{}': use java.time.Duration or Instant",
                var.name,
                context.source(ty)
            )
        } else if may_count_uses && uses == Uses::OnlyTime {
            format!("'{}' is only passed to Duration or TimeUnit methods: hold it in a java.time.Duration", var.name)
        } else {
            continue;
        };
        diagnostics.push(Diagnostic::new(Rule::PrimitiveTimeValue, var.name_pos, message));
    }
}

/// How a variable is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Uses {
    None,
    /// Only as the argument of `Duration.of*` and `TimeUnit` methods.
    OnlyTime,
    Other,
}

/// Collects the fields, record components, local variables and parameters of a numeric type below `tree`, except
/// the parameters of overriding methods and lambdas, whose names others choose; each with whether all its uses are
/// in the file: those of local variables, parameters and private fields.
fn collect<'t>(tree: &'t Tree, parent: &'t Tree, unit: &Tree, found: &mut Vec<(&'t VarDecl, bool)>) {
    let mut push = |var: &'t VarDecl, local: bool| {
        if var.ty.as_deref().is_some_and(|ty| is_numeric(ty, unit)) {
            found.push((var, local));
        }
    };
    match &tree.kind {
        K::Vars(vars) => {
            let field = matches!(parent.kind, K::Class(_)) || matches!(parent.kind, K::NewClass { .. });
            vars.iter().for_each(|v| push(v, !field || v.mods.has(Modifier::Private)));
        }
        K::ForEach { var, .. } => push(var, true),
        K::Class(class) => class.record_components.iter().for_each(|c| push(c, false)),
        K::Method(method) if !has_override(&method.mods) => method.params.iter().for_each(|p| push(p, true)),
        _ => {}
    }
    tree.for_each_child(&mut |child| collect(child, tree, unit, found));
}

/// Records the uses of the candidates below `tree`: a name that may refer to one, but does not resolve to a
/// declaration, counts as another use of each candidate of that name.
fn find_uses<'t>(
    tree: &'t Tree,
    ancestors: &mut Vec<&'t Tree>,
    candidates: &[(&VarDecl, bool)],
    uses: &mut [Uses],
    context: &Context,
) {
    let parent = ancestors.last().copied();
    let name = match &tree.kind {
        K::Import { .. } => return,
        K::Ident(name) if parent.is_some_and(|p| is_variable_use(tree, p)) => Some(name),
        K::MemberSelect { name, .. } => Some(name),
        _ => None,
    };
    if let Some(name) = name.filter(|name| candidates.iter().any(|(var, _)| var.name == **name)) {
        let declared = match &tree.kind {
            K::Ident(_) => match declaration(tree, ancestors, name, context) {
                Some(Declared::Var(var)) => Some(Some(var)),
                Some(_) => Some(None),
                None => None,
            },
            _ => None,
        };
        let is_time = parent.is_some_and(|p| is_time_argument(tree, p, ancestors[0]));
        for (i, (var, _)) in candidates.iter().enumerate() {
            let refers = match declared {
                Some(declared) => declared.is_some_and(|d| std::ptr::eq(d, *var)),
                None => var.name == *name,
            };
            if refers {
                uses[i] = match (uses[i], is_time && declared.is_some()) {
                    (Uses::None | Uses::OnlyTime, true) => Uses::OnlyTime,
                    _ => Uses::Other,
                };
            }
        }
    }
    ancestors.push(tree);
    tree.for_each_child(&mut |child| find_uses(child, ancestors, candidates, uses, context));
    ancestors.pop();
}

/// Whether a name is an expression that may be a variable: not a type and not the name of a called method.
fn is_variable_use(ident: &Tree, parent: &Tree) -> bool {
    let is_method_name = matches!(&parent.kind, K::MethodInvocation { select, .. } if std::ptr::eq(&**select, ident));
    !is_method_name && !is_type_child(parent, ident)
}

/// Whether the expression is an argument of `Duration.of*(...)` or of a method of a `TimeUnit` constant, such as
/// `TimeUnit.SECONDS.sleep(...)`.
fn is_time_argument(expr: &Tree, parent: &Tree, unit: &Tree) -> bool {
    let K::MethodInvocation { select, args, .. } = &parent.kind else { return false };
    let K::MemberSelect { expr: qualifier, name } = &select.kind else { return false };
    if !args.iter().any(|arg| std::ptr::eq(arg, expr)) {
        return false;
    }
    let duration = name.starts_with("of") && names_type(qualifier, "java.time.Duration", unit);
    let time_unit = matches!(&qualifier.kind, K::MemberSelect { expr: ty, .. }
        if names_type(ty, "java.util.concurrent.TimeUnit", unit));
    duration || time_unit
}

fn is_numeric(ty: &Tree, unit: &Tree) -> bool {
    match &ty.kind {
        K::Primitive(name) => PRIMITIVES.contains(&name.as_str()),
        K::Ident(_) | K::MemberSelect { .. } => BOXED.iter().any(|boxed| is_java_lang_type(ty, boxed, unit)),
        K::Annotated { base, .. } => is_numeric(base, unit),
        _ => false,
    }
}

/// Whether the name ends in the suffix as a word, in camel case (`timeoutMs` for `Ms`), upper or lower snake case
/// (`TIMEOUT_MS`, `timeout_ms`), or is the suffix alone (`ms`, `MS`).
fn has_time_suffix(name: &str, suffix: &str) -> bool {
    let mut chars = suffix.chars();
    let Some(first) = chars.next() else { return false };
    let camel = format!("{}{}", first.to_uppercase(), chars.as_str());
    let (lower, upper) = (suffix.to_lowercase(), suffix.to_uppercase());
    name == lower
        || name == upper
        || name.len() > camel.len() && name.ends_with(&camel)
        || name.ends_with(&format!("_{upper}"))
        || name.ends_with(&format!("_{lower}"))
}
