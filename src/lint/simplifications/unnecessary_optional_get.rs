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
//! hide either name. Nor is a lambda reported whose parameter or receiver is assigned in its body (also any member of
//! that name: `this.opt = ...`, `C.this.opt = ...`, `C.opt = ...`, `other.opt = ...`), whose parameter has the name
//! of the receiver, or a `get` that belongs to a lambda of an inner call on the same receiver (that call reports it).
//!
//! Fix: the lambda parameter in place of the call. It is safe for a local variable or parameter, which the lambda
//! captures effectively final, and unsafe for a field, which a method called in the lambda (or another thread) may
//! change before the `get`. No fix if the parameter is unnamed (`_`) or explicitly typed (its type may be a supertype
//! of the value's), or if the call contains a comment.

use super::shared_batch3::{
    class_name, declared_type, is_assigned_in, is_local_variable, is_member_assigned_in, refers_to,
};
use crate::lint::tree::{Context, for_each_descendant, path_to};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree, VarDecl};

/// An optional type of `java.util`, the methods that pass its value to a lambda, and the methods that return it.
struct OptionalType {
    name: &'static str,
    lambda_methods: &'static [&'static str],
    getters: &'static [&'static str],
}

const OPTIONALS: &[OptionalType] = &[
    OptionalType {
        name: "Optional",
        lambda_methods: &["map", "flatMap", "filter", "ifPresent", "ifPresentOrElse"],
        getters: &["get", "orElseThrow"],
    },
    OptionalType {
        name: "OptionalInt",
        lambda_methods: &["ifPresent", "ifPresentOrElse"],
        getters: &["getAsInt", "orElseThrow"],
    },
    OptionalType {
        name: "OptionalLong",
        lambda_methods: &["ifPresent", "ifPresentOrElse"],
        getters: &["getAsLong", "orElseThrow"],
    },
    OptionalType {
        name: "OptionalDouble",
        lambda_methods: &["ifPresent", "ifPresentOrElse"],
        getters: &["getAsDouble", "orElseThrow"],
    },
];

/// A call `receiver.method(param -> ...)` of a method that some optional type passes its value to the lambda in.
struct OptionalLambda<'t> {
    call: &'t Tree,
    receiver: &'t str,
    method: &'t str,
    param: &'t VarDecl,
    lambda: &'t Tree,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(call) = optional_lambda(tree) else { return };
    let Some(receiver_type) = declared_type(tree, &context.ancestors, call.receiver, context) else { return };
    let Some(optional) = optional_type(receiver_type, call.method, context) else { return };
    if hides_or_assigns_names(&call) {
        return;
    }
    let is_local = is_local_variable(tree, &context.ancestors, call.receiver, context);
    let gets = gets_in_lambda(&call, optional.getters).into_iter();
    let same_receiver = gets.filter(|(get, _)| refers_to_receiver(get, &call, receiver_type, context));
    diagnostics.extend(same_receiver.map(|(get, getter)| diagnostic(&call, get, getter, is_local, context)));
}

/// The optional type of `java.util` that `receiver_type` names, if it passes its value to a lambda in `method`.
fn optional_type(receiver_type: &Tree, method: &str, context: &Context) -> Option<&'static OptionalType> {
    let class = class_name(receiver_type, context)?;
    OPTIONALS.iter().find(|optional| {
        optional.lambda_methods.contains(&method)
            && refers_to(&class, &format!("java.util.{}", optional.name), &context.ancestors, context)
    })
}

/// Whether the lambda parameter hides the receiver, or the lambda assigns either of them, so that the parameter may
/// not be the receiver's value where it is read.
fn hides_or_assigns_names(call: &OptionalLambda) -> bool {
    let OptionalLambda { receiver, param, lambda, .. } = call;
    param.name == *receiver
        || is_assigned_in(lambda, &param.name)
        || is_assigned_in(lambda, receiver)
        || is_member_assigned_in(lambda, receiver)
}

