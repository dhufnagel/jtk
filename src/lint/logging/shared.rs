//! Helpers shared by the logging rules: the logging APIs, the calls of their level methods, the placeholders of
//! their messages, and what is locally known about whether an argument is a throwable.

use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{declares_type, imports_simple_name, names_type, qualified_name};
use crate::lint::tree::{Context, strip_parens};
use jtk_parser::ast::{K, Tree};

/// A logging API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::lint) enum Api {
    Slf4j,
    Log4j2,
    /// `java.util.logging`.
    Jul,
}

impl Api {
    /// The levels of the logging methods named after them, from the least to the most severe.
    pub(super) fn levels(self) -> &'static [&'static str] {
        match self {
            Api::Slf4j => &["trace", "debug", "info", "warn", "error"],
            Api::Log4j2 => &["trace", "debug", "info", "warn", "error", "fatal"],
            Api::Jul => &["finest", "finer", "fine", "config", "info", "warning", "severe"],
        }
    }
}

/// The logger types of the APIs.
const LOGGER_TYPES: &[(&str, Api)] = &[
    ("org.slf4j.Logger", Api::Slf4j),
    ("org.apache.logging.log4j.Logger", Api::Log4j2),
    ("java.util.logging.Logger", Api::Jul),
];

/// The APIs of the loggers that the Lombok annotations of [`Declared::Lombok`] generate.
const LOMBOK_LOGGERS: &[(&str, Api)] = &[
    ("lombok.extern.slf4j.Slf4j", Api::Slf4j),
    ("lombok.extern.log4j.Log4j2", Api::Log4j2),
    ("lombok.extern.java.Log", Api::Jul),
];

/// The logging API of the logger `receiver` (an identifier) of a call below `ancestors`: the declared type of the
/// variable, or the Lombok annotation that generates it. Log4j 2 loggers count only when created with
/// `LogManager.getLogger`, as the formatter loggers use `%s` instead of `{}`.
pub(super) fn logger_api(receiver: &Tree, ancestors: &[&Tree], context: &Context) -> Option<Api> {
    let K::Ident(name) = &receiver.kind else { return None };
    let unit = ancestors.first()?;
    match declaration(receiver, ancestors, name, context)? {
        Declared::Lombok(annotation) => LOMBOK_LOGGERS.iter().find(|(a, _)| *a == annotation).map(|(_, api)| *api),
        Declared::CatchParameter => None,
        Declared::Var(var) => {
            let ty = var.ty.as_deref()?;
            let mut apis = LOGGER_TYPES.iter().filter(|(t, _)| names_type(ty, t, unit)).map(|(_, api)| *api);
            let api = apis.next().filter(|_| apis.next().is_none())?;
            let created_by_get_logger = var.init.as_deref().is_some_and(|init| {
                matches!(&init.kind, K::MethodInvocation { select, .. }
                    if matches!(&select.kind, K::MemberSelect { expr, name }
                        if name == "getLogger" && names_type(expr, "org.apache.logging.log4j.LogManager", unit)))
            });
            (api != Api::Log4j2 || created_by_get_logger).then_some(api)
        }
    }
}

/// A call of a logging method named after a level, such as `log.info(...)`, on a logger of a known API.
pub(super) struct LogCall<'t> {
    pub api: Api,
    /// The logger variable.
    pub receiver: &'t str,
    /// The index of the level in [`Api::levels`].
    pub level: usize,
    pub args: &'t [Tree],
}

pub(super) fn log_call<'t>(tree: &'t Tree, ancestors: &[&'t Tree], context: &Context) -> Option<LogCall<'t>> {
    let K::MethodInvocation { select, args, .. } = &tree.kind else { return None };
    let K::MemberSelect { expr: receiver, name } = &select.kind else { return None };
    let K::Ident(receiver_name) = &receiver.kind else { return None };
    let api = logger_api(receiver, ancestors, context)?;
    let level = api.levels().iter().position(|l| l == name)?;
    Some(LogCall { api, receiver: receiver_name, level, args })
}

/// What is known locally about whether an expression is a throwable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Throwable,
    /// Not a throwable; whether it is an array.
    Other {
        array: bool,
    },
    Unknown,
}

