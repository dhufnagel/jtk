//! L004: the number of placeholders in a log message differs from the number of arguments, such as
//! `log.info("a={} b={}", a)` (IntelliJ LoggingPlaceholderCountMatchesArgumentCount, Picnic Slf4jLogStatement, PMD
//! InvalidLogMessageFormat): an argument is not logged, or a placeholder is printed as is.
//!
//! No fix. Checks the level methods (`info`, ...) of SLF4J and Log4j 2 loggers (see `shared::logger_api`; JBoss
//! Logging and Quarkus below) whose first argument is a string literal or a concatenation of them; calls with a
//! `Marker` first are left out. A placeholder escaped with a backslash (`\\{}`) does not count; messages with two
//! backslashes before a placeholder, Unicode or octal escapes are left out, as the APIs treat them differently.
//!
//! Also checks the formatting methods of JBoss Logging's `Logger` and Quarkus's static `io.quarkus.logging.Log`
//! (GitHub issue #60, see `shared::log_call`), each with its format style: `infof` and the like count the arguments
//! of the `String.format` specifiers (`%s`, `%2$s`; not `%%` and `%n`), `infov` and the like the `MessageFormat`
//! arguments (`{0}`, the highest index plus one); `infov` without arguments logs the pattern as is and is left out. A
//! throwable before the format is the logged exception and does not count. Invalid formats are left out, and so are
//! `MessageFormat` patterns with a stray single quote (L012 reports those: the quote hides the placeholders behind
//! it). Their plain methods (`info`) do not
//! format and are left out.
//!
//! A last argument that may be a throwable may be the logged exception rather than a placeholder's value, so the
//! count may be one less; only an argument whose type is locally known not to be a throwable (see `shared::kind`)
//! must have a placeholder. JBoss Logging formats a throwable among the arguments like any value, so there only a
//! last argument known to be a throwable may be one too many (L006 reports it). A single argument may also be an
//! `Object[]` holding the values, so a call with one argument is only checked if that argument's type is locally
//! known and no array.

use crate::lint::logging::shared::{Kind, Style, count_arguments, kind, log_call, message_index};
use crate::lint::tree::{Context, constant_string};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::Tree;

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(call) = log_call(tree, &context.ancestors, context) else { return };
    let mut ancestors = context.ancestors.clone();
    ancestors.push(tree);
    let index = message_index(&call, &ancestors, context);
    let Some((message, arguments)) = call.args[index..].split_first() else { return };
    // Without arguments, JBoss Logging logs a `MessageFormat` pattern as is.
    if call.style == Style::MessageFormat && arguments.is_empty() {
        return;
    }
    let Some(placeholders) = constant_string(message, context.text).and_then(|m| count_arguments(call.style, &m))
    else {
        return;
    };
    let count = arguments.len();
    let last = arguments.last().map(|a| kind(a, &ancestors, context));
    let accepted = match last {
        None => placeholders == 0,
        Some(Kind::Unknown) if count == 1 => true,
        Some(Kind::Other { array: true }) if count == 1 => true,
        Some(Kind::Other { .. }) => placeholders == count,
        // A throwable last is logged as the exception by SLF4J and Log4j 2, but not by JBoss Logging's formatting
        // methods: L006 reports that.
        Some(Kind::Throwable) => placeholders == count || placeholders + 1 == count,
        Some(Kind::Unknown) if call.style == Style::Braces => placeholders == count || placeholders + 1 == count,
        Some(Kind::Unknown) => placeholders == count,
    };
    if !accepted {
        let message = format!("{} but {}", plural(placeholders, "placeholder"), plural(count, "argument"));
        diagnostics.push(Diagnostic::new(Rule::PlaceholderCount, tree.start, message));
    }
}

fn plural(count: usize, noun: &str) -> String {
    match count {
        0 => format!("no {noun}s"),
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}
