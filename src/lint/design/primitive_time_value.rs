//! A056: a time value held in a number instead of a `java.time` type (Error Prone StronglyTypeTime), asked for in
//! GitHub issue #36; Java 8, not in the default set as it relies on names.
//!
//! Reported at the name: fields, record components, local variables (also of enhanced `for`) and parameters of type
//! `int`, `long`, `float` or `double` or their `java.lang` boxes that
//! - have a name ending in one of the option `suffixes` (default `Ms`, `Millis`, `Seconds`, `Nanos`) as a word: in
//!   camel case (`timeoutMs`, `timeoutMS`), upper or lower snake case (`TIMEOUT_MS`, `timeout_ms`) or alone (`ms`,
//!   `MS`), but not inside a word (`items`); or
//! - are local variables, parameters or private fields used only, and at least once, as an argument of
//!   `Duration.of*(...)` or of a method of a `TimeUnit` constant (`TimeUnit.SECONDS.sleep(wait)`, or statically
//!   imported `SECONDS.sleep(wait)`). Error Prone reports only fields that are used so; non-private fields may be
//!   used in other files, so only their names count.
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
use crate::lint::modernization::for_each_variable_name;
use crate::lint::names::{has_override, imports, is_java_lang_type, names_type, qualified_name};
use crate::lint::tree::{Context, for_each_descendant};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Modifier, Tree, VarDecl};

/// The numeric types reported, the boxed ones by their `java.lang` name.
const PRIMITIVES: &[&str] = &["int", "long", "float", "double"];
const BOXED: &[&str] = &["java.lang.Integer", "java.lang.Long", "java.lang.Float", "java.lang.Double"];
const DURATION: &str = "java.time.Duration";
const TIME_UNIT: &str = "java.util.concurrent.TimeUnit";

pub fn check(unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let suffixes = &context.options.primitive_time_value.suffixes;
    let mut candidates = Vec::new();
    collect(unit, None, unit, &mut candidates);
    if context.text.contains("Duration") || context.text.contains("TimeUnit") {
        find_uses(unit, &mut candidates, context);
    }
    for candidate in candidates {
        let var = candidate.var;
        let message = if suffixes.iter().any(|suffix| has_time_suffix(&var.name, suffix)) {
            let ty = var.ty.as_deref().map_or("", |ty| context.source(ty));
            format!("'{}' holds a time value in a '{ty}': use java.time.Duration or Instant", var.name)
        } else if candidate.all_uses_in_file && candidate.uses == Uses::OnlyTime {
            format!("'{}' is only passed to Duration or TimeUnit methods: hold it in a java.time.Duration", var.name)
        } else {
            String::new()
        };
        if !message.is_empty() {
            diagnostics.push(Diagnostic::new(Rule::PrimitiveTimeValue, var.name_pos, message));
        }
    }
}

/// A numeric variable that may hold a time value.
struct Candidate<'t> {
    var: &'t VarDecl,
    /// Whether all its uses are in the file: those of local variables, parameters and private fields.
    all_uses_in_file: bool,
    uses: Uses,
}

/// How a variable is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Uses {
    None,
    /// Only as the argument of `Duration.of*` and `TimeUnit` methods.
    OnlyTime,
    Other,
}

/// Collects the fields, record components, local variables and parameters of a numeric type below `tree` (a child
/// of `parent`), except the parameters of overriding methods and lambdas, whose names others choose.
fn collect<'t>(tree: &'t Tree, parent: Option<&'t Tree>, unit: &Tree, found: &mut Vec<Candidate<'t>>) {
    let mut push = |var: &'t VarDecl, all_uses_in_file: bool| {
        if var.ty.as_deref().is_some_and(|ty| is_numeric(ty, unit)) {
            found.push(Candidate { var, all_uses_in_file, uses: Uses::None });
        }
    };
    match &tree.kind {
        K::Vars(vars) => {
            let field = parent.is_some_and(|p| matches!(p.kind, K::Class(_) | K::NewClass { .. }));
            vars.iter().for_each(|v| push(v, !field || v.mods.has(Modifier::Private)));
        }
        K::ForEach { var, .. } => push(var, true),
        K::Class(class) => class.record_components.iter().for_each(|c| push(c, false)),
        K::Method(method) if !has_override(&method.mods) => method.params.iter().for_each(|p| push(p, true)),
        _ => {}
    }
    tree.for_each_child(&mut |child| collect(child, Some(tree), unit, found));
}

/// What a variable name refers to, as far as the enclosing code tells.
enum Referent<'t> {
    Var(&'t VarDecl),
    /// Something else, such as a catch parameter.
    Other,
    /// A declaration not found in the enclosing code, such as an inherited field: it may be any candidate of that
    /// name.
    Unknown,
}

