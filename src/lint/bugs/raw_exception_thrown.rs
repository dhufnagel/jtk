//! B286: throwing a raw exception type with `throw new RuntimeException(...)`, `Exception`, `Error` or `Throwable`
//! (PMD AvoidThrowingRawExceptionTypes): it tells callers nothing about what can fail.
//!
//! The option `illegal-class-names` lists the reported types, by default PMD's four. A type matches by its name as
//! written, also when qualified with `java.lang`, as in B020 and B021: a same-named class imported or declared
//! elsewhere is reported too. Anonymous subclasses (`throw new RuntimeException() {}`) are reported, as are both
//! branches of `throw c ? new Error() : new RuntimeException()` and the arms of `throw switch (...)`, as in PMD. As in
//! PMD, `throw e` of a variable is not reported; neither is `outer.new Error()`, which creates an inner class, nor,
//! unlike PMD, a `new` in the arguments, such as the cause in `throw new IllegalStateException(new RuntimeException())`,
//! which is not thrown. A violation is reported at the start of the type's name, as PMD does.
//!
//! B021 reports the same types in `throws` clauses; unlike it, B286 also checks overriding methods and `finalize`,
//! since an overridden method dictates which exceptions a method may declare, not which type it creates.

use super::illegal_catch::illegal_name;
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{CaseKind, K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Throw(expression) = &tree.kind else { return };
    check_thrown(expression, context, diagnostics);
}

/// Reports `new X(...)` of an illegal type that `expression` evaluates to: the expression itself, either branch of a
/// conditional or any result of a switch expression.
fn check_thrown(expression: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let expression = strip_parens(expression);
    match &expression.kind {
        K::Conditional { then, else_, .. } => {
            check_thrown(then, context, diagnostics);
            check_thrown(else_, context, diagnostics);
        }
        K::SwitchExpr { cases, .. } => {
            for case in cases {
                match case.body.as_deref() {
                    Some(body)
                        if case.kind == CaseKind::Rule && !matches!(body.kind, K::Block { .. } | K::Throw(_)) =>
                    {
                        check_thrown(body, context, diagnostics);
                    }
                    body => {
                        let mut yields = Vec::new();
                        case.stmts.iter().chain(body).for_each(|s| collect_yields(s, &mut yields));
                        yields.into_iter().for_each(|y| check_thrown(y, context, diagnostics));
                    }
                }
            }
        }
        // Not `outer.new Error()`, which creates an inner class of `outer`.
        K::NewClass { outer: None, ident, .. } => {
            let illegal = &context.options.raw_exception_thrown.illegal_class_names;
            if let Some(name) = illegal_name(ident, context.text, illegal) {
                let message = format!("Throwing raw exception type '{name}'");
                diagnostics.push(Diagnostic::new(Rule::RawExceptionThrown, ident.start, message));
            }
        }
        _ => {}
    }
}

/// Collects the values of the `yield` statements in `tree` that belong to the enclosing switch expression, not to a
/// nested one.
fn collect_yields<'t>(tree: &'t Tree, yields: &mut Vec<&'t Tree>) {
    match &tree.kind {
        K::Yield(value) => yields.push(value),
        K::SwitchExpr { .. } => {}
        _ => tree.for_each_child(&mut |child| collect_yields(child, yields)),
    }
}
