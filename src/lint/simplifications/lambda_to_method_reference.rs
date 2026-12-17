//! S130: a lambda whose body only calls a method or constructor with its parameters, unchanged and in order, which a
//! method reference expresses directly (IntelliJ Convert2MethodRef, PMD LambdaCanBeMethodReference):
//! `x -> System.out.println(x)` is `System.out::println`.
//!
//! The body is an expression or a block with a single `return`; not a block with an expression statement
//! (`x -> { f(x); }`), which is void-compatible only, while `this::f` also fits interfaces returning a value and so may
//! select another overload (M017 writes such blocks for arguments on purpose). Reported are
//! - `(a, b) -> recv.m(a, b)` as `recv::m`, where the receiver is evaluated once by the method reference instead of
//!   at each call, so it must be one that does not change: `this`, `super`, `Outer.this`, a local variable or
//!   parameter (which the lambda captures effectively final), a `final` field, a name in upper camel case taken for a
//!   type or constant (`Math`, `LOGGER`), or a static field named like a constant (`Holder.INSTANCE`) and
//!   `System.out` and `System.err`. Not a call (`supplier().add(x)`), a non-final field, or a receiver that the
//!   lambda's parameters occur in. Not `Integer.toString(x)` and the like, see below;
//! - `(a, b) -> m(a, b)` as `this::m` or `C::m`, if the innermost class declares methods of that name that are all
//!   instance methods (and the lambda is not in a static context) or all static (and the class is named); a method
//!   the class does not declare may be inherited or belong to an outer class;
//! - `(T a, b) -> a.m(b)` as `T::m`, only if the first parameter is explicitly typed (no primitive, no `var`): without
//!   types the parameter's type is unknown (the target type is not known either). Neither here nor with the type as
//!   receiver for `toString`, `hashCode`, `isNaN` and `isInfinite` of the boxed primitive types, whose static and
//!   instance overloads make the reference ambiguous (`Integer::toString`);
//! - `(a, b) -> new T(a, b)` as `T::new` (a diamond is left out: `ArrayList::new`), not for anonymous classes.
//!
//! Calls with explicit type arguments (`x -> c.<T>m(x)`) and lambdas with an unnamed parameter are not reported. A
//! method reference to an overloaded method can make a call to an overloaded method ambiguous where the lambda was
//! not; without types this is not checked.
//!
//! Safe fix: the method reference, unless the lambda contains a comment. The receiver evaluated once is the only
//! difference: a `null` local variable makes the method reference throw where it is created instead of where it is
//! called, and a `final` field read in a constructor before it is assigned would be `null`.

use super::shared_batch3::is_local_variable;
use crate::lint::declarations::{Declared, declaration};
use crate::lint::tree::{Context, occurs_as_word, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Modifier, Tree, VarDecl};

/// The boxed primitive types, whose static overloads of some instance methods make method references ambiguous.
const BOXED_TYPES: &[&str] = &["Integer", "Long", "Short", "Byte", "Double", "Float", "Boolean", "Character"];

/// The instance methods of [`BOXED_TYPES`] that have static overloads.
const AMBIGUOUS_BOXED_METHODS: &[&str] = &["toString", "hashCode", "isNaN", "isInfinite"];

pub fn check(lambda: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Lambda { params, body } = &lambda.kind else { return };
    if params.iter().any(|p| p.name == "_") {
        return;
    }
    let Some(expression) = single_expression(body) else { return };
    let Some(reference) = method_reference(lambda, params, strip_parens(expression), context) else { return };
    let diagnostic =
        Diagnostic::new(Rule::LambdaToMethodReference, lambda.start, format!("Use the method reference {reference}"));
    diagnostics.push(if context.tokens().has_comment(lambda.start..lambda.end) {
        diagnostic
    } else {
        diagnostic.with_fix(vec![Edit::new(lambda.start..lambda.end, reference)])
    });
}

/// The expression of a lambda body: the body itself, or the expression of a block's single `return`. A block with an
/// expression statement is void-compatible only, while a method reference may also fit a functional interface that
/// returns a value, which can select another overload (M017 keeps such blocks on purpose).
fn single_expression(body: &Tree) -> Option<&Tree> {
    match &body.kind {
        K::Block { stmts, .. } => match &stmts[..] {
            [Tree { kind: K::Return(Some(expression)), .. }] => Some(expression),
            _ => None,
        },
        _ => Some(body),
    }
}

