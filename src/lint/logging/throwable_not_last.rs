//! L006: an exception passed to a log call before other arguments, such as `log.warn("x {}", e, id)` (Baseline
//! Slf4jThrowable): SLF4J and Log4j 2 only log the stack trace of a throwable that comes last.
//!
//! Checks the level methods (`info`, ...) of SLF4J and Log4j 2 loggers (see `shared::logger_api`; JBoss Logging and
//! Quarkus below); only arguments
//! locally known to be throwables count (see `shared::kind`): catch parameters, `new XException(...)`, variables of a
//! type named `...Exception`. Safe fix, as in Baseline: moves the exception to the end. It is offered only where the
//! result is surely meant: the message is a constant with one placeholder less than arguments (so the exception
//! took the place of a value), the arguments after the exception are known not to be throwables, and moving does not
//! reorder side effects (all moved arguments are names or literals) or comments.
//!
//! JBoss Logging's `Logger` and Quarkus's static `io.quarkus.logging.Log` (GitHub issue #60, see `shared::log_call`)
//! take the exception first instead: `Log.errorf(e, "failed %s", id)`. For their formatting methods (`infof`,
//! `infov` and the like) it reports a throwable among the format's arguments, as they format it like any value and
//! log no stack trace, if the format refers to one argument less than given (so the throwable took no specifier's
//! place). Safe fix: moves the exception before the format, if all other values are known not to be throwables and
//! the moved arguments are names or literals without comments between them. Their plain
//! methods (`error(Object, Throwable)`) take the exception last and are left out.

use crate::lint::logging::shared::{
    Kind, LogCall, Style, count_arguments, count_placeholders, kind, log_call, message_index,
};
use crate::lint::tree::{Context, constant_string, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(call) = log_call(tree, &context.ancestors, context) else { return };
    let mut ancestors = context.ancestors.clone();
    ancestors.push(tree);
    match call.style {
        Style::Braces if call.args.len() >= 3 => check_last(&call, &ancestors, context, diagnostics),
        Style::Printf | Style::MessageFormat => check_first(&call, &ancestors, context, diagnostics),
        _ => {}
    }
}

/// SLF4J and Log4j 2: the exception belongs last.
fn check_last(call: &LogCall, ancestors: &[&Tree], context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let kinds: Vec<Kind> = call.args.iter().map(|a| kind(a, ancestors, context)).collect();
    let last = kinds.len() - 1;
    let Some(index) = (1..last).find(|&i| kinds[i] == Kind::Throwable) else { return };
    let throwable = &call.args[index];
    let diagnostic = Diagnostic::new(Rule::ThrowableNotLast, throwable.start, "exception is not the last argument");
    let later = &call.args[index + 1..];
    let placeholders = constant_string(&call.args[0], context.text).and_then(|m| count_placeholders(&m));
    let fixable = placeholders == Some(call.args.len() - 2)
        && kinds[index + 1..].iter().all(|k| matches!(k, Kind::Other { .. }))
        && call.args[index..].iter().all(is_name_or_literal)
        && !context.tokens().has_comment(throwable.start..call.args[last].end);
    if !fixable {
        diagnostics.push(diagnostic);
        return;
    }
    // Each argument from the exception on takes the place of the one before, and the exception the last place.
    let source = |t: &Tree| context.source(t).to_string();
    let mut edits: Vec<Edit> =
        later.iter().zip(&call.args[index..]).map(|(from, to)| Edit::new(to.start..to.end, source(from))).collect();
    edits.push(Edit::new(call.args[last].start..call.args[last].end, source(throwable)));
    diagnostics.push(diagnostic.with_fix(edits));
}

/// Whether the expression is a name, a qualified name or a literal, whose evaluation has no side effects.
fn is_name_or_literal(tree: &Tree) -> bool {
    match &strip_parens(tree).kind {
        K::Ident(_) | K::Literal(_) => true,
        K::MemberSelect { expr, .. } => is_name_or_literal(expr),
        _ => false,
    }
}

/// JBoss Logging's `infof` and `infov`: the exception belongs first, before the format; among the format's arguments
/// it is formatted like any value.
fn check_first(call: &LogCall, ancestors: &[&Tree], context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    if message_index(call, ancestors, context) != 0 {
        return;
    }
    let Some((format, values)) = call.args.split_first() else { return };
    let arguments = constant_string(format, context.text).and_then(|f| count_arguments(call.style, &f));
    if arguments.is_none_or(|a| a + 1 != values.len()) {
        return;
    }
    let kinds: Vec<Kind> = values.iter().map(|v| kind(v, ancestors, context)).collect();
    let Some(index) = kinds.iter().position(|k| *k == Kind::Throwable) else { return };
    let throwable = &values[index];
    let diagnostic = Diagnostic::new(Rule::ThrowableNotLast, throwable.start, "exception is not the first argument");
    // The exception and the arguments before it, from the format on, each move one place to the right.
    let moved = &call.args[..=index + 1];
    let fixable = kinds.iter().enumerate().all(|(i, k)| i == index || matches!(k, Kind::Other { .. }))
        && moved.iter().all(is_name_or_literal)
        && !context.tokens().has_comment(format.start..throwable.end);
    if !fixable {
        diagnostics.push(diagnostic);
        return;
    }
    let source = |t: &Tree| context.source(t).to_string();
    let mut edits = vec![Edit::new(format.start..format.end, source(throwable))];
    edits.extend(moved.windows(2).map(|pair| Edit::new(pair[1].start..pair[1].end, source(&pair[0]))));
    diagnostics.push(diagnostic.with_fix(edits));
}
