//! R001: a redundant not-null constraint on a path parameter (GitHub issue #20). A path parameter is never null: a
//! request without the segment does not match the route. So `@NotNull` (`jakarta.validation.constraints` or
//! `javax.validation.constraints`, with or without arguments) on a method or constructor parameter annotated with
//! Quarkus REST's `@RestPath` or Jakarta REST's `@PathParam` (`jakarta.ws.rs` or `javax.ws.rs`) is reported:
//!
//! ```java
//! Item get(@RestPath @NotNull UUID id)
//! ```
//!
//! The templates in sight of a parameter are those of the `@Path` values of its method and of the type declaring the
//! method. The paths of enclosing types do not count: a nested type with `@Path` is a root resource of its own, and
//! one without is a sub-resource. A template out of sight may bind the parameter if the declaring type has no `@Path`
//! (a sub-resource, whose locator's path is out of sight), if the method has no `@Path` but its type extends or
//! implements another (the method may inherit `@Path` from the method it overrides), or if a `@Path` value in sight is
//! not a constant string: neither a literal, a text block nor a concatenation of plain literals (a constant, say).
//!
//! `@NotNull` is reported unless no template can bind the parameter: all `@Path` values are in sight and constant, the
//! parameter's name is known (the value of `@PathParam` or `@RestPath`, else the parameter's name for `@RestPath`),
//! and no template declares it. Then the parameter is injected as null, and the constraint is not redundant.
//!
//! `@NotEmpty` is reported only where the segment cannot be empty: all `@Path` values are in sight and constant, and
//! they declare the template of the parameter's name, without a regular expression. `{id}` matches at least one
//! character, `{id: .*}` may match none, and so may a template out of sight. `@NotBlank` is not reported: `{id}`
//! matches a blank segment such as `%20`.
//!
//! Not reported: methods of REST clients (types annotated with `@RegisterRestClient`, and the types nested in them),
//! where the constraint validates the caller's argument; fields, record components and bean parameters annotated with
//! `@RestPath` or `@PathParam`; and parameters that Quarkus REST binds to a path template by name, without
//! annotation.
//!
//! Fix: remove the annotation and the whitespace after it, and the single-type import of its name if the annotation is
//! the only use of the name in the file, comments included. An on-demand import stays, and so does the import of a
//! name that several redundant constraints use: fixing only one of them (a quick fix, or the others suppressed) must
//! not break the others. Formatting with `jtk` removes the then unused import.

use super::REGISTER_REST_CLIENT;
use super::shared::{
    annotation_value, in_annotated_type, is_annotation, path_annotation, path_param_annotation, path_param_name,
    string_value, templates,
};
use crate::lint::names::{imports, qualified_name, simple_name};
use crate::lint::tree::{Context, span_removal_range};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassDecl, K, MethodDecl, Tree, VarDecl};

const NOT_NULL: &[&str] = &["jakarta.validation.constraints.NotNull", "javax.validation.constraints.NotNull"];

const NOT_EMPTY: &[&str] = &["jakarta.validation.constraints.NotEmpty", "javax.validation.constraints.NotEmpty"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    if in_annotated_type(tree, &[REGISTER_REST_CLIENT], context) {
        return;
    }
    for (annotation, message) in redundant_constraints(method, context) {
        let mut edits = vec![removal(annotation, context)];
        edits.extend(import_removal(annotation, context));
        diagnostics
            .push(Diagnostic::new(Rule::RedundantPathParamConstraint, annotation.start, message).with_fix(edits));
    }
}

/// What the `@Path` values in sight tell about the template that binds a path parameter.
#[derive(Clone, Copy)]
enum Binding {
    /// Declared in sight, only by templates without a regular expression: the segment is never empty.
    NonEmpty,
    /// Declared in sight by a template with a regular expression, perhaps declared out of sight, or bound by a name
    /// that is not known: the segment may be empty.
    MaybeEmpty,
    /// Declared by no template: the parameter is null.
    Never,
}

/// The redundant constraint annotations on the path parameters of the method, with their messages.
fn redundant_constraints<'t>(method: &'t MethodDecl, context: &Context) -> Vec<(&'t Tree, &'static str)> {
    let unit = context.ancestors[0];
    let paths = paths_in_sight(method, context);
    let path_params =
        method.params.iter().filter_map(|param| Some((param, path_param_annotation(&param.mods.annotations, unit)?)));
    path_params
        .flat_map(|(param, path_param)| {
            redundant_annotations(param, binding(param, path_param, paths.as_deref(), context), unit)
        })
        .collect()
}

