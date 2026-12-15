//! R002: query parameter names that do not match the configured pattern (GitHub issue #19). The query parameters of
//! an API should follow one convention; this rule checks the names a client sees, not the Java names:
//!
//! ```java
//! List<Item> list(@RestQuery("page_size") int pageSize)
//! ```
//!
//! Reported at the name: the explicit name, the value of Quarkus REST's `@RestQuery` or Jakarta REST's `@QueryParam`
//! (`jakarta.ws.rs` or `javax.ws.rs`), if it is a constant string (a literal, a text block or a concatenation of plain
//! literals, not a constant) that the option `pattern` does not match as a whole. Checked are the parameters of methods
//! and constructors, methods (setters annotated with `@QueryParam`), and the fields and record components of all
//! types, which covers bean parameters (`@BeanParam`, or a type that Quarkus REST binds without annotation): which
//! types are bean parameters is not known within a file. The message shows the name, with line terminators escaped
//! (`'page_size\n'` from a text block whose closing delimiter is on its own line), and the pattern. No fix: renaming a
//! query parameter changes the API.
//!
//! Not reported: `@RestQuery` without value or with an empty one, which takes the Java name. Java names are the N
//! rules' concern (lower camel case for parameters, fields and record components), so only explicit names are
//! checked. Not checked either: values with escape sequences other than `\\` (as in R003, they could not be shown as
//! written), and the members of anonymous classes and enum constant bodies. Types annotated with one of the option
//! `ignore-annotated` (by qualified name), and the types nested in them, are skipped: by default MicroProfile's
//! `@RegisterRestClient`, since the API that a REST client calls dictates its names. A bean parameter type that a
//! REST client uses is still checked unless it is annotated itself, and so are clients built with `RestClientBuilder`
//! from an interface without the annotation.
//!
//! Options: `pattern` (default `[a-z][a-zA-Z0-9]*`, lower camel case), a regular expression that must match the whole
//! name, so the anchors of `^[a-z][a-zA-Z0-9]*$` are allowed but not needed; `ignore-annotated` (default
//! `["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`), named like the option of A002 and C011 that
//! also skips types by their annotations; a configured list replaces the default. Not in the default set.

use super::shared::{annotation_value, in_annotated_type, mismatch, query_param_annotation, string_value};
use crate::lint::options::NamePattern;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, K, Tree, VarDecl};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let options = &context.options.query_param_name;
    if in_annotated_type(tree, &options.ignore_annotated, context) {
        return;
    }
    let names = explicit_names(class, context.ancestors[0]);
    let values = names.into_iter().filter_map(|name| Some((name, string_value(name, context)?)));
    let mismatches = values.filter(|(_, value)| is_misnamed(value, &options.pattern));
    for (name, value) in mismatches {
        let message = mismatch("Query parameter name", &value, &options.pattern);
        diagnostics.push(Diagnostic::new(Rule::QueryParamName, name.start, message));
    }
}

/// Whether the explicit name breaks the pattern; an empty one takes the Java name.
fn is_misnamed(name: &str, pattern: &NamePattern) -> bool {
    !name.is_empty() && !pattern.matches(name)
}

/// The explicit names that the `@RestQuery` and `@QueryParam` annotations of the class's members give, each once:
/// the declarators of `@RestQuery("a") int a, b;` share the annotation.
fn explicit_names<'t>(class: &'t ClassDecl, unit: &Tree) -> Vec<&'t Tree> {
    let mut names: Vec<&Tree> = member_annotations(class)
        .filter_map(|annotations| annotation_value(query_param_annotation(annotations, unit)?))
        .collect();
    names.dedup_by_key(|name| name.start);
    names
}

/// The annotations of the record components, fields, method and constructor parameters, and methods of the class.
fn member_annotations(class: &ClassDecl) -> impl Iterator<Item = &[Tree]> {
    let variables = class.record_components.iter().chain(class.members.iter().flat_map(member_variables));
    let methods = class.members.iter().filter_map(|member| match &member.kind {
        K::Method(method) => Some(method.mods.annotations.as_slice()),
        _ => None,
    });
    variables.map(|var| var.mods.annotations.as_slice()).chain(methods)
}

/// The variables a member declares: a method's parameters, or the declarators of fields.
fn member_variables(member: &Tree) -> &[VarDecl] {
    match &member.kind {
        K::Method(method) => &method.params,
        K::Vars(fields) => fields,
        _ => &[],
    }
}
