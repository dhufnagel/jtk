//! M038: `String.format("...", args)` instead of `"...".formatted(args)` (Modernizer, Picnic StringRules Formatted):
//! since Java 15, `formatted` formats with the string itself as the format, and `String.format` only calls it.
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
    if name != "format"
        || !type_args.is_empty()
        || !matches!(strip_parens(format).kind, K::Literal(LitKind::String))
        || !is_java_lang_string(qualifier, unit)
    {
        return;
    }
    let literal = strip_parens(format);
    let tokens = context.tokens();
    // The comma after the format with the white space after it, or nothing before the closing parenthesis.
    let Some(next) = tokens.next(format.end) else { return };
    let rest = if &context.text[next.clone()] == "," {
        let after = &context.text[next.end..];
        next.end + after.len() - after.trim_start().len()
    } else {
        next.start
    };
    let diagnostic = Diagnostic::new(Rule::StringFormatted, tree.start, "String.format instead of formatted");
    diagnostics.push(if tokens.has_comment(select.start..literal.start) || tokens.has_comment(literal.end..rest) {
        diagnostic
    } else {
        diagnostic
            .with_fix(vec![Edit::new(select.start..literal.start, ""), Edit::new(literal.end..rest, ".formatted(")])
    });
}
