//! M049: the legacy date-time types instead of `java.time` (Error Prone JavaUtilDate, PMD ReplaceJavaUtilDate and
//! ReplaceJavaUtilCalendar, IntelliJ UseOfObsoleteDateTimeApi), asked for in GitHub issue #36; Java 8.
//!
//! The legacy types are `java.util.Date`, `Calendar`, `GregorianCalendar`, `TimeZone` and `SimpleTimeZone`, and
//! `java.text.DateFormat` and `SimpleDateFormat`, resolved through the imports (or written out): a `Date` imported
//! from `java.sql` or declared in the file does not count. `java.sql.Date`, `Time` and `Timestamp` are not reported:
//! they are what JDBC drivers before 4.2 hand out, and code mapping them has no choice.
//!
//! Reported, each at the legacy type, once per declaration however many legacy types its type names:
//! - the types of fields, local variables (also of enhanced `for` and `try` resources), parameters (also of
//!   lambdas with declared types), record components and method return types, also as type argument (`List<Date>`)
//!   and array element type;
//! - constructor calls (`new Date()`) and calls of static methods (`Calendar.getInstance()`, `Date.from(...)`,
//!   `TimeZone.getTimeZone(...)`), except when they initialize a variable whose declaration is reported already, so
//!   `Date d = new Date();` is reported once, while `var c = Calendar.getInstance();` is reported at the call.
//!
//! Not reported: casts, `instanceof`, class literals, method calls on legacy objects (their declaration is reported)
//! and constants such as `Calendar.YEAR`; the parameter and return types of `@Override` methods, which the supertype
//! dictates (it is reported where it declares them); and code in a class, method, field or parameter with one of the
//! annotations of the option `ignore-annotated` (matched as in A002), by default JPA's `@Temporal`, whose fields
//! must be `Date` or `Calendar`. `jakarta.persistence.Entity` skips whole entities.
//!
//! There is no fix: the `java.time` type to use depends on what the value means (an instant, a date, a local time),
//! and the semantics differ (`Date` is mutable, `SimpleDateFormat` patterns differ from `DateTimeFormatter`'s).

use crate::lint::names::{has_annotation, has_override, names_type};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Mods, Tree, VarDecl};

/// The legacy types by qualified name, with the `java.time` types to use instead.
const LEGACY_TYPES: &[(&str, &str)] = &[
    ("java.util.Date", "Instant, LocalDate or LocalDateTime"),
    ("java.util.Calendar", "ZonedDateTime, LocalDateTime or LocalDate"),
    ("java.util.GregorianCalendar", "ZonedDateTime, LocalDateTime or LocalDate"),
    ("java.util.TimeZone", "ZoneId"),
    ("java.util.SimpleTimeZone", "ZoneId"),
    ("java.text.DateFormat", "DateTimeFormatter"),
    ("java.text.SimpleDateFormat", "DateTimeFormatter"),
];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(unit) = context.ancestors.first() else { return };
    let ignored = &context.options.legacy_date_time.ignore_annotated;
    let is_ignored = |mods: &Mods| has_annotation(&mods.annotations, ignored, unit);
    if in_ignored_declaration(tree.start, context) {
        return;
    }
    let mut report = |ty: Option<&Tree>, mods: &Mods| {
        if let Some((found, replacement)) = ty.and_then(|ty| legacy_type(ty, unit))
            && !is_ignored(mods)
            && !diagnostics.iter().any(|d| d.rule == Rule::LegacyDateTime && d.offset == found.start)
        {
            diagnostics.push(diagnostic(found, replacement, context));
        }
    };
    match &tree.kind {
        K::Vars(vars) => vars.iter().for_each(|v| report(var_type(v), &v.mods)),
        K::Var(var) | K::ForEach { var, .. } => report(var_type(var), &var.mods),
        K::Lambda { params, .. } => params.iter().for_each(|p| report(var_type(p), &p.mods)),
        K::Class(class) if !is_ignored(&class.mods) => {
            class.record_components.iter().for_each(|c| report(var_type(c), &c.mods));
        }
        // The supertype dictates the types of an overriding method.
        K::Method(method) if !is_ignored(&method.mods) && !has_override(&method.mods) => {
            report(method.ret.as_deref(), &method.mods);
            method.params.iter().for_each(|p| report(var_type(p), &p.mods));
        }
        K::NewClass { ident, .. } => report_creation(tree, ident, context, diagnostics),
        K::MethodInvocation { select, .. } => {
            if let K::MemberSelect { expr: qualifier, .. } = &select.kind {
                report_creation(tree, qualifier, context, diagnostics);
            }
        }
        _ => {}
    }
}

