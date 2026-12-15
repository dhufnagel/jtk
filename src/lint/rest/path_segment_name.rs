//! R003: a literal segment of a `@Path` value that does not match the naming convention of the API (GitHub issue
//! #61), by default kebab-case:
//!
//! ```java
//! @Path("/serviceItems/{itemId}")    // reported: serviceItems
//! @Path("/service-items/{itemId}")   // ok
//! ```
//!
//! Checked: the value of `@Path` (`jakarta.ws.rs` or `javax.ws.rs`) on types and methods, if it is a constant string
//! (a literal or a concatenation of literals; other values, such as constants, are skipped). The value is split into
//! segments at the slashes outside templates, as the regular expression of `{id: .*/.*}` may contain slashes. Empty
//! segments (from leading, trailing or double slashes) and templates (`{itemId}`) are skipped, and so are segments
//! that mix literal text and a template (`v{version}`, `items.{format}`): which parts of them are words of the name
//! is unclear, so the rule leaves them alone rather than report `items.` for a format suffix.
//!
//! Also skipped: values with escape sequences other than `\\` (such as `\t`, which no path needs) and text blocks, as
//! their segments cannot be shown as written. A `}` without `{` is literal text.
//!
//! Each offending segment is reported once per occurrence, at its first character in the literal; in a literal with
//! `\\` (in a template's regular expression) or a concatenation, at the start of the value. There is no fix: renaming
//! a path changes the API. Not in the default set.
//!
//! Options: `pattern` (default `[a-z0-9]+(-[a-z0-9]+)*`), the regular expression that a segment must match as a whole;
//! `ignore-annotated-types` (default `["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`), the
//! annotations (qualified) of types whose paths, and the paths of whose methods and nested types, are not checked: a
//! REST client follows the conventions of the API it calls.

use super::shared::{annotation_value, path_annotation};
use crate::lint::design::has_annotation;
use crate::lint::logging::shared::constant_string;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let annotations = match &tree.kind {
        K::Class(class) => &class.mods.annotations,
        K::Method(method) => &method.mods.annotations,
        _ => return,
    };
    let options = &context.options.path_segment_name;
    let unit = context.ancestors[0];
    let ignored = context.ancestors.iter().copied().chain([tree]).any(|t| match &t.kind {
        K::Class(class) => has_annotation(&class.mods.annotations, &options.ignore_annotated_types, unit),
        _ => false,
    });
    if ignored {
        return;
    }
    let Some(value) = path_annotation(annotations, unit).and_then(annotation_value) else { return };
    let Some(path) = constant_string(value, context.text) else { return };
    // `constant_string` turns escape sequences other than `\\` into spaces: the segments would not be the source's.
    if context.source(value).replace(r"\\", "").contains('\\') {
        return;
    }
    // Offsets in `path` are offsets in the literal only if it is a single literal without escape sequences.
    let verbatim = matches!(value.kind, K::Literal(LitKind::String))
        && context.text.get(value.start + 1..value.end - 1) == Some(path.as_str());
    for (start, segment) in segments(&path) {
        if segment.is_empty() || segment.contains(['{', '}']) || options.pattern.matches(segment) {
            continue;
        }
        let offset = if verbatim { value.start + 1 + start } else { value.start };
        let message = format!("Path segment '{segment}' does not match pattern '{}'", options.pattern.as_str());
        diagnostics.push(Diagnostic::new(Rule::PathSegmentName, offset, message));
    }
}

/// The segments of the path with their offsets: the parts between slashes outside templates, whose regular
/// expressions may contain slashes and nested braces (`{id: \d{3}}`).
fn segments(path: &str) -> Vec<(usize, &str)> {
    let mut segments = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in path.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = (depth - 1).max(0),
            '/' if depth == 0 => {
                segments.push((start, &path[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    segments.push((start, &path[start..]));
    segments
}
