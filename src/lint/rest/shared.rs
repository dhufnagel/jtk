//! Helpers shared by the REST rules: recognising the annotations of Jakarta REST (and `javax.ws.rs`) and Quarkus REST
//! on parameters and types, reading their values, and the templates of `@Path` values.
//!
//! Annotations match as in [`has_annotation`]: by their qualified name, or by their simple name unless a single-type
//! import names another type so.

use crate::lint::design::has_annotation;
use jtk_parser::ast::{ClassDecl, K, LitKind, Tree, VarDecl};

/// The annotations that bind a path parameter: Quarkus REST's `@RestPath` and `@PathParam`.
const PATH_PARAMS: &[&str] =
    &["org.jboss.resteasy.reactive.RestPath", "jakarta.ws.rs.PathParam", "javax.ws.rs.PathParam"];

const PATHS: &[&str] = &["jakarta.ws.rs.Path", "javax.ws.rs.Path"];

const REST_CLIENTS: &[&str] = &["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"];

/// Whether the annotation is one of the names (qualified).
pub(super) fn is_annotation(annotation: &Tree, names: &[&str], unit: &Tree) -> bool {
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    has_annotation(std::slice::from_ref(annotation), &names, unit)
}

/// The annotation of the parameter that binds it to a path parameter (`@RestPath`, `@PathParam`), if any.
pub(super) fn path_param_annotation<'t>(param: &'t VarDecl, unit: &Tree) -> Option<&'t Tree> {
    param.mods.annotations.iter().find(|a| is_annotation(a, PATH_PARAMS, unit))
}

/// The name of the path parameter that the parameter binds with its annotation `@RestPath` or `@PathParam`: the
/// annotation's value, or the parameter's name if `@RestPath` has none or an empty one. `None` if the value is not a
/// plain string literal.
pub(super) fn path_param_name(annotation: &Tree, param: &VarDecl, text: &str) -> Option<String> {
    match annotation_value(annotation) {
        None => Some(param.name.clone()),
        Some(value) => string_value(value, text).map(|v| if v.is_empty() { param.name.clone() } else { v }),
    }
}

/// Whether the type is a REST client: an interface annotated with MicroProfile's `@RegisterRestClient`. Clients built
/// with `RestClientBuilder` from an interface without the annotation are not recognised.
pub(super) fn is_rest_client(class: &ClassDecl, unit: &Tree) -> bool {
    class.mods.annotations.iter().any(|a| is_annotation(a, REST_CLIENTS, unit))
}

/// The `@Path` annotation among the annotations, if any.
pub(super) fn path_annotation<'t>(annotations: &'t [Tree], unit: &Tree) -> Option<&'t Tree> {
    annotations.iter().find(|a| is_annotation(a, PATHS, unit))
}

/// The value of an annotation: its single unnamed argument, or the argument named `value`. `None` without one.
pub(super) fn annotation_value(annotation: &Tree) -> Option<&Tree> {
    let K::Annotation { args, .. } = &annotation.kind else { return None };
    args.iter().find_map(|arg| match &arg.kind {
        K::Assign { lhs, rhs, .. } => matches!(&lhs.kind, K::Ident(name) if name == "value").then_some(&**rhs),
        _ => Some(arg),
    })
}

/// The value of a string literal without escapes (`None` for others and for text blocks).
pub(super) fn string_value(tree: &Tree, text: &str) -> Option<String> {
    let K::Literal(LitKind::String) = tree.kind else { return None };
    let content = text[tree.start..tree.end].strip_prefix('"')?.strip_suffix('"')?;
    (!content.contains('\\') && !content.starts_with('"')).then(|| content.to_string())
}

/// A template of a `@Path` value: `{id}` or `{id: [0-9]+}`.
pub(super) struct Template<'a> {
    pub name: &'a str,
    /// The regular expression the segment must match, if any.
    pub regex: Option<&'a str>,
}

/// The templates of a `@Path` value, in order. Braces in a template's regular expression nest (`{id: \d{3}}`).
pub(super) fn templates(path: &str) -> Vec<Template<'_>> {
    let mut templates = Vec::new();
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        let mut depth = 0;
        let Some(close) = rest[open..].find(|c| {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            depth == 0
        }) else {
            break;
        };
        let content = &rest[open + 1..open + close];
        let (name, regex) = match content.split_once(':') {
            Some((name, regex)) => (name, Some(regex.trim())),
            None => (content, None),
        };
        templates.push(Template { name: name.trim(), regex });
        rest = &rest[open + close + 1..];
    }
    templates
}
