//! Helpers shared by the logging rules: the logging APIs, the calls of their level methods, the placeholders of
//! their messages, and what is locally known about whether an argument is a throwable.

use crate::lint::declarations::{Declared, LOMBOK_JBOSS, LOMBOK_JUL, LOMBOK_LOG4J2, LOMBOK_SLF4J, declaration};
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
    /// JBoss Logging's `org.jboss.logging.Logger`, and Quarkus's static facade `io.quarkus.logging.Log` with the same
    /// methods.
    JBoss,
}

impl Api {
    /// The levels of the logging methods named after them, from the least to the most severe.
    pub(super) fn levels(self) -> &'static [&'static str] {
        match self {
            Api::Slf4j => &["trace", "debug", "info", "warn", "error"],
            Api::Log4j2 | Api::JBoss => &["trace", "debug", "info", "warn", "error", "fatal"],
            Api::Jul => &["finest", "finer", "fine", "config", "info", "warning", "severe"],
        }
    }
}

/// The logger types of the APIs.
const LOGGER_TYPES: &[(&str, Api)] = &[
    ("org.slf4j.Logger", Api::Slf4j),
    ("org.apache.logging.log4j.Logger", Api::Log4j2),
    ("java.util.logging.Logger", Api::Jul),
    ("org.jboss.logging.Logger", Api::JBoss),
];

/// Quarkus's static logging facade, whose methods are those of JBoss Logging's `Logger`.
const QUARKUS_LOG: &str = "io.quarkus.logging.Log";

/// The APIs of the loggers that the Lombok annotations of [`Declared::Lombok`] generate.
const LOMBOK_LOGGERS: &[(&str, Api)] =
    &[(LOMBOK_SLF4J, Api::Slf4j), (LOMBOK_LOG4J2, Api::Log4j2), (LOMBOK_JUL, Api::Jul), (LOMBOK_JBOSS, Api::JBoss)];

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

/// How a logging method combines its message with the arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// `{}` placeholders: the methods of SLF4J and Log4j 2.
    Braces,
    /// `String.format` specifiers (`%s`): JBoss Logging's `infof` and the like.
    Printf,
    /// `java.text.MessageFormat` arguments (`{0}`): JBoss Logging's `infov` and the like.
    MessageFormat,
    /// No formatting: JBoss Logging's plain `info` and the like, and java.util.logging.
    Plain,
}

/// A call of a logging method named after a level, such as `log.info(...)` or `Log.infof(...)`, on a logger of a
/// known API.
pub(super) struct LogCall<'t> {
    pub api: Api,
    /// The logger variable, or `Log` for Quarkus's static facade.
    pub receiver: &'t str,
    /// The index of the level in [`Api::levels`].
    pub level: usize,
    pub style: Style,
    pub args: &'t [Tree],
}