/// The calls of `getters` on the receiver in the lambda, with the getter called, outside class bodies and the
/// lambdas of inner calls on the same receiver.
fn gets_in_lambda<'t>(call: &OptionalLambda<'t>, getters: &[&'static str]) -> Vec<(&'t Tree, &'static str)> {
    let mut gets = Vec::new();
    for_each_descendant(call.lambda, &mut |child, _| {
        let getter = called_getter(child, call.receiver, getters);
        gets.extend(getter.map(|getter| (child, getter)));
        getter.is_none() && !is_class_body(child) && !is_inner_call_on(child, call.receiver)
    });
    gets
}

fn is_class_body(tree: &Tree) -> bool {
    matches!(tree.kind, K::Class(_) | K::NewClass { body: Some(_), .. })
}

fn is_inner_call_on(tree: &Tree, receiver: &str) -> bool {
    optional_lambda(tree).is_some_and(|inner| inner.receiver == receiver)
}

/// Whether the receiver's name at `get` refers to the declaration of the call's receiver, not to a local variable in
/// the lambda that hides it.
fn refers_to_receiver(get: &Tree, call: &OptionalLambda, receiver_type: &Tree, context: &Context) -> bool {
    let mut path = context.ancestors.clone();
    path.push(call.call);
    path.extend(path_to(call.call, get.start..get.end));
    path.pop();
    declared_type(get, &path, call.receiver, context).is_some_and(|ty| std::ptr::eq(ty, receiver_type))
}

fn diagnostic(call: &OptionalLambda, get: &Tree, getter: &str, is_local: bool, context: &Context) -> Diagnostic {
    let OptionalLambda { receiver, method, param, .. } = call;
    let unnamed = param.name == "_";
    let advice = if unnamed {
        "name the lambda parameter and use it".to_string()
    } else {
        format!("use the lambda parameter {}", param.name)
    };
    let message = format!("{receiver}.{getter}() in a lambda of {receiver}.{method}(): {advice}");
    let diagnostic = Diagnostic::new(Rule::UnnecessaryOptionalGet, get.start, message);
    let fixable = param.ty.is_none() && !unnamed && !context.tokens().has_comment(get.start..get.end);
    let edits = vec![Edit::new(get.start..get.end, param.name.clone())];
    match (fixable, is_local) {
        (false, _) => diagnostic,
        (true, true) => diagnostic.with_fix(edits),
        (true, false) => diagnostic.with_unsafe_fix(edits),
    }
}

/// The call `receiver.method(param -> ...)` (with a second argument for `ifPresentOrElse`), for any of the methods
/// of [`OPTIONALS`].
fn optional_lambda(tree: &Tree) -> Option<OptionalLambda<'_>> {
    let (receiver, method, args) = call_on_name(tree)?;
    let lambda = match (method, args) {
        ("ifPresentOrElse", [lambda, _]) => lambda,
        ("ifPresentOrElse", _) => return None,
        (_, [lambda]) => lambda,
        _ => return None,
    };
    let K::Lambda { params, .. } = &lambda.kind else { return None };
    let [param] = params.as_slice() else { return None };
    let is_optional_method = OPTIONALS.iter().any(|optional| optional.lambda_methods.contains(&method));
    is_optional_method.then_some(OptionalLambda { call: tree, receiver, method, param, lambda })
}

/// The getter of `getters` that `tree` calls on `receiver` without arguments, if it is such a call.
fn called_getter(tree: &Tree, receiver: &str, getters: &[&'static str]) -> Option<&'static str> {
    let (called_on, method, args) = call_on_name(tree)?;
    let getter = getters.iter().find(|getter| **getter == method).copied()?;
    (called_on == receiver && args.is_empty()).then_some(getter)
}

/// The simple name, method name and arguments of a call `name.method(args)` without type arguments.
fn call_on_name(tree: &Tree) -> Option<(&str, &str, &[Tree])> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr, name: method } = &select.kind else { return None };
    let K::Ident(name) = &expr.kind else { return None };
    type_args.is_empty().then_some((name.as_str(), method.as_str(), args.as_slice()))
}
