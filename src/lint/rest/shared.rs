//! Helpers shared by the REST rules: recognising the annotations of Jakarta REST (and `javax.ws.rs`) and Quarkus REST
//! on parameters and types, reading their values, and the segments and templates of `@Path` values.
//!
//! Annotations match as in [`has_annotation`]: by their qualified name, or by their simple name unless a single-type
//! import names another type so.

use crate::lint::Edit;
use crate::lint::names::{has_annotation, imports, qualified_name, simple_name};
use crate::lint::options::NamePattern;
use crate::lint::tree::{Context, constant_string, span_removal_range, strip_parens};
use jtk_parser::ast::{ClassDecl, K, LitKind, Tree, VarDecl};

const REST_PATH: &str = "org.jboss.resteasy.reactive.RestPath";

/// The annotations that bind a path parameter: Quarkus REST's `@RestPath` and Jakarta REST's `@PathParam`.
const PATH_PARAMS: &[&str] = &[REST_PATH, "jakarta.ws.rs.PathParam", "javax.ws.rs.PathParam"];

/// The annotations that bind a query parameter: Quarkus REST's `@RestQuery` and Jakarta REST's `@QueryParam`.
const QUERY_PARAMS: &[&str] =
    &["org.jboss.resteasy.reactive.RestQuery", "jakarta.ws.rs.QueryParam", "javax.ws.rs.QueryParam"];

const PATHS: &[&str] = &["jakarta.ws.rs.Path", "javax.ws.rs.Path"];

const TEXT_BLOCK_DELIMITER: &str = "\"\"\"";

/// Whether the annotation is one of the names (qualified).
pub(super) fn is_annotation(annotation: &Tree, names: &[&str], unit: &Tree) -> bool {
    has_annotation(std::slice::from_ref(annotation), names, unit)
}

/// Whether the tree, if it is a type, or a type enclosing it is annotated with one of the names (qualified).
pub(super) fn in_annotated_type<S: AsRef<str>>(tree: &Tree, names: &[S], context: &Context) -> bool {
    let unit = context.ancestors[0];
    context.ancestors.iter().copied().chain([tree]).any(|t| match &t.kind {
        K::Class(class) => has_annotation(&class.mods.annotations, names, unit),
        _ => false,
    })
}

/// The annotation among the annotations that binds a path parameter (`@RestPath`, `@PathParam`), if any.
pub(super) fn path_param_annotation<'t>(annotations: &'t [Tree], unit: &Tree) -> Option<&'t Tree> {
    annotations.iter().find(|a| is_annotation(a, PATH_PARAMS, unit))
}

/// The annotation among the annotations that binds a query parameter (`@RestQuery`, `@QueryParam`), if any.
pub(super) fn query_param_annotation<'t>(annotations: &'t [Tree], unit: &Tree) -> Option<&'t Tree> {
    annotations.iter().find(|a| is_annotation(a, QUERY_PARAMS, unit))
}

/// The `@Path` annotation among the annotations, if any.
pub(super) fn path_annotation<'t>(annotations: &'t [Tree], unit: &Tree) -> Option<&'t Tree> {
    annotations.iter().find(|a| is_annotation(a, PATHS, unit))
}

/// The name of the path parameter that the parameter binds with its annotation `@RestPath` or `@PathParam`: the
/// annotation's value, or the parameter's name if `@RestPath` has none or an empty one. `None` if the value is not a
/// [`string_value`], or is missing or empty for `@PathParam`.
pub(super) fn path_param_name(annotation: &Tree, param: &VarDecl, context: &Context) -> Option<String> {
    let value = match annotation_value(annotation) {
        Some(value) => string_value(value, context)?,
        None => String::new(),
    };
    if value.is_empty() {
        is_annotation(annotation, &[REST_PATH], context.ancestors[0]).then(|| param.name.clone())
    } else {
        Some(value)
    }
}

/// The value of an annotation: its single unnamed argument, or the argument named `value`. `None` without one.
pub(super) fn annotation_value(annotation: &Tree) -> Option<&Tree> {
    let K::Annotation { args, .. } = &annotation.kind else { return None };
    args.iter().find_map(|arg| match &arg.kind {
        K::Assign { lhs, rhs, .. } => matches!(&lhs.kind, K::Ident(name) if name == "value").then_some(&**rhs),
        _ => Some(arg),
    })
}

/// The value of a constant string: a string literal, a text block, or a concatenation of string literals. `None` for
/// other values (such as constants) and for values with escape sequences other than `\\` (such as `\t` or a line
/// continuation), whose text could not be shown as written.
pub(super) fn string_value(value: &Tree, context: &Context) -> Option<String> {
    if has_escape_sequence(context.source(value)) {
        return None;
    }
    text_block(strip_parens(value), context).or_else(|| constant_string(value, context.text))
}

fn has_escape_sequence(source: &str) -> bool {
    source.replace(r"\\", "").contains('\\')
}

