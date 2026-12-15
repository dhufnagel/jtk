//! B021: declaring `throws RuntimeException`, `Error` or `Throwable` (Checkstyle IllegalThrows with its default
//! properties), or throwing one with `throw new RuntimeException(...)` (PMD AvoidThrowingRawExceptionTypes): it tells
//! callers nothing about what can fail.
//!
//! Both use the option `illegal-class-names` and match a type the same way, by its name as written, also when
//! qualified with `java.lang`, as Checkstyle does: a same-named class imported or declared elsewhere is reported too.
//! The default follows Checkstyle, which allows `Exception` unlike PMD, so `throw new Exception(...)` is reported only
//! if `Exception` is configured. Anonymous subclasses (`throw new RuntimeException() {}`) are reported, as are both
//! branches of `throw c ? new Error() : new RuntimeException()`. As in PMD, `throw e` of a variable is not reported;
//! neither is `outer.new Error()`, which creates an inner class, nor, unlike PMD, a `new` in the arguments, such as
//! the cause in `throw new IllegalStateException(new RuntimeException())`, which is not thrown. A `throw` is reported
//! at the start of the type's name, as PMD does, a `throws` entry at its last dot, as Checkstyle does.
//!
//! As in Checkstyle, the `throws` of `finalize` and of methods annotated with `@Override` (whose signature the
//! overridden method dictates) are not checked.
//!
//! Unlike Checkstyle, the `throws` of methods with a parameter of one of the types of the option
//! `ignore-parameter-types` are not checked either, since an API forces their `throws`: a helper that is passed
//! Mockito's `InvocationOnMock` and calls its `callRealMethod()` must declare `throws Throwable`. The option is named
//! like A010's and matches parameter types the same way: by qualified name, or by simple name unless a single-type
//! import names another type so; array and varargs parameters do not match. Unlike A010's, its default is empty, as
//! B021 follows Checkstyle's defaults.
//!
//! None of these exceptions applies to `throw` statements: an overridden method or an API dictates which exceptions a
//! method may declare, not which type it creates.

use super::illegal_catch::illegal_name;
use crate::lint::design::has_parameter_type;
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    if let K::Throw(expression) = &tree.kind {
        check_throw(expression, context, diagnostics);
        return;
    }
    let K::Method(method) = &tree.kind else { return };
    let text = context.text;
    let has_override = || {
        method.mods.annotations.iter().any(|a| {
            matches!(&a.kind, K::Annotation { ty, .. } if matches!(&text[ty.start..ty.end], "Override" | "java.lang.Override"))
        })
    };
    let options = &context.options.illegal_throws;
    if method.throws.is_empty()
        || method.name == "finalize"
        || has_override()
        || has_parameter_type(&method.params, &options.ignore_parameter_types, context.ancestors[0])
    {
        return;
    }
    for ty in &method.throws {
        if let Some(name) = illegal_name(ty, text, &options.illegal_class_names) {
            // Checkstyle reports a qualified name at its last dot.
            let dot = match &ty.kind {
                K::MemberSelect { .. } => {
                    context.tokens().in_range(ty.start..ty.end).filter(|t| &text[t.clone()] == ".").last()
                }
                _ => None,
            };
            let offset = dot.map_or(ty.start, |d| d.start);
            diagnostics.push(Diagnostic::new(Rule::IllegalThrows, offset, format!("Throwing '{name}' is not allowed")));
        }
    }
}

/// Reports `throw new X(...)` of an illegal type, wherever the statement is, and either `new` of a conditional.
fn check_throw(expression: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let expression = strip_parens(expression);
    if let K::Conditional { then, else_, .. } = &expression.kind {
        check_throw(then, context, diagnostics);
        check_throw(else_, context, diagnostics);
        return;
    }
    // Not `outer.new Error()`, which creates an inner class of `outer`.
    let K::NewClass { outer: None, ident, .. } = &expression.kind else { return };
    if let Some(name) = illegal_name(ident, context.text, &context.options.illegal_throws.illegal_class_names) {
        let message = format!("Throwing raw exception type '{name}'");
        diagnostics.push(Diagnostic::new(Rule::IllegalThrows, ident.start, message));
    }
}
