//! Counts of declared things, as in Checkstyle:
//!
//! - C010: parameters of a method or constructor (Checkstyle ParameterNumber), at most `max`, and for constructors
//!   `max-constructor` if set. Methods and constructors with one of the annotations of the option `ignore-annotated-by`
//!   (matched as in A002, by default none) are skipped, and with the option `ignore-overridden-methods` (by default
//!   off) methods annotated with `@Override`,
//! - C011: components of a record (Checkstyle RecordComponentNumber), of the records with one of the access modifiers
//!   of the option `access-modifiers` (by default all; members of interfaces and annotation types are public). Records
//!   with one of the annotations of the option `ignore-annotated` (matched as in A002) or whose simple name matches one
//!   of the regular expressions of the option `ignore-name-patterns` as a whole (both by default none) are skipped,
//!   such as records that map an external format field by field,
//! - C013: top-level types of a file (Checkstyle OuterTypeNumber), reported at the first declaration,
//! - C021: exceptions in a `throws` clause (Checkstyle ThrowsCount), except of private methods and methods annotated
//!   with `@Override`.

use super::{file_position, token_before};
use crate::lint::design::has_annotation;
use crate::lint::naming::is_interface_member;
use crate::lint::options::AccessModifier;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Modifier, Mods, Tree};

pub fn check_parameters(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let options = &context.options.parameter_number;
    let max = match options.max_constructor {
        Some(max_constructor) if method.ret.is_none() => max_constructor,
        _ => options.max,
    } as usize;
    let count = method.params.len() + usize::from(method.receiver.is_some());
    let annotations = &method.mods.annotations;
    if count <= max
        || has_annotation(annotations, &options.ignore_annotated_by, context.ancestors[0])
        || options.ignore_overridden_methods && annotations.iter().any(is_override)
    {
        return;
    }
    let message = format!("More than {max} parameters (found {count}).");
    diagnostics.push(Diagnostic::new(Rule::ParameterNumber, method.name_pos, message));
}

pub fn check_record_components(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let options = &context.options.record_component_number;
    let max = options.max as usize;
    let count = class.record_components.len();
    if class.kind != ClassKind::Record
        || count <= max
        || has_annotation(&class.mods.annotations, &options.ignore_annotated, context.ancestors[0])
        || options.ignore_name_patterns.iter().any(|pattern| pattern.matches(&class.name))
        || !options.access_modifiers.contains(&access_modifier(&class.mods, context))
    {
        return;
    }
    let message = format!("Number of record components is {count} (max allowed is {max}).");
    diagnostics.push(Diagnostic::new(Rule::RecordComponentNumber, tree.start, message));
}

/// The access modifier of a member declaration, as Checkstyle determines it: members of interfaces and annotation types
/// without one are public.
fn access_modifier(mods: &Mods, context: &Context) -> AccessModifier {
    if mods.has(Modifier::Public) {
        AccessModifier::Public
    } else if mods.has(Modifier::Protected) {
        AccessModifier::Protected
    } else if mods.has(Modifier::Private) {
        AccessModifier::Private
    } else if is_interface_member(context) {
        AccessModifier::Public
    } else {
        AccessModifier::Package
    }
}

pub fn check_outer_types(unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::CompilationUnit { types, .. } = &unit.kind else { return };
    let max = context.options.outer_type_number.max as usize;
    // Not the methods and fields of a compact source file.
    let count = types.iter().filter(|t| matches!(t.kind, K::Class(_))).count();
    if count > max {
        let message = format!("Outer types defined is {count} (max allowed is {max}).");
        diagnostics.push(Diagnostic::new(Rule::OuterTypeNumber, file_position(context), message));
    }
}

pub fn check_throws(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let max = context.options.throws_count.max as usize;
    let count = method.throws.len();
    if count <= max || method.mods.has(Modifier::Private) || method.mods.annotations.iter().any(is_override) {
        return;
    }
    let throws = token_before(context, method.throws[0].start, method.throws[0].start);
    let message = format!("Throws count is {count} (max allowed is {max}).");
    diagnostics.push(Diagnostic::new(Rule::ThrowsCount, throws, message));
}

/// Whether the annotation is `@Override`, which Checkstyle recognizes by the last name of a qualified annotation with
/// more than two names (`@java.lang.Override`) and by the first name of one with two names.
fn is_override(annotation: &Tree) -> bool {
    let K::Annotation { ty, .. } = &annotation.kind else { return false };
    let mut names = Vec::new();
    let mut name = &**ty;
    while let K::MemberSelect { expr, name: last } = &name.kind {
        names.push(last.as_str());
        name = expr;
    }
    if let K::Ident(first) = &name.kind {
        names.push(first);
    }
    // The names are in reverse order.
    let checked = match names.as_slice() {
        [_, first] => first,
        [last, ..] => last,
        [] => return false,
    };
    *checked == "Override"
}
