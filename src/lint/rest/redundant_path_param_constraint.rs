//! R001: a redundant not-null constraint on a path parameter (GitHub issue #20). A path parameter is never null: a
//! request without the segment does not match the route. So `@NotNull` (`jakarta.validation.constraints` or
//! `javax.validation.constraints`, with or without arguments) on a method or constructor parameter annotated with
//! Quarkus REST's `@RestPath` or Jakarta REST's `@PathParam` (`jakarta.ws.rs` or `javax.ws.rs`) is reported:
//!
//! ```java
//! Item get(@RestPath @NotNull UUID id)
//! ```
//!
//! `@NotEmpty` is reported only where the segment cannot be empty: the `@Path` values of the method and its enclosing
//! classes are constant strings and declare the template of the parameter's name (the value of `@PathParam` or
//! `@RestPath`, else the parameter's name) without a regular expression. `{id}` matches at least one character,
//! `{id: .*}` may match none, and a template not in sight (a sub-resource) may have a regular expression.
//! `@NotBlank` is not reported: `{id}` matches a blank segment such as `%20`.
//!
//! Not reported: methods of REST clients (interfaces annotated with `@RegisterRestClient`), where the constraint
//! validates the caller's argument; fields, record components and bean parameters annotated with `@RestPath` or
//! `@PathParam`; and parameters that Quarkus REST binds to a path template by name, without annotation.
//!
//! Fix: remove the annotation and the whitespace after it, and the single-type import of its name if the annotation is
//! the only use of the name in the file, comments included. An on-demand import stays, and so does the import of a
//! name that several redundant constraints use: fixing only one of them (a quick fix, or the others suppressed) must
//! not break the others. Formatting with `jtk` removes the then unused import.

use super::shared::{
    annotation_value, is_annotation, is_rest_client, path_annotation, path_param_annotation, path_param_name, templates,
};
use crate::lint::logging::shared::{constant_string, imports, qualified_name};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, MethodDecl, Tree, VarDecl};

const NOT_NULL: &[&str] = &["jakarta.validation.constraints.NotNull", "javax.validation.constraints.NotNull"];

const NOT_EMPTY: &[&str] = &["jakarta.validation.constraints.NotEmpty", "javax.validation.constraints.NotEmpty"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let unit = context.ancestors[0];
    let classes: Vec<&Tree> = context.ancestors.iter().copied().filter(|a| matches!(a.kind, K::Class(_))).collect();
    for (annotation, message) in redundant_constraints(method, &classes, unit, context.text) {
        let mut edits = vec![removal(annotation, context)];
        edits.extend(import_removal(annotation, unit, context));
        diagnostics
            .push(Diagnostic::new(Rule::RedundantPathParamConstraint, annotation.start, message).with_fix(edits));
    }
}

/// The redundant constraint annotations on the path parameters of the method, enclosed by the classes (outermost
/// first), with their messages.
fn redundant_constraints<'t>(
    method: &'t MethodDecl,
    classes: &[&Tree],
    unit: &Tree,
    text: &str,
) -> Vec<(&'t Tree, &'static str)> {
    if classes.iter().any(|c| matches!(&c.kind, K::Class(class) if is_rest_client(class, unit))) {
        return Vec::new();
    }
    let mut redundant = Vec::new();
    for param in &method.params {
        let Some(path_param) = path_param_annotation(param, unit) else { continue };
        for annotation in &param.mods.annotations {
            if is_annotation(annotation, NOT_NULL, unit) {
                redundant.push((annotation, "Path parameter is never null: @NotNull is redundant"));
            } else if is_annotation(annotation, NOT_EMPTY, unit)
                && matches_non_empty(path_param, param, method, classes, unit, text)
            {
                redundant.push((annotation, "Path parameter is never empty: @NotEmpty is redundant"));
            }
        }
    }
    redundant
}

/// Whether the parameter, bound to a path parameter by the annotation `path_param`, only matches non-empty segments:
/// the `@Path` values of the method and its enclosing classes are constant strings, and they declare the template of
/// its name, without regular expression.
fn matches_non_empty(
    path_param: &Tree,
    param: &VarDecl,
    method: &MethodDecl,
    classes: &[&Tree],
    unit: &Tree,
    text: &str,
) -> bool {
    let Some(name) = path_param_name(path_param, param, unit, text) else { return false };
    let annotations = classes
        .iter()
        .filter_map(|c| match &c.kind {
            K::Class(class) => Some(class.mods.annotations.as_slice()),
            _ => None,
        })
        .chain([method.mods.annotations.as_slice()]);
    let mut declared = false;
    for path in annotations.filter_map(|a| path_annotation(a, unit)) {
        let Some(value) = annotation_value(path).and_then(|v| constant_string(v, text)) else { return false };
        for template in templates(&value).iter().filter(|t| t.name == name) {
            if template.regex.is_some() {
                return false;
            }
            declared = true;
        }
    }
    declared
}

/// The edit that removes the annotation and the whitespace after it.
fn removal(annotation: &Tree, context: &Context) -> Edit {
    let tokens = context.tokens();
    let next = tokens.next(annotation.end).map_or(context.text.len(), |t| t.start);
    let end = tokens.comments_in(annotation.end..next).next().map_or(next, |c| c.start);
    Edit::new(annotation.start..end, "")
}

/// The edit that removes the single-type import of the annotation written with its simple name, if the annotation is
/// the only use of the name in the file, comments included (Javadoc may link to it); `a.b.NotNull` does not use it.
/// Where several redundant constraints use it, the import stays: fixing one of them alone (a quick fix, or another
/// one suppressed) must not leave the others without their import. Formatting removes the unused import afterwards.
fn import_removal(annotation: &Tree, unit: &Tree, context: &Context) -> Option<Edit> {
    let K::Annotation { ty, .. } = &annotation.kind else { return None };
    let K::Ident(simple) = &ty.kind else { return None };
    let imports = imports(unit);
    let import = imports.iter().find(|import| match &import.kind {
        K::Import { is_static: false, name } => {
            let name = qualified_name(name);
            name.rsplit('.').next() == Some(simple) && is_annotation(annotation, &[name.as_str()], unit)
        }
        _ => false,
    })?;
    let tokens = context.tokens();
    let in_import = |offset: usize| imports.iter().any(|i| i.start <= offset && offset < i.end);
    let qualified = |offset: usize| tokens.previous(offset).is_some_and(|dot| &context.text[dot] == ".");
    let used_otherwise = tokens
        .in_range(0..context.text.len())
        .filter(|token| token.start != ty.start && !in_import(token.start) && !qualified(token.start))
        .any(|token| &context.text[token] == simple)
        || tokens.comments().any(|comment| context.text[comment].contains(simple.as_str()));
    if used_otherwise {
        return None;
    }
    let rest_of_line = &context.text[import.end..];
    let line_end = rest_of_line.find('\n').map_or(rest_of_line.len(), |i| i + 1);
    let end = if rest_of_line[..line_end].trim().is_empty() { import.end + line_end } else { import.end };
    Some(Edit::new(import.start..end, ""))
}
