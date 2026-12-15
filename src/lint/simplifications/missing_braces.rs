//! S001: control statement body without braces (Checkstyle NeedBraces, PMD ControlStatementBraces, Eclipse "Use
//! blocks"). `else if` is allowed.
//!
//! The fix keeps the comments behind the body on its line inside the braces, so that they still describe the
//! statement rather than the closing brace.

use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(statement: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let (keyword, bodies): (&str, [Option<&Tree>; 2]) = match &statement.kind {
        K::If { then, else_, .. } => ("if", [Some(then), else_.as_deref()]),
        K::While { body, .. } => ("while", [Some(body), None]),
        K::DoWhile { body, .. } => ("do", [Some(body), None]),
        K::For { body, .. } | K::ForEach { body, .. } => ("for", [Some(body), None]),
        _ => return,
    };
    for (index, body) in bodies.into_iter().enumerate() {
        let Some(body) = body else { continue };
        let is_else = index == 1;
        if matches!(body.kind, K::Block { .. }) || is_else && matches!(body.kind, K::If { .. }) {
            continue;
        }
        let (name, position) = match is_else {
            true => ("else", context.tokens().previous(body.start).map_or(statement.start, |t| t.start)),
            false => (keyword, statement.start),
        };
        let message = format!("'{name}' body without braces");
        diagnostics.push(Diagnostic::new(Rule::MissingBraces, position, message).with_fix(vec![braced(body, context)]));
    }
}

/// The edit that puts the body and the comments behind it on the same line in braces. After a line comment, the
/// closing brace goes on a line of its own.
fn braced(body: &Tree, context: &Context) -> Edit {
    let text = context.text;
    let line_end = text[body.end..].find('\n').map_or(text.len(), |i| body.end + i);
    let next_token = context.tokens().next(body.end).map_or(text.len(), |t| t.start);
    let trailing_end = context.tokens().comments_in(body.end..line_end.min(next_token)).last().map(|c| c.end);
    let Some(end) = trailing_end else {
        return Edit::new(body.start..body.end, format!("{{ {} }}", context.source(body)));
    };
    let content = &text[body.start..end];
    if text[..end].ends_with("*/") {
        return Edit::new(body.start..end, format!("{{ {content} }}"));
    }
    let line_start = text[..body.start].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = text[line_start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    Edit::new(body.start..end, format!("{{ {content}\n{indent}}}"))
}