/// The method reference that the lambda with the expression as body stands for.
fn method_reference(lambda: &Tree, params: &[VarDecl], expression: &Tree, context: &Context) -> Option<String> {
    match &expression.kind {
        K::NewClass { outer: None, type_args, ident, args, body: None } if type_args.is_empty() => {
            let ty = match &ident.kind {
                K::Parameterized { base, args } if args.is_empty() => base,
                _ => ident,
            };
            passes_through(args, params).then(|| format!("{}::new", context.source(ty)))
        }
        K::MethodInvocation { select, type_args, args } if type_args.is_empty() => match &select.kind {
            K::Ident(method) if passes_through(args, params) => unqualified_reference(lambda, method, context),
            K::MemberSelect { expr, name } => {
                if let (K::Ident(receiver), [first, rest @ ..]) = (&expr.kind, params)
                    && *receiver == first.name
                    && passes_through(args, rest)
                {
                    return parameter_type_reference(first, name, context);
                }
                let receiver = context.source(expr);
                let fixed = passes_through(args, params)
                    && !params.iter().any(|p| occurs_as_word(&p.name, receiver))
                    && !is_ambiguous_boxed_method(receiver, name)
                    && is_fixed_receiver(lambda, expr, context);
                fixed.then(|| format!("{receiver}::{name}"))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Whether the arguments are the parameters' names, in order.
fn passes_through(args: &[Tree], params: &[VarDecl]) -> bool {
    args.len() == params.len()
        && args
            .iter()
            .zip(params)
            .all(|(arg, param)| matches!(&strip_parens(arg).kind, K::Ident(n) if *n == param.name))
}

/// `this::m` or `C::m` for a call of `m` without receiver, if the innermost class declares `m` as only instance
/// methods (outside a static context) or only static methods.
fn unqualified_reference(lambda: &Tree, method: &str, context: &Context) -> Option<String> {
    let index =
        context.ancestors.iter().rposition(|a| matches!(a.kind, K::Class(_) | K::NewClass { body: Some(_), .. }))?;
    let (members, class_name) = match &context.ancestors[index].kind {
        K::Class(class) => (&class.members, Some(&class.name)),
        K::NewClass { body: Some(body), .. } => (body, None),
        _ => return None,
    };
    let statics: Vec<bool> = members
        .iter()
        .filter_map(|m| match &m.kind {
            K::Method(m) if m.name == method => Some(m.mods.has(Modifier::Static)),
            _ => None,
        })
        .collect();
    if statics.is_empty() {
        return None;
    }
    if statics.iter().all(|s| *s) {
        return class_name.map(|class| format!("{class}::{method}"));
    }
    let member = context.ancestors.get(index + 1).copied().unwrap_or(lambda);
    let is_static_context = match &member.kind {
        K::Method(m) => m.mods.has(Modifier::Static),
        K::Vars(vars) => vars.iter().any(|v| v.mods.has(Modifier::Static)),
        K::Block { is_static, .. } => *is_static,
        _ => false,
    };
    (statics.iter().all(|s| !s) && !is_static_context).then(|| format!("this::{method}"))
}

/// `T::m` for `(T a, ...) -> a.m(...)`, if the first parameter's type is written and no primitive type.
fn parameter_type_reference(param: &VarDecl, method: &str, context: &Context) -> Option<String> {
    let mut ty = param.ty.as_deref()?;
    if let K::Annotated { base, .. } = &ty.kind {
        ty = base;
    }
    let written = context.source(ty);
    let usable = !matches!(ty.kind, K::Primitive(_)) && written != "var" && !is_ambiguous_boxed_method(written, method);
    usable.then(|| format!("{written}::{method}"))
}

/// Whether the type is a boxed primitive type whose static overloads of the method make `Type::method` ambiguous.
fn is_ambiguous_boxed_method(ty: &str, method: &str) -> bool {
    let simple = ty.strip_prefix("java.lang.").unwrap_or(ty);
    BOXED_TYPES.contains(&simple) && AMBIGUOUS_BOXED_METHODS.contains(&method)
}

/// Whether the name is written like a constant: upper case letters, digits and underscores (`INSTANCE`).
fn is_constant_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Whether the receiver has the same value whenever the lambda is called: `this`, `super`, `Outer.this`, a local
/// variable or parameter, a `final` field, a type or constant, or a constant or `System.out`/`System.err` of a type.
fn is_fixed_receiver(lambda: &Tree, receiver: &Tree, context: &Context) -> bool {
    let is_upper = |name: &str| name.starts_with(|c: char| c.is_ascii_uppercase());
    match &receiver.kind {
        K::Ident(name) if name == "this" || name == "super" => true,
        K::Ident(name) => {
            if is_local_variable(lambda, &context.ancestors, name, context) {
                return true;
            }
            match declaration(lambda, &context.ancestors, name, context) {
                Some(Declared::Var(var)) => var.mods.has(Modifier::Final),
                Some(Declared::Lombok(_)) => true,
                Some(Declared::CatchParameter) => true,
                None => is_upper(name),
            }
        }
        K::MemberSelect { expr, name } => match &expr.kind {
            K::Ident(outer) if name == "this" => is_upper(outer),
            K::Ident(class) => {
                let is_constant = is_constant_name(name) || class == "System" && matches!(name.as_str(), "out" | "err");
                is_constant && is_upper(class) && declaration(lambda, &context.ancestors, class, context).is_none()
            }
            _ => false,
        },
        _ => false,
    }
}
