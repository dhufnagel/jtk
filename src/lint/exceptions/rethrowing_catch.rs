//! E007: `catch` clause whose block only rethrows the caught exception, `catch (IOException e) { throw e; }` (PMD
//! AvoidRethrowingException, IntelliJ CaughtExceptionImmediatelyRethrown): without it, the exception propagates just
//! the same.
//!
//! As in IntelliJ and unlike PMD, a clause is not reported when a later `catch` of the same `try` may catch one of its
//! types, `catch (FileNotFoundException e) { throw e; } catch (IOException e) { ... }`: removing the clause would hand
//! the exception to that later clause. Later clauses that only rethrow themselves do not count. Without types, a later
//! type is taken to be possibly broader unless both are well-known JDK exceptions (`IOException`, `SQLException`,
//! `IllegalStateException`, ...) of which the later one is no superclass, or only the earlier one is such a JDK
//! exception: a type not among them, mostly one of the project, cannot be the superclass of a JDK exception. A simple
//! name counts as the JDK type through the imports (types of `java.lang` unless the file declares or imports a type of
//! that name); a class of the same package with the name of an exception imported on demand is mistaken for it.
//!
//! The fix removes the clause, or, when all clauses of the `try` only rethrow and it has neither resources nor
//! `finally`, the `try` around its block: the statements (with their lines) take the place of the `try` in a block or
//! `switch` if they declare nothing, otherwise the block stays (`{ ... }`, for formatting to keep or S018 to report).
//! It is safe when no other clause follows that does more than rethrow, otherwise unsafe, since the later types are
//! only known by name. Not with comments in the removed code.
//!
//! Overlaps: M010 also reports a second identical rethrowing clause, B020 a rethrown `catch (Exception e)`.

use std::ops::Range;

