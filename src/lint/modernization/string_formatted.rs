//! M038: `String.format("...", args)` instead of `"...".formatted(args)` (Modernizer, Picnic StringRules Formatted):
//! since Java 15, `formatted` formats with the string itself as the format, and `String.format` only calls it. In the
//! default set, as GitHub issue #39 asks.
//!
//! Reports calls of `String.format` (also written `java.lang.String.format`; not if `String` is another type of the
//! file or imported) whose first argument is a string literal or text block, possibly in parentheses. Unlike
//! Modernizer and Picnic, a format of any other expression (a variable, a cast, a concatenation) is not reported:
//! `s.formatted(a)` reads as if `s` were formatted rather than used as the format, and a concatenation or cast would
//! need parentheses. Calls with a `Locale` first are not reported, as `formatted` has no such overload, and neither
//! are calls of a statically imported `format(...)`, whose fix would also have to drop the import.
//!
//! Safe fix: `"...".formatted(args)`, with the literal and the arguments as written but without parentheses around
//! the literal. There is no fix if a comment is in `String.format(`, in those parentheses or between the format and
//! the next argument (or the closing parenthesis).

use crate::lint::logging::shared::is_java_lang_string;
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return };
    let K::MemberSelect { expr: qualifier, name } = &select.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    let Some(format) = args.first() else { return };
    let literal = strip_parens(format);
    let is_format_call = name == "format" && type_args.is_empty();
    let has_literal_format = matches!(literal.kind, K::Literal(LitKind::String));
    if !is_format_call || !has_literal_format || !is_java_lang_string(qualifier, unit) {
        return;
    }
    let Some(rest) = arguments_start(format, context) else { return };
    let tokens = context.tokens();
    let has_comment = tokens.has_comment(select.start..literal.start) || tokens.has_comment(literal.end..rest);
    let diagnostic = Diagnostic::new(Rule::StringFormatted, tree.start, "String.format instead of formatted");
    diagnostics.push(if has_comment {
        diagnostic
    } else {
        diagnostic
            .with_fix(vec![Edit::new(select.start..literal.start, ""), Edit::new(literal.end..rest, ".formatted(")])
    });
}

/// Where the arguments after the format start: after the comma and the white space following it, or at the closing
/// parenthesis if there are none.
fn arguments_start(format: &Tree, context: &Context) -> Option<usize> {
    let next = context.tokens().next(format.end)?;
    if &context.text[next.clone()] != "," {
        return Some(next.start);
    }
    let after = &context.text[next.end..];
    Some(next.end + after.len() - after.trim_start().len())
}