/// Whether the offset is in a class, method or variable declaration with one of the annotations of
/// `ignore-annotated`.
fn in_ignored_declaration(offset: usize, context: &Context) -> bool {
    let Some(unit) = context.ancestors.first() else { return false };
    let ignored = &context.options.legacy_date_time.ignore_annotated;
    let is_ignored = |mods: &Mods| has_annotation(&mods.annotations, ignored, unit);
    context.ancestors.iter().any(|ancestor| match &ancestor.kind {
        K::Class(class) => is_ignored(&class.mods),
        K::Method(method) => is_ignored(&method.mods),
        K::Vars(vars) => vars.iter().any(|v| v.start <= offset && offset < v.end && is_ignored(&v.mods)),
        _ => false,
    })
}

/// Reports a constructor call or a call of a static method (`ty` is the class created or the qualifier) of a legacy
/// type, unless it initializes a variable whose declaration is reported already.
fn report_creation(tree: &Tree, ty: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(unit) = context.ancestors.first() else { return };
    let Some(replacement) = legacy_type_name(ty, unit) else { return };
    let initializes_reported = match context.parent().map(|p| &p.kind) {
        Some(K::Vars(vars)) => vars.iter().any(|v| {
            v.init.as_deref().is_some_and(|init| std::ptr::eq(init, tree))
                && var_type(v).and_then(|ty| legacy_type(ty, unit)).is_some()
        }),
        _ => false,
    };
    if !initializes_reported {
        diagnostics.push(Diagnostic::new(Rule::LegacyDateTime, tree.start, message(ty, replacement, context)));
    }
}

/// The types to use instead of the type, if it is a legacy type: its type arguments do not count.
fn legacy_type_name(ty: &Tree, unit: &Tree) -> Option<&'static str> {
    match &ty.kind {
        K::Ident(_) | K::MemberSelect { .. } => {
            LEGACY_TYPES.iter().find(|(name, _)| names_type(ty, name, unit)).map(|(_, replacement)| *replacement)
        }
        K::Parameterized { base, .. } | K::Annotated { base, .. } => legacy_type_name(base, unit),
        _ => None,
    }
}

/// The first legacy type in a type, also in its type arguments and as the element type of an array, with the types
/// to use instead.
fn legacy_type<'t>(ty: &'t Tree, unit: &Tree) -> Option<(&'t Tree, &'static str)> {
    match &ty.kind {
        K::Ident(_) | K::MemberSelect { .. } => legacy_type_name(ty, unit).map(|replacement| (ty, replacement)),
        K::Parameterized { base, args } => {
            legacy_type(base, unit).or_else(|| args.iter().find_map(|arg| legacy_type(arg, unit)))
        }
        K::ArrayType { elem: inner, .. }
        | K::Annotated { base: inner, .. }
        | K::Wildcard { bound: Some((_, inner)) } => legacy_type(inner, unit),
        _ => None,
    }
}

fn var_type(var: &VarDecl) -> Option<&Tree> {
    var.ty.as_deref()
}

fn diagnostic(ty: &Tree, replacement: &str, context: &Context) -> Diagnostic {
    Diagnostic::new(Rule::LegacyDateTime, ty.start, message(ty, replacement, context))
}

fn message(ty: &Tree, replacement: &str, context: &Context) -> String {
    format!("Legacy date-time type '{}': use {replacement} of java.time", context.source(ty))
}
