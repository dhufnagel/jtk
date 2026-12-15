//! I003: a static import such as `import static java.lang.Math.max;` (Checkstyle AvoidStaticImport): the member
//! reads as if it were declared in the class.
//!
//! The option `excludes` names members (`java.lang.Math.max`) and classes (`org.hamcrest.Matchers.*`) that may be
//! imported statically. As in Checkstyle, a member matches only its own import, and a class matches the on-demand
//! import of the class and the imports of its single members, but not of members of its nested classes.

use super::{imported_name, last_dot};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(import: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    if matches!(import.kind, K::Import { is_static: true, .. }) {
        let name = imported_name(import, context.text);
        let excludes = &context.options.avoid_static_import.excludes;
        if excludes.iter().any(|exclude| is_excluded(&name, exclude.trim())) {
            return;
        }
        let message = format!("Using a static member import should be avoided - {name}");
        diagnostics.push(Diagnostic::new(Rule::StaticImport, last_dot(import, context), message));
    }
}

/// Whether the statically imported `name` is the excluded member or class, or a member of the excluded class.
fn is_excluded(name: &str, exclude: &str) -> bool {
    name == exclude
        || exclude.strip_suffix(".*").is_some_and(|class| {
            name.strip_prefix(class)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|member| !member.is_empty() && !member.contains('.'))
        })
}
