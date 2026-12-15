//! R001: a redundant not-null constraint on a path parameter (GitHub issue #20). A path parameter is never null: a
//! request without the segment does not match the route. So `@NotNull` (`jakarta.validation.constraints` or
//! `javax.validation.constraints`, with or without arguments) on a method parameter annotated with Quarkus REST's
//! `@RestPath` or `@PathParam` (`jakarta.ws.rs` or `javax.ws.rs`) is reported:
//!
//! ```java
//! Item get(@RestPath @NotNull UUID id)
//! ```
//!
//! `@NotEmpty` is reported only where the segment cannot be empty: the `@Path` values of the method and its enclosing
//! classes are string literals and declare the template of the parameter's name (the value of `@PathParam` or
//! `@RestPath`, else the parameter's name) without a regular expression. `{id}` matches at least one character,
//! `{id: .*}` may match none, and a template not in sight (a sub-resource) may have a regular expression.
//! `@NotBlank` is not reported: `{id}` matches a blank segment such as `%20`.
//!
//! Not reported: methods of REST clients (interfaces annotated with `@RegisterRestClient`), where the constraint
//! validates the caller's argument; fields and bean parameters annotated with `@RestPath` or `@PathParam`; and
//! parameters that Quarkus REST binds to a path template by name, without annotation.
//!
//! Fix: remove the annotation and the whitespace after it, and the single-type import of its name if no other use of
//! the name remains in the file (an on-demand import stays).

use super::shared::{
    annotation_value, is_annotation, is_rest_client, path_annotation, path_param_annotation, path_param_name,
    string_value, templates,
};
use crate::lint::logging::shared::{imports, qualified_name};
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
/// the `@Path` values of the method and its enclosing classes are string literals, and they declare the template of
/// its name, without regular expression.
fn matches_non_empty(
    path_param: &Tree,
    param: &VarDecl,
    method: &MethodDecl,
    classes: &[&Tree],
    unit: &Tree,
    text: &str,
) -> bool {
    let Some(name) = path_param_name(path_param, param, text) else { return false };
    let annotations = classes
        .iter()
        .filter_map(|c| match &c.kind {
            K::Class(class) => Some(class.mods.annotations.as_slice()),
            _ => None,
        })
        .chain([method.mods.annotations.as_slice()]);
    let mut declared = false;
    for path in annotations.filter_map(|a| path_annotation(a, unit)) {
        let Some(value) = annotation_value(path).and_then(|v| string_value(v, text)) else { return false };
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

/// The edit that removes the single-type import of the annotation written with its simple name, if all uses of that
/// name in the file are redundant constraints. Only the first of them in the file removes it, so that the fixes of all
/// of them apply in one round.
fn import_removal(annotation: &Tree, unit: &Tree, context: &Context) -> Option<Edit> {
    let K::Annotation { ty, .. } = &annotation.kind else { return None };
    let K::Ident(simple) = &ty.kind else { return None };
    let import = imports(unit).iter().find(|import| match &import.kind {
        K::Import { is_static: false, name } => {
            let name = qualified_name(name);
            name.rsplit('.').next() == Some(simple) && is_annotation(annotation, &[name.as_str()], unit)
        }
        _ => false,
    })?;
    let redundant = redundant_in_file(unit, context.text);
    let named: Vec<&Tree> = redundant.iter().copied().filter(|a| last_name(a) == Some(simple.as_str())).collect();
    if named.first().is_none_or(|first| !std::ptr::eq(*first, annotation)) {
        return None;
    }
    let annotation_names: Vec<usize> = named.iter().filter_map(|a| annotation_type(a)).map(|t| t.end).collect();
    let imports = imports(unit);
    let used_otherwise = context.tokens().in_range(0..context.text.len()).any(|token| {
        &context.text[token.clone()] == simple
            && !imports.iter().any(|i| i.start <= token.start && token.end <= i.end)
            && !annotation_names.contains(&token.end)
    });
    if used_otherwise {
        return None;
    }
    let rest_of_line = &context.text[import.end..];
    let line_end = rest_of_line.find('\n').map_or(rest_of_line.len(), |i| i + 1);
    let end = if rest_of_line[..line_end].trim().is_empty() { import.end + line_end } else { import.end };
    Some(Edit::new(import.start..end, ""))
}

/// The type of an annotation.
fn annotation_type(annotation: &Tree) -> Option<&Tree> {
    match &annotation.kind {
        K::Annotation { ty, .. } => Some(ty),
        _ => None,
    }
}

/// The simple name of an annotation as written: `NotNull` for `@javax.validation.constraints.NotNull`.
fn last_name(annotation: &Tree) -> Option<&str> {
    match &annotation_type(annotation)?.kind {
        K::Ident(name) | K::MemberSelect { name, .. } => Some(name),
        _ => None,
    }
}

/// The redundant constraints of the whole file, in source order.
fn redundant_in_file<'t>(unit: &'t Tree, text: &str) -> Vec<&'t Tree> {
    fn walk<'t>(tree: &'t Tree, classes: &mut Vec<&'t Tree>, unit: &Tree, text: &str, found: &mut Vec<&'t Tree>) {
        match &tree.kind {
            K::Method(method) => {
                found.extend(redundant_constraints(method, classes, unit, text).into_iter().map(|r| r.0))
            }
            K::Class(_) => classes.push(tree),
            _ => {}
        }
        tree.for_each_child(&mut |child| walk(child, classes, unit, text, found));
        if matches!(tree.kind, K::Class(_)) {
            classes.pop();
        }
    }
    let mut found = Vec::new();
    walk(unit, &mut Vec::new(), unit, text, &mut found);
    found.sort_by_key(|a| a.start);
    found
}
