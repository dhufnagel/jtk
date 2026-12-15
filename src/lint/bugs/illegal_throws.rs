//! B021: declaring `throws RuntimeException`, `Error` or `Throwable` (Checkstyle IllegalThrows with its default
//! properties): it tells callers nothing about what can fail. B286 reports `throw new` of such types.
//!
//! The option `illegal-class-names` lists the reported types. A type matches by its name as written, also when
//! qualified with `java.lang`, as Checkstyle does: a same-named class imported or declared elsewhere is reported too.
//! The default follows Checkstyle, which allows `Exception`, as A010 reports `throws Exception`. An entry is reported
//! at its last dot, as Checkstyle does.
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

use super::illegal_catch::illegal_name;
use crate::lint::design::has_parameter_type;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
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
