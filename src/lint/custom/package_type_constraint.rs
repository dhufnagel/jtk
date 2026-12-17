//! X010: top-level types of a package of other kind or access than configured for it, for package contracts such as
//! "DTO packages hold only public records" or "`internal` packages hold no public types" (GitHub issue #28).
//!
//! The option `rules` lists entries `{ packages, kind, visibility, except-extends, except-annotated, message }`; each
//! entry whose packages hold a type and whose constraint the type breaks is reported at the type's name:
//! - `packages`: package globs, one or a list, as in R005's `record-packages`: `*` matches within a segment, `**` any
//!   segments, so `**.api` matches `api` and `com.acme.api`, but not `com.acme.api.v1`. The default package matches
//!   none.
//! - `kind`: the kinds allowed, one or a list of `class`, `record`, `enum`, `interface` and `annotation` (annotation
//!   types); any kind if missing.
//! - `visibility`: the access levels allowed, one or a list of `public`, `protected`, `package-private` and `private`
//!   (top-level types are only public or package-private); any if missing. An entry without `kind` and `visibility`
//!   is an error of the configuration.
//! - `except-extends`: types that extend or implement one of these are skipped, such as JPA's `AttributeConverter`
//!   (type arguments do not matter); `except-annotated`: types annotated with one of these, such as `Path`. A simple
//!   name matches every type of that name, however written; a qualified one (`jakarta.ws.rs.Path`) matches as written
//!   or by its simple name unless a single-type import names another type so.
//! - `message`: why, appended to the message, as in `Type 'OrderService' in package 'com.acme.api' must be a public
//!   record (rule for '**.api'), not a public class: the API exposes data only`.
//!
//! Only top-level types are checked: nested types belong to their enclosing type's contract (a `public record`
//! nested in a resource class does not make the package hold a resource), and their access is relative to the
//! enclosing type. Without `rules` entries, the rule reports nothing; it is not in the default set. No fix.

use crate::lint::names::{package_name, refers_to_simple_or_qualified};
use crate::lint::naming::access_modifier;
use crate::lint::options::{AccessModifier, PackageTypeRule, TypeKind};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let rules = &context.options.package_type_constraint.rules;
    if rules.is_empty() || context.ancestors.len() != 1 {
        return;
    }
    let unit = context.ancestors[0];
    let package = package_name(unit);
    let found = Found { kind: type_kind(class.kind), access: access_modifier(&class.mods, context) };
    for rule in rules.iter().filter(|rule| rule.packages.matches(&package)) {
        if found.breaks(rule) && !is_excepted(class, rule, unit) {
            let message = message(&class.name, &package, &found, rule);
            diagnostics.push(Diagnostic::new(Rule::PackageTypeConstraint, class.name_pos, message));
        }
    }
}

/// The kind and access of the checked type.
struct Found {
    kind: TypeKind,
    access: AccessModifier,
}

impl Found {
    fn breaks(&self, rule: &PackageTypeRule) -> bool {
        (!rule.kind.is_empty() && !rule.kind.contains(&self.kind))
            || (!rule.visibility.is_empty() && !rule.visibility.contains(&self.access))
    }
}

fn type_kind(kind: ClassKind) -> TypeKind {
    match kind {
        ClassKind::Class => TypeKind::Class,
        ClassKind::Interface => TypeKind::Interface,
        ClassKind::Enum => TypeKind::Enum,
        ClassKind::Annotation => TypeKind::Annotation,
        ClassKind::Record => TypeKind::Record,
    }
}

/// Whether the type extends, implements or is annotated with one of the rule's exceptions.
fn is_excepted(class: &ClassDecl, rule: &PackageTypeRule, unit: &Tree) -> bool {
    let supertypes = class.extends.as_deref().into_iter().chain(&class.implements);
    let annotations = class.mods.annotations.iter().filter_map(|annotation| match &annotation.kind {
        K::Annotation { ty, .. } => Some(ty.as_ref()),
        _ => None,
    });
    supertypes.into_iter().any(|ty| refers_to_simple_or_qualified(ty, &rule.except_extends, unit))
        || annotations.into_iter().any(|ty| refers_to_simple_or_qualified(ty, &rule.except_annotated, unit))
}

/// The message naming the expected and the found kind and access, those the rule constrains.
fn message(name: &str, package: &str, found: &Found, rule: &PackageTypeRule) -> String {
    let expected = describe(
        &rule.visibility.iter().map(|&access| access_label(access)).collect::<Vec<_>>(),
        &rule.kind.iter().map(|&kind| kind_label(kind)).collect::<Vec<_>>(),
    );
    let found = describe(
        &if rule.visibility.is_empty() { vec![] } else { vec![access_label(found.access)] },
        &if rule.kind.is_empty() { vec![] } else { vec![kind_label(found.kind)] },
    );
    let packages = rule.packages_as_configured().join("', '");
    let reason = rule.message.as_ref().map(|message| format!(": {message}")).unwrap_or_default();
    format!("Type '{name}' in package '{package}' must be {expected} (rule for '{packages}'), not {found}{reason}")
}

/// The access levels and kinds as a phrase, such as `a public record`, `an enum, interface or record` or
/// `package-private`.
fn describe(accesses: &[&str], kinds: &[&str]) -> String {
    let phrase = [alternatives(accesses), alternatives(kinds)].into_iter().filter(|part| !part.is_empty());
    let phrase = phrase.collect::<Vec<_>>().join(" ");
    if kinds.is_empty() {
        phrase
    } else if phrase.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("an {phrase}")
    } else {
        format!("a {phrase}")
    }
}

/// The words as alternatives: `a`, `a or b`, `a, b or c`.
fn alternatives(words: &[&str]) -> String {
    match words.split_last() {
        None => String::new(),
        Some((only, [])) => only.to_string(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

fn access_label(access: AccessModifier) -> &'static str {
    match access {
        AccessModifier::Public => "public",
        AccessModifier::Protected => "protected",
        AccessModifier::PackagePrivate => "package-private",
        AccessModifier::Private => "private",
    }
}

fn kind_label(kind: TypeKind) -> &'static str {
    match kind {
        TypeKind::Class => "class",
        TypeKind::Record => "record",
        TypeKind::Enum => "enum",
        TypeKind::Interface => "interface",
        TypeKind::Annotation => "annotation type",
    }
}
