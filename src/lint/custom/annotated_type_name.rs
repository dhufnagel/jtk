//! X006: types with an annotation whose simple names do not match the name pattern configured for it, such as REST
//! clients that do not end in `Client` or config mappings that do not end in `Config` (GitHub issue #24).
//!
//! The option `rules` lists entries `{ annotation, name, reverse, message }`; each entry is checked on its own and
//! reported at the type's name:
//! - `annotation`: the annotation, by simple name (`RegisterRestClient`, matching every annotation so named) or by
//!   qualified name (`org.eclipse.microprofile.rest.client.inject.RegisterRestClient`, matching `@RegisterRestClient`
//!   unless a single-type import names another type so, as `has_annotation` matches the annotations of other options).
//! - `name`: a regular expression the simple name of every class, interface, enum, record or annotation type with
//!   the annotation, local ones too, must match as a whole (`.*Client`). An invalid pattern is an error of the
//!   configuration.
//! - `reverse`: whether the types whose names match must also have the annotation, `false` by default. These are
//!   the top-level and member types of every kind but annotation types, so an interface `FooClient` without
//!   `@RegisterRestClient` is reported. Skipped are local classes and their members, which are no API, and member
//!   types of a type with the annotation, such as the groups of a `@ConfigMapping` interface, which take the
//!   annotation from it. Classes count too, so test doubles such as `class FakeGreetingClient` are reported.
//! - `annotation` names that are not simple or qualified names, such as `""` or `"@Path"`, are errors of the
//!   configuration.
//! - `message`: an optional reason, appended to the message.
//!
//! Renaming a type is not a local change, so there is no fix. Without entries, the rule reports nothing; it is not in
//! the default set.

use crate::lint::names::refers_to_simple_or_qualified;
use crate::lint::options::AnnotatedTypeNameEntry;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    for entry in &context.options.annotated_type_name.rules {
        let annotation = entry.annotation.as_str();
        let has_annotation = |mods: &Mods| {
            mods.annotations.iter().any(|a| matches!(&a.kind, K::Annotation { ty, .. } if refers_to_simple_or_qualified(ty, &[annotation], unit)))
        };
        let message = if has_annotation(&class.mods) {
            (!entry.name.matches(&class.name)).then(|| misnamed(&class.name, entry))
        } else {
            let reverse_checked = entry.reverse && class.kind != ClassKind::Annotation && !is_local(context);
            let in_annotated_type =
                || context.ancestors.iter().any(|t| matches!(&t.kind, K::Class(outer) if has_annotation(&outer.mods)));
            (reverse_checked && entry.name.matches(&class.name) && !in_annotated_type())
                .then(|| unannotated(&class.name, entry))
        };
        if let Some(message) = message {
            diagnostics.push(Diagnostic::new(Rule::AnnotatedTypeName, class.name_pos, message));
        }
    }
}

/// Whether the type is declared in a block or an anonymous class, directly or as a member of such a type, rather
/// than being a top-level type or a member of one at any depth.
fn is_local(context: &Context) -> bool {
    !context.ancestors[1..].iter().all(|t| matches!(t.kind, K::Class(_)))
}

fn misnamed(name: &str, entry: &AnnotatedTypeNameEntry) -> String {
    let message = format!(
        "Type '{name}' is annotated with @{} but does not match the name pattern '{}'",
        entry.annotation.as_str(),
        entry.name.as_configured()
    );
    with_reason(message, entry)
}

fn unannotated(name: &str, entry: &AnnotatedTypeNameEntry) -> String {
    let message = format!(
        "Type '{name}' matches the name pattern '{}' but is not annotated with @{}",
        entry.name.as_configured(),
        entry.annotation.as_str()
    );
    with_reason(message, entry)
}

fn with_reason(message: String, entry: &AnnotatedTypeNameEntry) -> String {
    match &entry.message {
        Some(reason) => format!("{message}: {reason}"),
        None => message,
    }
}
