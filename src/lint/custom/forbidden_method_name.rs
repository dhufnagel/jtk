//! X005: method names that match a configured pattern, for naming conventions the N rules, with one pattern per
//! kind of element, cannot express, such as "lookups by id are called `get…`, searches `find…`" (GitHub issue #23).
//!
//! Reported at the method name: declarations whose name one of the regular expressions of the option `forbidden`
//! matches as a whole, as `{ pattern = "find(\\w*)ById", message = "use get…() for lookups by id" }` matches
//! `findUserById` and `findById` but not `findUserByIdOrNull`; anchors (`^…$`) are allowed but not needed. The
//! message is `Method name 'findUserById' is forbidden: ` followed by the `message` of the first matching entry, which
//! is required because the rule's own text cannot say why a name is forbidden.
//!
//! Skipped: constructors, methods annotated with `@Override` (their name is the supertype's), and methods annotated
//! with one of the option `ignore-annotated`, by qualified name, such as `jakarta.ws.rs.GET`. Methods that implement or
//! override one without `@Override` are reported, as are elements of annotation types and explicit record accessors.
//! Only methods are checked, not fields or types. Without `forbidden` entries, the rule reports nothing; it is not in
//! the default set.

use crate::lint::design::has_annotation;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let options = &context.options.forbidden_method_name;
    let annotations = &method.mods.annotations;
    let unit = context.ancestors[0];
    let is_override = |annotation: &Tree| {
        matches!(&annotation.kind, K::Annotation { ty, .. }
            if matches!(context.source(ty), "Override" | "java.lang.Override"))
    };
    if method.ret.is_none()
        || annotations.iter().any(is_override)
        || has_annotation(annotations, &options.ignore_annotated, unit)
    {
        return;
    }
    if let Some(forbidden) = options.forbidden.iter().find(|f| f.pattern.matches(&method.name)) {
        let message = format!("Method name '{}' is forbidden: {}", method.name, forbidden.message);
        diagnostics.push(Diagnostic::new(Rule::ForbiddenMethodName, method.name_pos, message));
    }
}
