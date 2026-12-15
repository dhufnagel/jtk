//! R002: query parameter names that do not match the configured pattern (GitHub issue #19). The query parameters of
//! an API should follow one convention; this rule checks the names a client sees, not the Java names:
//!
//! ```java
//! List<Item> list(@RestQuery("page_size") int pageSize)
//! ```
//!
//! Reported at the name: the explicit name, the value of Quarkus REST's `@RestQuery` or Jakarta REST's `@QueryParam`
//! (`jakarta.ws.rs` or `javax.ws.rs`), if it is a constant string (literals and their concatenation, not constants)
//! that the option `pattern` does not match as a whole. Checked are the parameters of methods and constructors, and
//! the fields and record components of all types, which covers bean parameters (`@BeanParam`, or a type that Quarkus
//! REST binds without annotation): which types are bean parameters is not known within a file. The message shows the
//! name and the pattern. No fix: renaming a query parameter changes the API.
//!
//! Not reported: `@RestQuery` without value or with an empty one, which takes the Java name. Java names are the N
//! rules' concern (lower camel case for parameters, fields and record components), so only explicit names are
//! checked. Not checked either: setter methods annotated with `@QueryParam`, and the members of anonymous classes and
//! enum constant bodies. Types annotated with one of the option `ignore-annotated` (by qualified name), and the types
//! nested in them, are skipped: by default MicroProfile's `@RegisterRestClient`, since the API that a REST client
//! calls dictates its names. A bean parameter type that a REST client uses is still checked unless it is annotated
//! itself, and so are clients built with `RestClientBuilder` from an interface without the annotation.
//!
//! Options: `pattern` (default `[a-z][a-zA-Z0-9]*`, lower camel case), a regular expression that must match the whole
//! name, so the anchors of `^[a-z][a-zA-Z0-9]*$` are allowed but not needed; `ignore-annotated` (default
//! `["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`), named like the option of A002 and C011 that
//! also skips types by their annotations; a configured list replaces the default. Not in the default set.

use super::shared::{annotation_value, query_param_annotation};
use crate::lint::design::has_annotation;
use crate::lint::logging::shared::constant_string;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree, VarDecl};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let options = &context.options.query_param_name;
    let unit = context.ancestors[0];
    let mut class_and_enclosing = context.ancestors.iter().copied().chain([tree]).filter_map(|t| match &t.kind {
        K::Class(c) => Some(c),
        _ => None,
    });
    if class_and_enclosing.any(|c| has_annotation(&c.mods.annotations, &options.ignore_annotated, unit)) {
        return;
    }
    let members = class.members.iter().flat_map(|member| match &member.kind {
        K::Method(method) => method.params.as_slice(),
        K::Vars(fields) => fields.as_slice(),
        _ => &[],
    });
    let mut names: Vec<&Tree> =
        class.record_components.iter().chain(members).filter_map(|var| explicit_name(var, unit)).collect();
    // The declarators of `@RestQuery("a") int a, b;` share the annotation.
    names.dedup_by_key(|name| name.start);
    for name in names {
        let Some(value) = constant_string(name, context.text) else { continue };
        if value.is_empty() || options.pattern.matches(&value) {
            continue;
        }
        let pattern = options.pattern.as_configured();
        let message = format!("Query parameter name '{value}' does not match the pattern '{pattern}'");
        diagnostics.push(Diagnostic::new(Rule::QueryParamName, name.start, message));
    }
}

/// The explicit name that the `@RestQuery` or `@QueryParam` annotation of the variable gives it, if any.
fn explicit_name<'t>(var: &'t VarDecl, unit: &Tree) -> Option<&'t Tree> {
    annotation_value(query_param_annotation(&var.mods.annotations, unit)?)
}