/// What is known about the expression `tree` (below `ancestors`) without types: catch parameters, `new XException()`
/// and variables declared with a type named `Throwable` or `...Exception` are throwables; literals, operators,
/// arrays, lambdas, `toString()`, and variables of primitive types, arrays, `String` and the boxed types are not.
pub(super) fn kind(tree: &Tree, ancestors: &[&Tree], context: &Context) -> Kind {
    let Some(unit) = ancestors.first() else { return Kind::Unknown };
    let expression = strip_parens(tree);
    match &expression.kind {
        K::Literal(_)
        | K::Binary { .. }
        | K::Unary { .. }
        | K::InstanceOf { .. }
        | K::Lambda { .. }
        | K::MemberRef { .. } => Kind::Other { array: false },
        K::MemberSelect { name, .. } if name == "class" => Kind::Other { array: false },
        K::NewArray { .. } => Kind::Other { array: true },
        K::NewClass { ident, body: None, .. } => type_kind(ident, unit),
        K::Cast { ty, .. } => type_kind(ty, unit),
        K::MethodInvocation { select, args, .. } => match &select.kind {
            K::MemberSelect { name, .. } if args.is_empty() && matches!(name.as_str(), "toString" | "hashCode") => {
                Kind::Other { array: false }
            }
            _ => Kind::Unknown,
        },
        K::Conditional { then, else_, .. } => {
            let mut inner = ancestors.to_vec();
            inner.push(expression);
            match (kind(then, &inner, context), kind(else_, &inner, context)) {
                (a, b) if a == b => a,
                (Kind::Other { .. }, Kind::Other { .. }) => Kind::Other { array: true },
                _ => Kind::Unknown,
            }
        }
        K::Ident(name) => {
            // The parentheses around the name do not matter for finding its declaration.
            match declaration(tree, ancestors, name, context) {
                Some(Declared::CatchParameter) => Kind::Throwable,
                Some(Declared::Var(var)) => var.ty.as_deref().map_or(Kind::Unknown, |ty| type_kind(ty, unit)),
                _ => Kind::Unknown,
            }
        }
        _ => Kind::Unknown,
    }
}

/// What the type `ty` tells about its values (see [`kind`]).
fn type_kind(ty: &Tree, unit: &Tree) -> Kind {
    const FINAL_TYPES: &[&str] =
        &["String", "Integer", "Long", "Short", "Byte", "Character", "Boolean", "Double", "Float", "StringBuilder"];
    match &ty.kind {
        K::Primitive(_) => Kind::Other { array: false },
        K::ArrayType { .. } => Kind::Other { array: true },
        K::Parameterized { base, .. } | K::Annotated { base, .. } => type_kind(base, unit),
        K::Ident(name) | K::MemberSelect { name, .. } => {
            let java_lang = |simple: &str| match &ty.kind {
                K::Ident(_) => !declares_type(unit, simple) && !imports_simple_name(unit, simple),
                _ => qualified_name(ty).is_some_and(|name| name == format!("java.lang.{simple}")),
            };
            if (name == "Throwable" || name.ends_with("Exception")) && !declares_type(unit, name) {
                Kind::Throwable
            } else if FINAL_TYPES.contains(&name.as_str()) && java_lang(name) {
                Kind::Other { array: false }
            } else {
                Kind::Unknown
            }
        }
        _ => Kind::Unknown,
    }
}

/// The number of `{}` in a message that are not escaped by a backslash; `None` if one follows two backslashes.
pub(super) fn count_placeholders(message: &str) -> Option<usize> {
    let bytes = message.as_bytes();
    let mut count = 0;
    for (i, _) in message.match_indices("{}") {
        let backslashes = bytes[..i].iter().rev().take_while(|&&b| b == b'\\').count();
        match backslashes {
            0 => count += 1,
            1 => {}
            _ => return None,
        }
    }
    Some(count)
}