/// The value of a text block without escape sequences other than `\\`: its lines without the incidental indentation
/// and the trailing whitespace. `None` if the tree is not a text block.
fn text_block(literal: &Tree, context: &Context) -> Option<String> {
    if !matches!(literal.kind, K::Literal(LitKind::String)) {
        return None;
    }
    let content = context.source(literal).strip_prefix(TEXT_BLOCK_DELIMITER)?.strip_suffix(TEXT_BLOCK_DELIMITER)?;
    let (_, content) = content.split_once('\n')?;
    let lines: Vec<&str> = content.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let indentation = significant_lines(&lines).map(|line| line.len() - line.trim_start().len()).min()?;
    let stripped: Vec<&str> = lines.iter().map(|line| line.get(indentation..).unwrap_or("").trim_end()).collect();
    Some(stripped.join("\n").replace(r"\\", "\\"))
}

/// The lines of a text block that determine its incidental indentation: the non-blank ones, and the last one, which
/// ends with the closing delimiter.
fn significant_lines<'a>(lines: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    let last = lines.len() - 1;
    lines.iter().enumerate().filter(move |(i, line)| *i == last || !line.trim().is_empty()).map(|(_, line)| *line)
}

/// The message for a name that does not match the pattern, with the name's line terminators and other control
/// characters escaped (a text block may end with a line terminator).
pub(super) fn mismatch(kind: &str, name: &str, pattern: &NamePattern) -> String {
    format!("{kind} '{}' does not match the pattern '{}'", name.escape_debug(), pattern.as_configured())
}

/// A template of a `@Path` value: `{id}` or `{id: [0-9]+}`.
pub(super) struct Template<'a> {
    pub(super) name: &'a str,
    /// The regular expression the segment must match, if any.
    pub(super) regex: Option<&'a str>,
}

/// The templates of a `@Path` value, in order.
pub(super) fn templates(path: &str) -> Vec<Template<'_>> {
    delimiters(path)
        .into_iter()
        .filter_map(|delimiter| match delimiter {
            Delimiter::Template(content) => Some(template(&path[content])),
            Delimiter::Slash(_) => None,
        })
        .collect()
}

fn template(content: &str) -> Template<'_> {
    match content.split_once(':') {
        Some((name, regex)) => Template { name: name.trim(), regex: Some(regex.trim()) },
        None => Template { name: content.trim(), regex: None },
    }
}

/// The segments of a `@Path` value with their offsets: the parts between the slashes outside templates.
pub(super) fn segments(path: &str) -> Vec<(usize, &str)> {
    let slashes: Vec<usize> = delimiters(path)
        .into_iter()
        .filter_map(|delimiter| match delimiter {
            Delimiter::Slash(offset) => Some(offset),
            Delimiter::Template(_) => None,
        })
        .collect();
    let starts = std::iter::once(0).chain(slashes.iter().map(|slash| slash + 1));
    let ends = slashes.iter().copied().chain([path.len()]);
    starts.zip(ends).map(|(start, end)| (start, &path[start..end])).collect()
}

/// What delimits the parts of a `@Path` value.
enum Delimiter {
    /// A slash outside templates, at the offset.
    Slash(usize),
    /// A template, with the range of its content between the braces.
    Template(std::ops::Range<usize>),
}

/// The delimiters of a `@Path` value, in order. A template's regular expression may contain slashes and nested
/// braces (`{id: \d{3}}`); a `}` without `{` is literal text, and an unclosed `{` takes the rest of the value.
fn delimiters(path: &str) -> Vec<Delimiter> {
    let mut delimiters = Vec::new();
    let mut depth = 0;
    let mut content_start = 0;
    for (i, c) in path.char_indices() {
        match c {
            '{' if depth == 0 => {
                content_start = i + 1;
                depth = 1;
            }
            '{' => depth += 1,
            '}' if depth == 1 => {
                delimiters.push(Delimiter::Template(content_start..i));
                depth = 0;
            }
            '}' if depth > 1 => depth -= 1,
            '/' if depth == 0 => delimiters.push(Delimiter::Slash(i)),
            _ => {}
        }
    }
    delimiters
}

/// The edit that removes the single-type import of the annotation written with its simple name, if the annotation is
/// the only use of the name in the file, comments included (Javadoc may link to it); `a.b.NotNull` does not use it.
/// Where several annotations use it, the import stays: fixing one of them alone (a quick fix, or another one
/// suppressed) must not leave the others without their import. Formatting removes the unused import afterwards.
pub(super) fn import_removal(annotation: &Tree, context: &Context) -> Option<Edit> {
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

/// The record components of the class, the declarators of its fields, and the parameters of its methods and
/// constructors.
pub(super) fn class_variables(class: &ClassDecl) -> impl Iterator<Item = &VarDecl> {
    let members = class.members.iter().flat_map(|member| match &member.kind {
        K::Method(method) => method.params.as_slice(),
        K::Vars(fields) => fields.as_slice(),
        _ => &[],
    });
    class.record_components.iter().chain(members)
}