/// The constraint annotations of the parameter that the binding makes redundant, with their messages.
fn redundant_annotations<'t>(
    param: &'t VarDecl,
    binding: Binding,
    unit: &Tree,
) -> impl Iterator<Item = (&'t Tree, &'static str)> {
    param.mods.annotations.iter().filter_map(move |a| Some((a, redundancy(a, binding, unit)?)))
}

/// The `@Path` values in sight of the method's parameters: of the method and of the type declaring it. `None` if a
/// template out of sight may bind a parameter: the declaring type has no `@Path`, the method may inherit one, or a
/// value is not a constant string.
fn paths_in_sight(method: &MethodDecl, context: &Context) -> Option<Vec<String>> {
    let unit = context.ancestors[0];
    let K::Class(class) = &context.parent()?.kind else { return None };
    let class_path = path_annotation(&class.mods.annotations, unit)?;
    let method_path = path_annotation(&method.mods.annotations, unit);
    if method_path.is_none() && has_supertype(class) {
        return None;
    }
    [Some(class_path), method_path]
        .into_iter()
        .flatten()
        .map(|path| annotation_value(path).and_then(|value| string_value(value, context)))
        .collect()
}

/// Whether the type extends or implements another, whose methods its methods may override.
fn has_supertype(class: &ClassDecl) -> bool {
    class.extends.is_some() || !class.implements.is_empty()
}

/// How the parameter, bound to a path parameter by the annotation `path_param`, is bound by the templates of the
/// paths in sight (`None` if a template out of sight may bind it, and the binding is then `MaybeEmpty`).
fn binding(param: &VarDecl, path_param: &Tree, paths: Option<&[String]>, context: &Context) -> Binding {
    let (Some(paths), Some(name)) = (paths, path_param_name(path_param, param, context)) else {
        return Binding::MaybeEmpty;
    };
    let templates: Vec<_> = paths.iter().flat_map(|path| templates(path)).filter(|t| t.name == name).collect();
    if templates.is_empty() {
        Binding::Never
    } else if templates.iter().all(|t| t.regex.is_none()) {
        Binding::NonEmpty
    } else {
        Binding::MaybeEmpty
    }
}

/// The message if the annotation is a constraint that the binding makes redundant.
fn redundancy(annotation: &Tree, binding: Binding, unit: &Tree) -> Option<&'static str> {
    match binding {
        Binding::Never => None,
        _ if is_annotation(annotation, NOT_NULL, unit) => Some("Path parameter is never null: @NotNull is redundant"),
        Binding::NonEmpty if is_annotation(annotation, NOT_EMPTY, unit) => {
            Some("Path parameter is never empty: @NotEmpty is redundant")
        }
        _ => None,
    }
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
fn import_removal(annotation: &Tree, context: &Context) -> Option<Edit> {
    let K::Annotation { ty, .. } = &annotation.kind else { return None };
    let K::Ident(simple) = &ty.kind else { return None };
    let unit = context.ancestors[0];
    let imports = imports(unit);
    let import = imports.iter().find(|import| match &import.kind {
        K::Import { is_static: false, name } => {
            let name = qualified_name(name).unwrap_or_default();
            simple_name(&name) == simple && is_annotation(annotation, &[name.as_str()], unit)
        }
        _ => false,
    })?;
    if is_used_elsewhere(simple, ty, imports, context) {
        return None;
    }
    Some(Edit::new(span_removal_range(import.start..import.end, context.text), ""))
}

/// Whether the simple name is used other than by the type `ty` and the imports: as a name not qualified by a dot, or
/// in a comment.
fn is_used_elsewhere(simple: &str, ty: &Tree, imports: &[Tree], context: &Context) -> bool {
    let tokens = context.tokens();
    let in_import = |offset: usize| imports.iter().any(|i| i.start <= offset && offset < i.end);
    let qualified = |offset: usize| tokens.previous(offset).is_some_and(|dot| &context.text[dot] == ".");
    let used_in_code = tokens
        .in_range(0..context.text.len())
        .filter(|token| token.start != ty.start && !in_import(token.start) && !qualified(token.start))
        .any(|token| &context.text[token] == simple);
    used_in_code || tokens.comments().any(|comment| context.text[comment].contains(simple))
}
