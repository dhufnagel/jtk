//! M023: a local variable closed in a `finally` block instead of by try-with-resources (PMD UseTryWithResources,
//! IntelliJ TryFinallyCanBeTryWithResources, Eclipse "explicitly closed AutoCloseable"), Java 7.
//!
//! Reported: a `try` without resources whose `finally` block calls `r.close()` (also as `if (r != null) r.close()`)
//! on a local variable `r` declared before the `try` in the same block. Without a classpath it is unknown whether the
//! type is `AutoCloseable`: the pattern itself, a `close()` without arguments in `finally`, stands for it. Fields and
//! parameters are left out, as they would need the Java 9 form `try (r)` and to be effectively final.
//!
//! Fix: `R r = open(); try { use(r); } finally { r.close(); }` becomes `try (R r = open()) { use(r); }`, keeping
//! the declared type and modifiers (not forcing `var` as the issue's example shows). Only when the declaration of
//! the single variable with an initializer directly precedes the `try`, the `finally` block does nothing but close
//! it, the variable is neither assigned in the `try` block nor named in a `catch` clause or after the `try`, and no
//! comment is in the declaration, between it and the `try` or in the removed `finally`. Safe without `catch`
//! clauses and with a declared type known to be `AutoCloseable` (common JDK streams, readers, writers, channels,
//! JDBC resources and a few more, by simple name), as the issue asks; unsafe otherwise: other types may only have a
//! `close()` method (StAX's `XMLStreamReader`), which does not compile as a resource, and `catch` clauses (they stay)
//! would also catch the exceptions of opening and closing the resource, and run after it is closed. In both cases an
//! exception of `close()` no longer replaces one of the `try` block but is added to it as suppressed, which is the
//! point of the construct.

use crate::lint::modernization::enhanced_switch::statements;
use crate::lint::modernization::identical_catch::assigns;
use crate::lint::names::{qualified_name, simple_name};
use crate::lint::tree::{Context, occurs_as_word, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree, VarDecl};

pub fn check(statement: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Try { resources, block, catches, finally: Some(finally) } = &statement.kind else { return };
    let K::Block { stmts: finally_statements, .. } = &finally.kind else { return };
    let Some(parent) = context.parent() else { return };
    let K::Block { stmts: siblings, .. } = &parent.kind else { return };
    if !resources.is_empty() {
        return;
    }
    let Some(index) = siblings.iter().position(|s| std::ptr::eq(s, statement)) else { return };
    let before = &siblings[..index];
    let closed = finally_statements.iter().filter_map(closed_variable).find_map(|name| {
        let declaration = before.iter().rev().find(|s| declared(s, name).is_some())?;
        Some((name, declaration))
    });
    let Some((name, declaration)) = closed else { return };
    let message = format!("{name} is closed in finally: use try-with-resources");
    let diagnostic = Diagnostic::new(Rule::TryWithResources, statement.start, message);
    let text = context.text;
    let body_end = catches.last().map_or(block.end, |c| c.block.end);
    let removed_finally = body_end..finally.end;
    let fixable = before.last().is_some_and(|d| std::ptr::eq(d, declaration))
        && declared(declaration, name).is_some_and(|v| v.init.is_some())
        && matches!(&declaration.kind, K::Vars(vars) if vars.len() == 1)
        && matches!(statements(finally_statements).as_slice(), [only] if closed_variable(only) == Some(name))
        && !assigns(block, name)
        && !catches.iter().any(|c| occurs_as_word(name, &text[c.start..c.block.end]))
        && !occurs_as_word(name, &text[statement.end..parent.end])
        && !context.tokens().has_comment(declaration.start..statement.start)
        && !context.tokens().has_comment(removed_finally.clone());
    if !fixable {
        diagnostics.push(diagnostic);
        return;
    }
    let resource = context.source(declaration).trim_end_matches(';').trim_end();
    let try_end = statement.start + "try".len();
    let edits = vec![
        Edit::new(declaration.start..statement.start, ""),
        Edit::new(try_end..try_end, format!(" ({resource})")),
        Edit::new(removed_finally, ""),
    ];
    let is_safe = catches.is_empty() && declared(declaration, name).is_some_and(is_known_auto_closeable);
    diagnostics.push(if is_safe { diagnostic.with_fix(edits) } else { diagnostic.with_unsafe_fix(edits) });
}

/// The variable a statement of a `finally` block closes: `r.close();` or `if (r != null) r.close();`, also with
/// braces or `null != r`.
fn closed_variable(statement: &Tree) -> Option<&str> {
    match &statement.kind {
        K::ExprStmt(expression) => {
            let K::MethodInvocation { select, args, .. } = &expression.kind else { return None };
            let K::MemberSelect { expr, name } = &select.kind else { return None };
            let K::Ident(variable) = &expr.kind else { return None };
            (name == "close" && args.is_empty()).then_some(variable.as_str())
        }
        K::If { cond, then, else_: None } => {
            let K::Binary { op, lhs, rhs } = &strip_parens(cond).kind else { return None };
            let is_null = |t: &Tree| matches!(t.kind, K::Literal(LitKind::Null));
            let checked = match (&lhs.kind, &rhs.kind) {
                (K::Ident(name), _) if is_null(rhs) => name,
                (_, K::Ident(name)) if is_null(lhs) => name,
                _ => return None,
            };
            let closed = match &then.kind {
                K::Block { stmts, .. } => match statements(stmts).as_slice() {
                    [only] => closed_variable(only)?,
                    _ => return None,
                },
                _ => closed_variable(then)?,
            };
            (op == "!=" && closed == checked).then_some(closed)
        }
        _ => None,
    }
}

/// The local variable named `name` that the statement declares.
fn declared<'t>(statement: &'t Tree, name: &str) -> Option<&'t VarDecl> {
    let K::Vars(vars) = &statement.kind else { return None };
    vars.iter().find(|v| v.name == name)
}

/// Whether the variable's declared type is one of the common JDK types that are `AutoCloseable`, by simple name:
/// streams, readers and writers (but not StAX's `XMLStreamReader` and the like, which only have a `close()`), channels,
/// JDBC resources and a few more. Other types, and `var`, are unknown without a classpath.
fn is_known_auto_closeable(variable: &VarDecl) -> bool {
    const TYPES: &[&str] = &[
        "AutoCloseable",
        "Closeable",
        "Connection",
        "Statement",
        "PreparedStatement",
        "CallableStatement",
        "ResultSet",
        "Scanner",
        "Socket",
        "ServerSocket",
        "ZipFile",
        "JarFile",
        "RandomAccessFile",
        "Formatter",
        "PrintStream",
        "Stream",
        "DirectoryStream",
        "FileSystem",
        "WatchService",
    ];
    const SUFFIXES: &[&str] = &["InputStream", "OutputStream", "Reader", "Writer", "Channel"];
    let Some(name) = variable.ty.as_deref().and_then(qualified_name) else { return false };
    let name = simple_name(&name);
    !name.starts_with("XML") && (TYPES.contains(&name) || SUFFIXES.iter().any(|suffix| name.ends_with(suffix)))
}