use super::only_throw;
use crate::lint::names::{declares_type, imports_simple_name, imports_type, qualified_name, simple_name};
use crate::lint::tree::{Context, span_removal_range, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{Catch, K, Tree};

/// JDK exceptions with their superclass, closed under superclasses.
const KNOWN_EXCEPTIONS: &[(&str, &str)] = &[
    ("java.lang.Throwable", ""),
    ("java.lang.Exception", "java.lang.Throwable"),
    ("java.lang.Error", "java.lang.Throwable"),
    ("java.lang.RuntimeException", "java.lang.Exception"),
    ("java.lang.InterruptedException", "java.lang.Exception"),
    ("java.lang.CloneNotSupportedException", "java.lang.Exception"),
    ("java.lang.ReflectiveOperationException", "java.lang.Exception"),
    ("java.lang.ClassNotFoundException", "java.lang.ReflectiveOperationException"),
    ("java.lang.IllegalAccessException", "java.lang.ReflectiveOperationException"),
    ("java.lang.InstantiationException", "java.lang.ReflectiveOperationException"),
    ("java.lang.NoSuchFieldException", "java.lang.ReflectiveOperationException"),
    ("java.lang.NoSuchMethodException", "java.lang.ReflectiveOperationException"),
    ("java.lang.reflect.InvocationTargetException", "java.lang.ReflectiveOperationException"),
    ("java.lang.ArithmeticException", "java.lang.RuntimeException"),
    ("java.lang.ClassCastException", "java.lang.RuntimeException"),
    ("java.lang.IllegalArgumentException", "java.lang.RuntimeException"),
    ("java.lang.NumberFormatException", "java.lang.IllegalArgumentException"),
    ("java.lang.IllegalStateException", "java.lang.RuntimeException"),
    ("java.lang.IndexOutOfBoundsException", "java.lang.RuntimeException"),
    ("java.lang.ArrayIndexOutOfBoundsException", "java.lang.IndexOutOfBoundsException"),
    ("java.lang.StringIndexOutOfBoundsException", "java.lang.IndexOutOfBoundsException"),
    ("java.lang.NullPointerException", "java.lang.RuntimeException"),
    ("java.lang.SecurityException", "java.lang.RuntimeException"),
    ("java.lang.UnsupportedOperationException", "java.lang.RuntimeException"),
    ("java.lang.AssertionError", "java.lang.Error"),
    ("java.lang.LinkageError", "java.lang.Error"),
    ("java.lang.VirtualMachineError", "java.lang.Error"),
    ("java.lang.OutOfMemoryError", "java.lang.VirtualMachineError"),
    ("java.lang.StackOverflowError", "java.lang.VirtualMachineError"),
    ("java.io.IOException", "java.lang.Exception"),
    ("java.io.EOFException", "java.io.IOException"),
    ("java.io.FileNotFoundException", "java.io.IOException"),
    ("java.io.UncheckedIOException", "java.lang.RuntimeException"),
    ("java.net.MalformedURLException", "java.io.IOException"),
    ("java.net.SocketException", "java.io.IOException"),
    ("java.net.UnknownHostException", "java.io.IOException"),
    ("java.net.URISyntaxException", "java.lang.Exception"),
    ("java.nio.file.FileSystemException", "java.io.IOException"),
    ("java.nio.file.NoSuchFileException", "java.nio.file.FileSystemException"),
    ("java.security.GeneralSecurityException", "java.lang.Exception"),
    ("java.security.NoSuchAlgorithmException", "java.security.GeneralSecurityException"),
    ("java.sql.SQLException", "java.lang.Exception"),
    ("java.text.ParseException", "java.lang.Exception"),
    ("java.time.DateTimeException", "java.lang.RuntimeException"),
    ("java.time.format.DateTimeParseException", "java.time.DateTimeException"),
    ("java.util.ConcurrentModificationException", "java.lang.RuntimeException"),
    ("java.util.NoSuchElementException", "java.lang.RuntimeException"),
    ("java.util.concurrent.CancellationException", "java.lang.IllegalStateException"),
    ("java.util.concurrent.CompletionException", "java.lang.RuntimeException"),
    ("java.util.concurrent.ExecutionException", "java.lang.Exception"),
    ("java.util.concurrent.TimeoutException", "java.lang.Exception"),
];

pub fn check(statement: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Try { resources, block, catches, finally } = &statement.kind else { return };
    let unit = context.ancestors[0];
    let rethrows: Vec<bool> = catches.iter().map(only_rethrows).collect();
    // The clauses that do more than rethrow, which would catch the exceptions of a removed clause.
    let handles = |index: usize| (index + 1..catches.len()).filter(|&j| !rethrows[j]);
    let reported: Vec<usize> = (0..catches.len())
        .filter(|&i| rethrows[i] && !handles(i).any(|j| may_catch(&catches[j], &catches[i], unit)))
        .collect();
    if reported.is_empty() {
        return;
    }
    let removes_try = reported.len() == catches.len() && resources.is_empty() && finally.is_none();
    let tokens = context.tokens();
    for &index in &reported {
        let catch = &catches[index];
        let diagnostic =
            Diagnostic::new(Rule::RethrowingCatch, catch.start, "'catch' clause only rethrows the caught exception");
        let diagnostic = if removes_try {
            match try_removal(statement, block, context) {
                Some(edits) => diagnostic.with_fix(edits),
                None => diagnostic,
            }
        } else {
            let previous_end = if index == 0 { block.end } else { catches[index - 1].block.end };
            let range = previous_end..catch.block.end;
            if tokens.has_comment(range.clone()) {
                diagnostic
            } else if handles(index).next().is_some() {
                diagnostic.with_unsafe_fix(vec![Edit::new(range, "")])
            } else {
                diagnostic.with_fix(vec![Edit::new(range, "")])
            }
        };
        diagnostics.push(diagnostic);
    }
}

/// Whether the clause's block is `throw e;` of its parameter `e`.
fn only_rethrows(catch: &Catch) -> bool {
    only_throw(catch)
        .is_some_and(|thrown| matches!(&strip_parens(thrown).kind, K::Ident(name) if *name == catch.param.name))
}

/// Whether the later clause may catch one of the earlier clause's types.
fn may_catch(later: &Catch, earlier: &Catch, unit: &Tree) -> bool {
    alternatives(earlier).any(|caught| alternatives(later).any(|broader| may_extend(caught, broader, unit)))
}

/// The types a clause catches.
fn alternatives(catch: &Catch) -> impl Iterator<Item = &Tree> {
    let single = if catch.union.is_empty() { catch.param.ty.as_deref() } else { None };
    catch.union.iter().chain(single)
}

/// Whether the type may be a subclass of the other.
fn may_extend(ty: &Tree, other: &Tree, unit: &Tree) -> bool {
    match (known_exception(ty, unit), known_exception(other, unit)) {
        (Some(ty), Some(other)) => is_subclass(ty, other),
        (Some(_), None) => false,
        (None, _) => true,
    }
}

/// The qualified name of the well-known JDK exception the type names.
fn known_exception(ty: &Tree, unit: &Tree) -> Option<&'static str> {
    let name = qualified_name(ty)?;
    let resolves = |qualified: &str| {
        if name.contains('.') {
            name == qualified
        } else if simple_name(qualified) != name {
            false
        } else if qualified.strip_prefix("java.lang.").is_some_and(|rest| !rest.contains('.')) {
            !declares_type(unit, &name) && !imports_simple_name(unit, &name)
        } else {
            imports_type(unit, &name, qualified)
        }
    };
    KNOWN_EXCEPTIONS.iter().map(|(qualified, _)| *qualified).find(|qualified| resolves(qualified))
}

/// Whether the known exception is the other or one of its subclasses.
fn is_subclass(exception: &str, other: &str) -> bool {
    let mut current = exception;
    while !current.is_empty() {
        if current == other {
            return true;
        }
        current = KNOWN_EXCEPTIONS.iter().find(|(name, _)| *name == current).map_or("", |(_, parent)| parent);
    }
    false
}

/// The edits that replace the `try` statement with its block's statements, or with the block if the statements cannot
/// take its place; `None` with comments outside the block.
fn try_removal(statement: &Tree, block: &Tree, context: &Context) -> Option<Vec<Edit>> {
    let tokens = context.tokens();
    if tokens.has_comment(statement.start..block.start) || tokens.has_comment(block.end..statement.end) {
        return None;
    }
    let K::Block { stmts, .. } = &block.kind else { return None };
    let in_statements =
        matches!(context.parent().map(|p| &p.kind), Some(K::Block { .. } | K::Switch { .. } | K::SwitchExpr { .. }));
    let declares = stmts.iter().any(|s| matches!(s.kind, K::Vars(_) | K::Var(_) | K::Class(_)));
    let text = context.text;
    let (start, end): (Range<usize>, Range<usize>) = if in_statements && !declares {
        (
            span_removal_range(statement.start..block.start + 1, text),
            span_removal_range(block.end - 1..statement.end, text),
        )
    } else {
        (statement.start..block.start, block.end..statement.end)
    };
    Some(vec![Edit::new(start, ""), Edit::new(end, "")])
}
