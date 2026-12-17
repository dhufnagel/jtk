//! X006: types with an annotation whose simple names do not match the name pattern configured for it, such as REST
//! clients that do not end in `Client` or config mappings that do not end in `Config` (GitHub issue #24).
//!
//! The option `rules` lists entries `{ annotation, name, reverse, message }`; each entry is checked on its own and
//! reported at the type's name:
//! - `annotation`: the annotation, by simple name (`RegisterRestClient`, matching every annotation so named) or by
//!   qualified name (`org.eclipse.microprofile.rest.client.inject.RegisterRestClient`, matching `@RegisterRestClient`
//!   only where an import, or the file's own package, resolves the simple name to it).
//! - `name`: a regular expression the simple name of every class, interface, enum, record or annotation type with
//!   the annotation, local ones too, must match as a whole (`.*Client`). An invalid pattern is an error of the
//!   configuration.
//! - `reverse`: whether the types whose names match must also have the annotation, `false` by default. These are
//!   the top-level and member types of every kind but annotation types, so an interface `FooClient` without
//!   `@RegisterRestClient` is reported. Skipped are local classes, which are no API, and member types of a type with
//!   the annotation, such as the groups of a `@ConfigMapping` interface, which take the annotation from it.
//! - `message`: an optional reason, appended to the message.
//!
//! Renaming a type is not a local change, so there is no fix. Without entries, the rule reports nothing; it is not in
//! the default set.

use crate::lint::names::annotation_matches_configured_name;
use crate::lint::options::AnnotatedTypeNameRule;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    for rule in &context.options.annotated_type_name.rules {
        let has = |mods: &Mods| {
            mods.annotations.iter().any(|a| annotation_matches_configured_name(a, &rule.annotation, unit))
        };
        let message = if has(&class.mods) {
            (!rule.name.matches(&class.name)).then(|| misnamed(&class.name, rule))
        } else {
            let checked = rule.reverse && class.kind != ClassKind::Annotation && !is_local(context);
            let enclosed = || context.ancestors.iter().any(|t| matches!(&t.kind, K::Class(outer) if has(&outer.mods)));
            (checked && rule.name.matches(&class.name) && !enclosed()).then(|| unannotated(&class.name, rule))
        };
        if let Some(message) = message {
            diagnostics.push(Diagnostic::new(Rule::AnnotatedTypeName, class.name_pos, message));
        }
    }
}

/// Whether the type is declared in a block or an anonymous class rather than in a compilation unit or type.
fn is_local(context: &Context) -> bool {
    !matches!(context.parent().map(|p| &p.kind), Some(K::CompilationUnit { .. } | K::Class(_)))
}

fn misnamed(name: &str, rule: &AnnotatedTypeNameRule) -> String {
    let message = format!(
        "Type '{name}' is annotated with @{} but does not match the name pattern '{}'",
        rule.annotation,
        rule.name.as_configured()
    );
    with_reason(message, rule)
}

fn unannotated(name: &str, rule: &AnnotatedTypeNameRule) -> String {
    let message = format!(
        "Type '{name}' matches the name pattern '{}' but is not annotated with @{}",
        rule.name.as_configured(),
        rule.annotation
    );
    with_reason(message, rule)
}

fn with_reason(message: String, rule: &AnnotatedTypeNameRule) -> String {
    match &rule.message {
        Some(reason) => format!("{message}: {reason}"),
        None => message,
    }
}
