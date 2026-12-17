//! L012: a single quote in the `MessageFormat` pattern of a log call, such as `Log.infov("Can't send {0}", id)`
//! (GitHub issue #60; IntelliJ IncorrectMessageFormat reports it for `MessageFormat.format`): `MessageFormat` takes
//! `'` as the start of a quoted section, drops it and prints the text up to the next single quote as is, so the
//! example logs `Cant send {0}`.
//!
//! Checks the `MessageFormat` style methods of JBoss Logging's `Logger` and Quarkus's `Log` (`infov` and the like, see
//! `shared::log_call`) with a constant pattern and at least one argument after it: without arguments, JBoss Logging
//! logs the pattern as is. Quotes written as `''` and sections that quote braces on purpose (`'{'`) are left alone;
//! a quoted argument element (`'{0}'`) is reported, as a value in quotation marks was surely meant and the message
//! shows `{0}` instead (see `shared::message_format` for the details). Reported at the first such quote, or at the
//! pattern if there is no fix.
//!
//! Safe fix: doubles the quotes, so that the message shows the text as written. It is offered if the pattern is one
//! string literal without escapes.
//!
//! `MessageFormat.format` itself and java.util.logging's `log(Level, String, Object...)` are not checked: the catalog
//! rows B129/B130 cover `MessageFormat` calls outside logging. In the default set, as GitHub issue #60 asks for files
//! that import `io.quarkus.logging.Log`: the rule only looks at JBoss Logging and Quarkus calls, so other files are
//! not affected.

use crate::lint::logging::shared::{Style, log_call, message_format, message_index};
use crate::lint::tree::{Context, constant_string, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

const MESSAGE: &str = "single quote in MessageFormat pattern is dropped and quotes the text up to the next one; write '' to \
                       print it";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(call) = log_call(tree, &context.ancestors, context) else { return };
    if call.style != Style::MessageFormat {
        return;
    }
    let mut ancestors = context.ancestors.clone();
    ancestors.push(tree);
    let index = message_index(&call, &ancestors, context);
    let Some((message, arguments)) = call.args[index..].split_first() else { return };
    if arguments.is_empty() {
        return;
    }
    let Some(pattern) = constant_string(message, context.text) else { return };
    let Some(quotes) = message_format(&pattern).map(|p| p.stray_quotes).filter(|q| !q.is_empty()) else { return };
    // Without escapes, the offsets in the pattern are those in the literal's source.
    let literal = strip_parens(message);
    let source = context.source(literal);
    let mappable = matches!(literal.kind, K::Literal(LitKind::String))
        && source.len() == pattern.len() + 2
        && source.starts_with('"')
        && !source.contains('\\');
    if !mappable {
        diagnostics.push(Diagnostic::new(Rule::UnescapedMessageFormatQuote, message.start, MESSAGE));
        return;
    }
    let content = literal.start + 1;
    let edits = quotes.iter().map(|&q| Edit::new(content + q..content + q + 1, "''".to_string())).collect();
    let diagnostic = Diagnostic::new(Rule::UnescapedMessageFormatQuote, content + quotes[0], MESSAGE);
    diagnostics.push(diagnostic.with_fix(edits));
}