pub(super) fn log_call<'t>(tree: &'t Tree, ancestors: &[&'t Tree], context: &Context) -> Option<LogCall<'t>> {
    let K::MethodInvocation { select, args, .. } = &tree.kind else { return None };
    let K::MemberSelect { expr: receiver, name } = &select.kind else { return None };
    let (api, receiver_name) = match &receiver.kind {
        K::Ident(receiver_name) => match logger_api(receiver, ancestors, context) {
            Some(api) => (api, receiver_name),
            // A variable named `Log` would obscure the type.
            None if declaration(receiver, ancestors, receiver_name, context).is_none()
                && names_type(receiver, QUARKUS_LOG, ancestors.first()?) =>
            {
                (Api::JBoss, receiver_name)
            }
            None => return None,
        },
        K::MemberSelect { name: receiver_name, .. } if names_type(receiver, QUARKUS_LOG, ancestors.first()?) => {
            (Api::JBoss, receiver_name)
        }
        _ => return None,
    };
    let (level_name, style) = match api {
        Api::Slf4j | Api::Log4j2 => (name.as_str(), Style::Braces),
        Api::Jul => (name.as_str(), Style::Plain),
        Api::JBoss => match (name.strip_suffix('f'), name.strip_suffix('v')) {
            (Some(level), _) => (level, Style::Printf),
            (_, Some(level)) => (level, Style::MessageFormat),
            _ => (name.as_str(), Style::Plain),
        },
    };
    let level = api.levels().iter().position(|l| *l == level_name)?;
    Some(LogCall { api, receiver: receiver_name, level, style, args })
}

/// The index of the message among the arguments: JBoss Logging's `infof` and `infov` take an optional throwable
/// first (`Log.errorf(e, "failed %s", id)`), recognized if it is locally known to be one (see [`kind`]); other calls
/// are taken to have the message first.
pub(super) fn message_index(call: &LogCall, ancestors: &[&Tree], context: &Context) -> usize {
    let throwable_first = matches!(call.style, Style::Printf | Style::MessageFormat)
        && call.args.first().is_some_and(|first| kind(first, ancestors, context) == Kind::Throwable);
    usize::from(throwable_first)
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

/// The number of arguments that a message of the style refers to: its `{}` placeholders, the arguments of its
/// format specifiers or of its `MessageFormat` elements. `None` if that is not known, for plain messages, and for
/// `MessageFormat` patterns with quotes meant as apostrophes (see [`message_format`]).
pub(super) fn count_arguments(style: Style, message: &str) -> Option<usize> {
    match style {
        Style::Braces => count_placeholders(message),
        Style::Printf => printf_arguments(message),
        Style::MessageFormat => message_format(message).filter(|p| p.stray_quotes.is_empty()).map(|p| p.arguments),
        Style::Plain => None,
    }
}

/// The number of arguments that a `String.format` format refers to: the most of those taken in order and the highest
/// explicit index (`%2$s`). `None` for an invalid format.
fn printf_arguments(format: &str) -> Option<usize> {
    let bytes = format.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let (mut ordinary, mut explicit, mut i) = (0, 0, 0);
    while let Some(offset) = format[i..].find('%') {
        i += offset + 1;
        let mut index = None;
        let n = digits(i);
        if n > 0 && bytes.get(i + n) == Some(&b'$') {
            index = Some(format[i..i + n].parse::<usize>().ok()?);
            i += n + 1;
        } else if bytes.get(i) == Some(&b'<') {
            index = Some(0);
            i += 1;
        }
        i += bytes[i..].iter().take_while(|b| b"-#+ 0,(".contains(b)).count();
        i += digits(i);
        if bytes.get(i) == Some(&b'.') {
            let n = digits(i + 1);
            if n == 0 {
                return None;
            }
            i += n + 1;
        }
        let conversion = *bytes.get(i)?;
        i += 1;
        match conversion {
            b'%' | b'n' => continue,
            b't' | b'T' if bytes.get(i).is_some_and(u8::is_ascii_alphabetic) => i += 1,
            b'b' | b'B' | b'h' | b'H' | b's' | b'S' | b'c' | b'C' | b'd' | b'o' | b'x' | b'X' | b'e' | b'E' | b'f'
            | b'g' | b'G' | b'a' | b'A' => {}
            _ => return None,
        }
        match index {
            None => ordinary += 1,
            Some(index) => explicit = explicit.max(index),
        }
    }
    Some(ordinary.max(explicit))
}

/// What matters about a `java.text.MessageFormat` pattern for logging.
pub(super) struct MessageFormatPattern {
    /// The number of arguments it refers to: the highest argument index plus one.
    pub arguments: usize,
    /// The byte offsets of single quotes that were probably meant as apostrophes or quotation marks: `MessageFormat`
    /// drops them and takes the text up to the next single quote literally (`Can't send {0}` prints `Cant send {0}`,
    /// `'{0}'` prints `{0}`). Those are the quotes not written as `''`, except the two of a section that quotes a
    /// brace on purpose (`'{'`, `'{}'`): one that is closed, has a brace but no argument element (`{0}`, `{0,number}`:
    /// a value was meant to be shown in quotes), and neither of whose quotes is between two letters (as in `can't`).
    pub stray_quotes: Vec<usize>,
}

/// The pattern `pattern`, as `MessageFormat` reads it; `None` if it is invalid, such as with unmatched braces.
pub(super) fn message_format(pattern: &str) -> Option<MessageFormatPattern> {
    let bytes = pattern.as_bytes();
    let (mut arguments, mut stray_quotes, mut i) = (0, Vec::new(), 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if bytes.get(i + 1) == Some(&b'\'') => i += 2,
            b'\'' => {
                // A quoted section, up to the next single quote that is not doubled, or to the end.
                let mut end = i + 1;
                while end < bytes.len() && (bytes[end] != b'\'' || bytes.get(end + 1) == Some(&b'\'')) {
                    end += if bytes[end] == b'\'' { 2 } else { 1 };
                }
                let is_apostrophe = |at: usize| {
                    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                    letter(pattern[..at].chars().next_back()) && letter(pattern[at + 1..].chars().next())
                };
                let section = &pattern[i + 1..end];
                let on_purpose = end < bytes.len()
                    && section.contains(['{', '}'])
                    && !has_argument_element(section)
                    && !is_apostrophe(i)
                    && !is_apostrophe(end);
                if !on_purpose {
                    stray_quotes.push(i);
                    if end < bytes.len() {
                        stray_quotes.push(end);
                    }
                }
                i = end + 1;
            }
            b'{' => {
                // An element `{index[,type[,style]]}`; the style may hold quotes and nested braces.
                let (mut depth, mut quoted, mut end) = (1, false, i + 1);
                while depth > 0 {
                    match *bytes.get(end)? {
                        b'\'' => quoted = !quoted,
                        b'{' if !quoted => depth += 1,
                        b'}' if !quoted => depth -= 1,
                        _ => {}
                    }
                    end += 1;
                }
                let element = &pattern[i + 1..end - 1];
                let index = element.split(',').next()?;
                if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                arguments = arguments.max(index.parse::<usize>().ok()? + 1);
                i = end;
            }
            _ => i += 1,
        }
    }
    Some(MessageFormatPattern { arguments, stray_quotes })
}

/// Whether the text has a `MessageFormat` argument element: `{`, digits, then `}` or `,`.
fn has_argument_element(text: &str) -> bool {
    text.match_indices('{').any(|(i, _)| {
        let rest = &text[i + 1..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0 && matches!(rest.as_bytes().get(digits), Some(b'}' | b','))
    })
}
