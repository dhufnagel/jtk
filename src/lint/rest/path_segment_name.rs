//! R003: a literal segment of a `@Path` value that does not match the naming convention of the API (GitHub issue
//! #61), by default kebab-case:
//!
//! ```java
//! @Path("/serviceItems/{itemId}")    // reported: serviceItems
//! @Path("/service-items/{itemId}")   // ok
//! ```
//!
//! Checked: the value of `@Path` (`jakarta.ws.rs` or `javax.ws.rs`) on types and methods, if it is a constant string
//! (a literal, a text block or a concatenation of plain literals; other values, such as constants, are skipped). The
//! value is split into segments at the slashes outside templates, as the regular expression of `{id: .*/.*}` may
//! contain slashes. Empty segments (from leading, trailing or double slashes) and templates (`{itemId}`) are skipped,
//! and so are segments that mix literal text and a template (`v{version}`, `items.{format}`): which parts of them are
//! words of the name is unclear, so the rule leaves them alone rather than report `items.` for a format suffix. A `}`
//! without `{` is literal text, so `Bad}` is checked (and reported by the default pattern).
//!
//! Also skipped: values with escape sequences other than `\\` (such as `\t`, which no path needs), as their segments
//! cannot be shown as written.
//!
//! Each offending segment is reported once per occurrence, at its first character in the literal; in a literal with
//! `\\` (in a template's regular expression), a text block or a concatenation, at the start of the value. The message
//! shows the segment and the pattern. There is no fix: renaming a path changes the API. Not in the default set.
//!
//! Options: `pattern` (default `[a-z0-9]+(-[a-z0-9]+)*`), the regular expression that a segment must match as a whole;
//! `ignore-annotated` (default `["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`), the
//! annotations (qualified) of types whose paths, and the paths of whose methods and nested types, are not checked: a
//! REST client follows the conventions of the API it calls. The issue names this option `ignore-annotated-types`; it
//! is named `ignore-annotated` like the options of A002, C011 and R002 that also skip types by their annotations.

use super::shared::{annotation_value, in_annotated_type, mismatch, path_annotation, segments, string_value};
use crate::lint::options::NamePattern;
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
    if in_annotated_type(tree, &options.ignore_annotated, context) {
        return;
    }
    let Some(value) = path_annotation(annotations, context.ancestors[0]).and_then(annotation_value) else { return };
    let Some(path) = string_value(value, context) else { return };
    let literal_start = is_verbatim(value, &path, context).then_some(value.start + 1);
    let segments = segments(&path);
    let mismatches = segments.iter().filter(|(_, segment)| is_misnamed(segment, &options.pattern));
    for (start, segment) in mismatches {
        let offset = literal_start.map_or(value.start, |literal_start| literal_start + start);
        let message = mismatch("Path segment", segment, &options.pattern);
        diagnostics.push(Diagnostic::new(Rule::PathSegmentName, offset, message));
    }
}

/// Whether the value is a single literal whose content is the path as written, so that offsets in the path are
/// offsets in the literal: not a concatenation, a text block or a literal with `\\`.
fn is_verbatim(value: &Tree, path: &str, context: &Context) -> bool {
    matches!(value.kind, K::Literal(LitKind::String)) && context.text.get(value.start + 1..value.end - 1) == Some(path)
}

/// Whether the segment is literal text that breaks the pattern.
fn is_misnamed(segment: &str, pattern: &NamePattern) -> bool {
    is_literal(segment) && !pattern.matches(segment)
}

/// Whether the segment is literal text: not empty, and without a template (`{itemId}`, `v{version}`).
fn is_literal(segment: &str) -> bool {
    !segment.is_empty() && !segment.contains('{')
}
