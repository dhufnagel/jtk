//! E008: `catch (IOException e) { throw new IOException(e); }`, the caught exception wrapped in a new instance of the
//! same type (PMD AvoidThrowingNewInstanceOfSameException): the wrapper adds nothing but a longer stack trace.
//!
//! As in PMD, the block must consist of the `throw` alone, the constructor's only argument must be the parameter, and
//! the types are compared by simple name; multi-catch clauses and anonymous subclasses are not reported. A message
//! (`new IOException("Reading failed", e)`) adds context and is not reported either.
//!
//! The unsafe fix rethrows the exception (`throw e;`, which E007 then reports): callers see the original exception,
//! possibly a subclass, with its own message and stack trace. Not with comments in the replaced expression.
//!
//! Overlaps: B286 also reports `throw new RuntimeException(e)` in `catch (RuntimeException e)`.

use super::only_throw;
use crate::lint::names::{qualified_name, simple_name};
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(statement: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Try { catches, .. } = &statement.kind else { return };
    for catch in catches.iter().filter(|c| c.union.is_empty()) {
        let Some(thrown) = only_throw(catch).map(strip_parens) else { continue };
        let K::NewClass { outer: None, ident, args, body: None, .. } = &thrown.kind else { continue };
        let [K::Ident(argument)] = args.iter().map(|a| &strip_parens(a).kind).collect::<Vec<_>>()[..] else {
            continue;
        };
        let Some(caught) = catch.param.ty.as_deref().and_then(qualified_name) else { continue };
        let Some(created) = qualified_name(ident) else { continue };
        if *argument != catch.param.name || simple_name(&caught) != simple_name(&created) {
            continue;
        }
        let message = format!(
            "Exception wrapped in a new '{}' like the caught one: rethrow it or add a message",
            simple_name(&created)
        );
        let diagnostic = Diagnostic::new(Rule::WrappedInSameException, thrown.start, message);
        diagnostics.push(if context.tokens().has_comment(thrown.start..thrown.end) {
            diagnostic
        } else {
            diagnostic.with_unsafe_fix(vec![Edit::new(thrown.start..thrown.end, catch.param.name.as_str())])
        });
    }
}
