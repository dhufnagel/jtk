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
//!   `TimeZone.getTimeZone(...)`), except in the value of a variable declared with a legacy type, in its initializer
//!   or an assignment in the same statement (outside lambdas and anonymous classes): `Date d = new Date();`,
//!   `Date d = b ? new Date() : null;` and `d = new Date();` are reported once, at the declaration, while
//!   `var c = Calendar.getInstance();` is reported at the call.
//!
//! Not reported: casts, `instanceof`, class literals, method calls on legacy objects (their declaration is reported)
//! and constants such as `Calendar.YEAR`; the parameter and return types of `@Override` methods, which the supertype
//! dictates (it is reported where it declares them); and code in a class, method, field or parameter with one of the
//! annotations of the option `ignore-annotated` (matched as in A002), by default JPA's `@Temporal`, whose fields
//! must be `Date` or `Calendar`. `jakarta.persistence.Entity` skips whole entities.
//!
//! There is no fix: the `java.time` type to use depends on what the value means (an instant, a date, a local time),
//! and the semantics differ (`Date` is mutable, `SimpleDateFormat` patterns differ from `DateTimeFormatter`'s).

use crate::lint::declarations::{Declared, declaration};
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
    if in_ignored_declaration(tree.start, unit, context) {
        return;
    }
    let mut report = |ty: Option<&Tree>, mods: &Mods| {
        let Some((found, replacement)) = ty.and_then(|ty| legacy_type(ty, unit)) else { return };
        // The variables of `Date a, b;` share the type's position.
        let reported = diagnostics.iter().any(|d| d.rule == Rule::LegacyDateTime && d.offset == found.start);
        if !reported && !is_ignored(mods, unit, context) {
            diagnostics.push(Diagnostic::new(Rule::LegacyDateTime, found.start, message(found, replacement, context)));
        }
    };
    match &tree.kind {
        K::Vars(vars) => vars.iter().for_each(|v| report(v.ty.as_deref(), &v.mods)),
        K::Var(var) | K::ForEach { var, .. } => report(var.ty.as_deref(), &var.mods),
        K::Lambda { params, .. } => params.iter().for_each(|p| report(p.ty.as_deref(), &p.mods)),
        K::Class(class) if !is_ignored(&class.mods, unit, context) => {
            class.record_components.iter().for_each(|c| report(c.ty.as_deref(), &c.mods));
        }
        // The supertype dictates the types of an overriding method.
        K::Method(method) if !is_ignored(&method.mods, unit, context) && !has_override(&method.mods) => {
            report(method.ret.as_deref(), &method.mods);
            method.params.iter().for_each(|p| report(p.ty.as_deref(), &p.mods));
        }
        K::NewClass { ident, .. } => report_creation(tree, ident, unit, context, diagnostics),
        K::MethodInvocation { select, .. } => {
            if let K::MemberSelect { expr: qualifier, .. } = &select.kind {
                report_creation(tree, qualifier, unit, context, diagnostics);
            }
        }
        _ => {}
    }
}

/// Whether the modifiers have one of the annotations of `ignore-annotated`.
fn is_ignored(mods: &Mods, unit: &Tree, context: &Context) -> bool {
    has_annotation(&mods.annotations, &context.options.legacy_date_time.ignore_annotated, unit)
}

/// Whether the offset is in a class, method or variable declaration with one of the annotations of
/// `ignore-annotated`.
fn in_ignored_declaration(offset: usize, unit: &Tree, context: &Context) -> bool {
    context.ancestors.iter().any(|ancestor| match &ancestor.kind {
        K::Class(class) => is_ignored(&class.mods, unit, context),
        K::Method(method) => is_ignored(&method.mods, unit, context),
        K::Vars(vars) => vars.iter().any(|v| v.start <= offset && offset < v.end && is_ignored(&v.mods, unit, context)),
        _ => false,
    })
}

/// Reports a constructor call or a call of a static method (`ty` is the class created or the qualifier) of a legacy
/// type, unless it is part of the value of a variable whose declaration is reported already.
fn report_creation(tree: &Tree, ty: &Tree, unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(replacement) = legacy_type_name(ty, unit) else { return };
    if !in_value_of_reported_variable(tree, unit, context) {
        diagnostics.push(Diagnostic::new(Rule::LegacyDateTime, tree.start, message(ty, replacement, context)));
    }
}

/// Whether the expression is in the initializer of a variable declared with a legacy type, or in the value assigned
/// to such a variable, within the same statement and outside lambdas and anonymous classes.
fn in_value_of_reported_variable(tree: &Tree, unit: &Tree, context: &Context) -> bool {
    let has_legacy_type = |var: &VarDecl| var.ty.as_deref().and_then(|ty| legacy_type(ty, unit)).is_some();
    for (i, ancestor) in context.ancestors.iter().enumerate().rev() {
        match &ancestor.kind {
            K::Vars(vars) => {
                let initialized = vars.iter().find(|v| v.init.as_deref().is_some_and(|init| contains(init, tree)));
                return initialized.is_some_and(has_legacy_type);
            }
            K::Assign { lhs, rhs, .. } if contains(rhs, tree) => {
                let K::Ident(name) = &lhs.kind else { return false };
                let declared = declaration(lhs, &context.ancestors[..=i], name, context);
                return matches!(declared, Some(Declared::Var(var)) if has_legacy_type(var));
            }
            K::Block { .. } | K::Lambda { .. } | K::Class(_) | K::Method(_) | K::NewClass { body: Some(_), .. } => {
                return false;
            }
            _ => {}
        }
    }
    false
}

fn contains(outer: &Tree, inner: &Tree) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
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

fn message(ty: &Tree, replacement: &str, context: &Context) -> String {
    format!("Legacy date-time type '{}': use {replacement} of java.time", context.source(ty))
}
