//! S165: `opt.get()` in a lambda that `opt` itself calls with its value (Error Prone UnnecessaryOptionalGet):
//! `opt.map(x -> opt.get().name())` is `opt.map(x -> x.name())`.
//!
//! Reported is `opt.get()` or `opt.orElseThrow()` (for `OptionalInt`, `OptionalLong` and `OptionalDouble`
//! `getAsInt()`, ... and `orElseThrow()`) in the body of the one-parameter lambda passed to `opt.map`, `flatMap`,
//! `filter`, `ifPresent` or as the first argument to `ifPresentOrElse` (only the last two for the primitive
//! optionals), expression or block body. `or`, `orElseGet` and `orElseThrow(...)` take lambdas without parameters.
//!
//! Without type information, `opt` must be a simple name declared in the file as a local variable, parameter or field
//! of type `java.util.Optional` (or the primitive optionals), not with `var`; a call on `this.opt` or a method's result
//! is not reported. The `get` must refer to the same declaration as the receiver (no local variable of that name in
//! the lambda hides the field); a `get` in a class body inside the lambda is not reported, as an inherited member may
//! hide either name. Nor is a lambda reported whose parameter or receiver is assigned in its body, whose parameter
//! has the name of the receiver, or a `get` that belongs to a lambda of an inner call on the same receiver (that call
//! reports it).
//!
//! Fix: the lambda parameter in place of the call. It is safe for a local variable or parameter, which the lambda
//! captures effectively final, and unsafe for a field, which a method called in the lambda (or another thread) may
//! change before the `get`. No fix if the parameter is unnamed (`_`) or explicitly typed (its type may be a supertype
//! of the value's), or if the call contains a comment.

use super::shared_batch3::{class_name, declared_type, is_assigned_in, is_local_variable, refers_to};
use crate::lint::tree::{Context, for_each_descendant, path_to};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree, VarDecl};

/// The optional types, the methods that pass their value to a lambda, and the methods that return the value.
const OPTIONALS: &[(&str, &[&str], &[&str])] = &[
    ("Optional", &["map", "flatMap", "filter", "ifPresent", "ifPresentOrElse"], &["get", "orElseThrow"]),
    ("OptionalInt", &["ifPresent", "ifPresentOrElse"], &["getAsInt", "orElseThrow"]),
    ("OptionalLong", &["ifPresent", "ifPresentOrElse"], &["getAsLong", "orElseThrow"]),
    ("OptionalDouble", &["ifPresent", "ifPresentOrElse"], &["getAsDouble", "orElseThrow"]),
];

/// A call `receiver.method(param -> ...)` of a method that some optional type passes its value to the lambda in.
struct OptionalLambda<'t> {
    receiver: &'t str,
    method: &'t str,
    param: &'t VarDecl,
    lambda: &'t Tree,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(OptionalLambda { receiver, method, param, lambda }) = optional_lambda(tree) else { return };
    let ancestors = &context.ancestors;
    let Some(declared) = declared_type(tree, ancestors, receiver, context) else { return };
    let Some(class) = class_name(declared, context) else { return };
    let optional = OPTIONALS.iter().find(|(name, methods, _)| {
        methods.contains(&method) && refers_to(&class, &format!("java.util.{name}"), ancestors, context)
    });
    let Some(&(_, _, getters)) = optional else { return };
    if param.name == receiver || is_assigned_in(lambda, &param.name) || is_assigned_in(lambda, receiver) {
        return;
    }
    let mut gets = Vec::new();
    for_each_descendant(lambda, &mut |child, _| {
        let getter = called_getter(child, receiver, getters);
        gets.extend(getter.map(|getter| (child, getter)));
        let is_class_body = matches!(child.kind, K::Class(_) | K::NewClass { body: Some(_), .. });
        let is_inner_call = optional_lambda(child).is_some_and(|inner| inner.receiver == receiver);
        getter.is_none() && !is_class_body && !is_inner_call
    });
    let unnamed = param.name == "_";
    let fixable = param.ty.is_none() && !unnamed;
    let is_local = is_local_variable(tree, ancestors, receiver, context);
    for (get, getter) in gets {
        let mut path = ancestors.clone();
        path.push(tree);
        path.extend(path_to(tree, get.start..get.end));
        path.pop();
        if !declared_type(get, &path, receiver, context).is_some_and(|d| std::ptr::eq(d, declared)) {
            continue;
        }
        let message = if unnamed {
            format!("{receiver}.{getter}() in a lambda of {receiver}.{method}(): name the lambda parameter and use it")
        } else {
            format!(
                "{receiver}.{getter}() in a lambda of {receiver}.{method}(): use the lambda parameter {}",
                param.name
            )
        };
        let diagnostic = Diagnostic::new(Rule::UnnecessaryOptionalGet, get.start, message);
        let edits = vec![Edit::new(get.start..get.end, param.name.clone())];
        diagnostics.push(match fixable && !context.tokens().has_comment(get.start..get.end) {
            false => diagnostic,
            true if is_local => diagnostic.with_fix(edits),
            true => diagnostic.with_unsafe_fix(edits),
        });
    }
}

/// The call `receiver.method(param -> ...)` (with a second argument for `ifPresentOrElse`), for any of the methods
/// of [`OPTIONALS`].
fn optional_lambda(tree: &Tree) -> Option<OptionalLambda<'_>> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr, name: method } = &select.kind else { return None };
    let K::Ident(receiver) = &expr.kind else { return None };
    let lambda = match (method.as_str(), args.as_slice()) {
        ("ifPresentOrElse", [lambda, _]) => lambda,
        ("ifPresentOrElse", _) => return None,
        (_, [lambda]) => lambda,
        _ => return None,
    };
    let K::Lambda { params, .. } = &lambda.kind else { return None };
    let [param] = params.as_slice() else { return None };
    let is_optional_method = OPTIONALS.iter().any(|(_, methods, _)| methods.contains(&method.as_str()));
    (is_optional_method && type_args.is_empty()).then_some(OptionalLambda { receiver, method, param, lambda })
}

/// The getter of `getters` that `tree` calls on `receiver` without arguments, if it is such a call.
fn called_getter(tree: &Tree, receiver: &str, getters: &[&'static str]) -> Option<&'static str> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr, name } = &select.kind else { return None };
    let on_receiver = matches!(&expr.kind, K::Ident(n) if n == receiver);
    let getter = getters.iter().find(|g| **g == name).copied()?;
    (on_receiver && type_args.is_empty() && args.is_empty()).then_some(getter)
}