/// Records the uses of the candidates in the compilation unit. A field access of a candidate's name (`this.pause`)
/// counts as another use of each candidate of that name, as do names that do not resolve.
fn find_uses(unit: &Tree, candidates: &mut [Candidate], context: &Context) {
    for_each_variable_name(unit, &mut |tree, ancestors| {
        let K::Ident(name) = &tree.kind else { return };
        if !candidates.iter().any(|c| c.var.name == *name) {
            return;
        }
        let referent = match declaration(tree, ancestors, name, context) {
            Some(Declared::Var(var)) => Referent::Var(var),
            Some(_) => Referent::Other,
            None => Referent::Unknown,
        };
        let parent = ancestors[ancestors.len() - 1];
        let is_time = matches!(referent, Referent::Var(_)) && is_time_argument(tree, parent, unit);
        for candidate in candidates.iter_mut() {
            let refers = match referent {
                Referent::Var(var) => std::ptr::eq(var, candidate.var),
                Referent::Other => false,
                Referent::Unknown => candidate.var.name == *name,
            };
            if refers {
                candidate.uses = next_uses(candidate.uses, is_time);
            }
        }
    });
    for_each_descendant(unit, &mut |tree, _| {
        if let K::MemberSelect { name, .. } = &tree.kind {
            candidates.iter_mut().filter(|c| c.var.name == *name).for_each(|c| c.uses = Uses::Other);
        }
        !matches!(tree.kind, K::Import { .. })
    });
}

fn next_uses(uses: Uses, is_time: bool) -> Uses {
    match uses {
        Uses::None | Uses::OnlyTime if is_time => Uses::OnlyTime,
        _ => Uses::Other,
    }
}

/// Whether the expression is an argument of `Duration.of*(...)` or of a method of a `TimeUnit` constant, such as
/// `TimeUnit.SECONDS.sleep(...)` or, statically imported, `SECONDS.sleep(...)`.
fn is_time_argument(expr: &Tree, parent: &Tree, unit: &Tree) -> bool {
    let K::MethodInvocation { select, args, .. } = &parent.kind else { return false };
    let K::MemberSelect { expr: qualifier, name } = &select.kind else { return false };
    if !args.iter().any(|arg| std::ptr::eq(arg, expr)) {
        return false;
    }
    let duration = name.starts_with("of") && names_type(qualifier, DURATION, unit);
    let time_unit = match &qualifier.kind {
        K::MemberSelect { expr: ty, .. } => names_type(ty, TIME_UNIT, unit),
        K::Ident(constant) => imports_time_unit_constant(unit, constant),
        _ => false,
    };
    duration || time_unit
}

/// Whether a static import imports the `TimeUnit` constant, by name or on demand.
fn imports_time_unit_constant(unit: &Tree, constant: &str) -> bool {
    imports(unit).iter().any(|import| match &import.kind {
        K::Import { is_static: true, name } => qualified_name(name).is_some_and(|name| {
            name.strip_prefix(TIME_UNIT)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|c| c == constant || c == "*")
        }),
        _ => false,
    })
}

fn is_numeric(ty: &Tree, unit: &Tree) -> bool {
    match &ty.kind {
        K::Primitive(name) => PRIMITIVES.contains(&name.as_str()),
        K::Ident(_) | K::MemberSelect { .. } => BOXED.iter().any(|boxed| is_java_lang_type(ty, boxed, unit)),
        K::Annotated { base, .. } => is_numeric(base, unit),
        _ => false,
    }
}

/// Whether the name ends in the suffix as a word: in camel case (`timeoutMs` or `timeoutMS` for `Ms`), upper or lower
/// snake case (`TIMEOUT_MS`, `timeout_ms`), or is the suffix alone in lower or upper case (`ms`, `MS`).
fn has_time_suffix(name: &str, suffix: &str) -> bool {
    let mut chars = suffix.chars();
    let Some(first) = chars.next() else { return false };
    let camel = format!("{}{}", first.to_uppercase(), chars.as_str());
    let (lower, upper) = (suffix.to_lowercase(), suffix.to_uppercase());
    let alone = name == lower || name == upper;
    let after_word = |ending: &str| {
        name.strip_suffix(ending)
            .and_then(|word| word.chars().next_back())
            .is_some_and(|c| c.is_lowercase() || c.is_ascii_digit())
    };
    let snake = name.ends_with(&format!("_{upper}")) || name.ends_with(&format!("_{lower}"));
    alone || after_word(&camel) || after_word(&upper) || snake
}
