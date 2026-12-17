//! Helpers shared by the JPA rules: recognising the annotations of Jakarta Persistence (and `javax.persistence`) and
//! reading their arguments.
//!
//! Annotations match as in [`has_annotation`]: by their qualified name, or by their simple name unless a single-type
//! import names another type so.

use crate::lint::names::{has_annotation, imports, qualified_name, type_import};
use jtk_parser::ast::{K, Tree};

/// The annotations, by simple name, of the classes whose instances the JPA provider creates and maps: entities,
/// embeddables and mapped superclasses.
pub(super) const PERSISTENT_TYPES: [&str; 3] = ["Entity", "Embeddable", "MappedSuperclass"];

/// The annotation of `PERSISTENT_TYPES` among the annotations, by simple name, if any.
pub(super) fn persistent_type(annotations: &[Tree], unit: &Tree) -> Option<&'static str> {
    PERSISTENT_TYPES.into_iter().find(|name| has_persistence_annotation(annotations, name, unit))
}

/// The packages of Jakarta Persistence and of its predecessor.
const NAMESPACES: [&str; 2] = ["jakarta.persistence", "javax.persistence"];

/// The qualified names of a Jakarta Persistence annotation or type in both packages: `Entity` is
/// `jakarta.persistence.Entity` and `javax.persistence.Entity`.
fn persistence(simple: &str) -> [String; 2] {
    NAMESPACES.map(|namespace| format!("{namespace}.{simple}"))
}

/// Whether one of the annotations is the Jakarta Persistence annotation of the simple name, in either package.
pub(super) fn has_persistence_annotation(annotations: &[Tree], simple: &str, unit: &Tree) -> bool {
    has_annotation(annotations, &persistence(simple), unit)
}

/// The Jakarta Persistence annotation of the simple name among the annotations, in either package.
pub(super) fn persistence_annotation<'t>(annotations: &'t [Tree], simple: &str, unit: &Tree) -> Option<&'t Tree> {
    annotations.iter().find(|a| has_persistence_annotation(std::slice::from_ref(a), simple, unit))
}

/// The package of Jakarta Persistence that the file uses, for the annotations a fix adds: `javax.persistence` if one
/// of the annotations is written with that qualified name or the file imports from it, else `jakarta.persistence`.
pub(super) fn namespace(annotations: &[Tree], unit: &Tree) -> &'static str {
    let javax = |name: &str| name.starts_with("javax.persistence.");
    let qualified = annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => qualified_name(ty).is_some_and(|name| javax(&name)),
        _ => false,
    });
    let imported = imports(unit).iter().filter_map(type_import).any(|(name, _)| javax(&format!("{name}.")));
    if qualified || imported { NAMESPACES[1] } else { NAMESPACES[0] }
}

/// The argument of the annotation named `name`, or for `value` also its single unnamed argument. `None` without one.
pub(super) fn argument<'t>(annotation: &'t Tree, name: &str) -> Option<&'t Tree> {
    let K::Annotation { args, .. } = &annotation.kind else { return None };
    args.iter().find_map(|arg| match &arg.kind {
        K::Assign { lhs, rhs, .. } => matches!(&lhs.kind, K::Ident(n) if n == name).then_some(&**rhs),
        _ => (name == "value").then_some(arg),
    })
}

/// The name of the constant an argument names, as `ORDINAL` in `EnumType.ORDINAL` or `ORDINAL`.
pub(super) fn constant_name(value: &Tree) -> Option<&str> {
    match &value.kind {
        K::Ident(name) | K::MemberSelect { name, .. } => Some(name),
        _ => None,
    }
}

/// Whether a file's text may declare an entity, embeddable or mapped superclass, which the JPA rules check: it
/// mentions one of their annotations. Spares the rules that need the whole project the cost of reading it.
pub fn may_declare_persistent_types(text: &str) -> bool {
    PERSISTENT_TYPES.iter().any(|name| text.contains(name))
}
