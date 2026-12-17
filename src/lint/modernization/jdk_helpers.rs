//! M055, M056 and M057: a helper of Guava or Apache Commons where the JDK has a method that does the same
//! (Modernizer, Picnic InputStreamRules and StringRules, Baseline PreferInputStreamTransferTo). In the default set,
//! as GitHub issue #38 asks. The helpers and their replacements are listed in [`super::jdk_helper_table`]:
//!
//! - M055, IO: Guava `ByteStreams`, `CharStreams` and `Files`, Commons IO `IOUtils`, `FileUtils`,
//!   `NullOutputStream` and `NullWriter`, for example `IOUtils.toByteArray(in)` → `in.readAllBytes()`.
//! - M056, Commons Lang (`lang3` and `lang`), Collections (`collections4` and `collections`) and Codec, for example
//!   `ObjectUtils.equals(a, b)` → `Objects.equals(a, b)`, `Base64.encodeBase64String(b)` →
//!   `Base64.getEncoder().encodeToString(b)`.
//! - M057, joining and repeating strings: Guava `Joiner.on(sep).join(...)` and Commons Lang `StringUtils.join(x, sep)`
//!   → `String.join(sep, ...)`, Guava `Strings.repeat` and Commons Lang `StringUtils.repeat` → `String.repeat`.
//!
//! Only helpers with an exact JDK counterpart are listed: the JDK method does the same for every argument the helper
//! accepts without failing. The helper's class is resolved through the file's imports or its qualified name, and
//! through static imports of the method (single or on demand, unless the file declares a method of that name).
//! Each replacement needs a Java version (`Files.readString` 11, `HexFormat` 17): with a configured `java` level
//! (`--java`, `java` in `jtk.toml`) helpers whose replacement needs a newer Java are not reported.
//!
//! Helpers that tolerate `null` where the JDK method throws (`StringUtils.isBlank(null)` is `true`,
//! `Base64.encodeBase64String(null)` is `null`) are reported without a fix, as the issue asks, unless the arguments
//! that matter are literals or new objects, which are never `null`. Helpers that differ in the exceptions they throw
//! or in how they handle malformed input (Guava `Files.toString` replaces malformed bytes, `Files.readString` throws)
//! get an unsafe fix. Where the overload depends on an argument's type (`IOUtils.toByteArray` takes an
//! `InputStream`, a `Reader`, a `URL`...), the type is taken from a literal, a cast, a `new` expression or the
//! declaration of a variable (for `var`, its initializer), see [`super::written_types`]; stream types go by simple
//! name (`...InputStream`, `...Reader`), `String` through the imports. The fix is safe for the matching type, there
//! is none (and no report) for another one, and it is unsafe if the type is not known. `IOUtils.copy` returns an
//! `int`, so it is fixed only as a statement. `Joiner` throws on `null` elements where `String.join` writes
//! `"null"`: as code that worked has no `null` elements, its fix is safe if the separator and elements are known to
//! be strings.
//!
//! The fix writes the JDK class by its simple name and imports it, or by its qualified name if the simple name may
//! refer to another type (`java.nio.file.Files` next to Guava's `Files`). It keeps the arguments as written; there is
//! no fix if a comment is in the call outside the arguments, or if the call has type arguments. Imports that become
//! unused are left to formatting, which removes them.
//!
//! Not reported, as the JDK has no exact counterpart: helpers whose behaviour differs beyond `null` (Commons
//! `Base64.decodeBase64` is lenient, `Hex.decodeHex` throws a checked exception, `FileUtils.writeStringToFile`
//! creates parent directories, `StringUtils.repeat(s, sep, n)`), helpers kept in a variable (`JOINER.join(...)`) or
//! configured (`Joiner.on(",").skipNulls()`), and types used as types (Commons Collections' `Predicate`).

use super::jdk_helper_table::{FIELDS, Fix, HELPERS, Helper, JOINER, STRING, joiner_fix};
use super::written_types::type_name;
use crate::lint::class_reference::class_name;
use crate::lint::names::{
    declares_method, declares_type, imports_member_statically, imports_simple_name, names_type, simple_name,
};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

pub fn check_io<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    check(Rule::IoLibraryHelper, tree, context, diagnostics);
}

pub fn check_commons<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    check(Rule::CommonsHelper, tree, context, diagnostics);
}

pub fn check_join_repeat<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    check(Rule::JoinRepeatHelper, tree, context, diagnostics);
    if let Some(diagnostic) = joiner(tree, context) {
        diagnostics.push(diagnostic);
    }
}

fn check<'t>(rule: Rule, tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    let diagnostic = match &tree.kind {
        K::MethodInvocation { .. } => call(rule, tree, context),
        K::MemberSelect { .. } => field(rule, tree, context),
        _ => None,
    };
    diagnostics.extend(diagnostic);
}

/// Whether the configured Java version supports the replacement (any version if none is configured).
fn supports(java: u32, context: &Context) -> bool {
    context.java_version.is_none_or(|version| java <= version)
}

/// The violation of a call of a listed helper.
fn call<'t>(rule: Rule, tree: &'t Tree, context: &Context<'t>) -> Option<Diagnostic> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let unit = context.ancestors.first()?;
    let (owner, name) = match &select.kind {
        K::MemberSelect { expr, name } => (Owner::Qualifier(expr), name),
        K::Ident(name) => (Owner::StaticImport, name),
        _ => return None,
    };
    // Overloads of the same arity may have several entries: the first whose fix does not skip the call applies.
    let (helper, fix) = HELPERS
        .iter()
        .filter(|h| h.rule == rule && h.name == name && h.arity == args.len() && supports(h.java, context))
        .filter(|h| h.owners.iter().any(|o| owner.is(o, name, unit)))
        .map(|h| (h, (h.fix)(args, tree, context)))
        .find(|(_, fix)| !matches!(fix, Fix::Skip))?;
    let message = format!("{}.{name} instead of {}", simple_name(helper.owners[0]), helper.jdk);
    let comment = has_comment_outside(tree, args.iter(), context);
    finish(Diagnostic::new(rule, tree.start, message), fix, comment || !type_args.is_empty(), || {
        replacement(helper, args, tree, context)
    })
}

/// The violation of a listed constant such as `IOUtils.LINE_SEPARATOR`.
fn field<'t>(rule: Rule, tree: &'t Tree, context: &Context<'t>) -> Option<Diagnostic> {
    let K::MemberSelect { expr, name } = &tree.kind else { return None };
    let unit = context.ancestors.first()?;
    let is_call =
        matches!(&context.parent()?.kind, K::MethodInvocation { select, .. } if std::ptr::eq(&**select, tree));
    if is_call || context.ancestors.iter().any(|a| matches!(a.kind, K::Import { .. })) {
        return None;
    }
    let field = FIELDS.iter().find(|f| {
        f.rule == rule
            && f.name == name
            && supports(f.java, context)
            && f.owners.iter().any(|o| names_type(expr, o, unit))
    })?;
    let message = format!("{}.{name} instead of {}", simple_name(field.owners[0]), field.jdk);
    let comment = context.tokens().has_comment(tree.start..tree.end);
    finish(Diagnostic::new(rule, tree.start, message), field.fix, comment, || {
        let mut edits = Vec::new();
        let text = expand(field.template, &[], tree, context, &mut edits)?;
        edits.push(Edit::new(tree.start..tree.end, text));
        Some(edits)
    })
}

/// The diagnostic with the fix the edits make, if any.
fn finish(
    diagnostic: Diagnostic,
    fix: Fix,
    has_obstacle: bool,
    edits: impl FnOnce() -> Option<Vec<Edit>>,
) -> Option<Diagnostic> {
    match fix {
        Fix::Skip => None,
        Fix::ReportOnly(reason) => {
            let message = format!("{} (not fixed: {reason})", diagnostic.message);
            Some(Diagnostic { message, ..diagnostic })
        }
        _ if has_obstacle => Some(diagnostic),
        Fix::Safe => Some(match edits() {
            Some(edits) => diagnostic.with_fix(edits),
            None => diagnostic,
        }),
        Fix::Unsafe => Some(match edits() {
            Some(edits) => diagnostic.with_unsafe_fix(edits),
            None => diagnostic,
        }),
    }
}

/// How a call names the class of its method.
enum Owner<'t> {
    /// `Class.method(...)` or `a.b.Class.method(...)`.
    Qualifier(&'t Tree),
    /// `method(...)`, statically imported.
    StaticImport,
}

impl Owner<'_> {
    /// Whether the call's method is the method `name` of the class `qualified`.
    fn is(&self, qualified: &str, name: &str, unit: &Tree) -> bool {
        match self {
            Owner::Qualifier(qualifier) => names_type(qualifier, qualified, unit),
            Owner::StaticImport => imports_member_statically(unit, qualified, name) && !declares_method(unit, name),
        }
    }
}

/// Whether a comment is in the call outside its arguments: the fix would drop it.
fn has_comment_outside<'a>(call: &Tree, args: impl Iterator<Item = &'a Tree> + Clone, context: &Context) -> bool {
    context
        .tokens()
        .comments_in(call.start..call.end)
        .any(|comment| !args.clone().any(|arg| arg.start <= comment.start && comment.end <= arg.end))
}

/// The edits that replace the call of the helper.
fn replacement<'t>(helper: &Helper, args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Option<Vec<Edit>> {
    let mut edits = Vec::new();
    let text = expand(helper.template, args, call, context, &mut edits)?;
    edits.push(Edit::new(call.start..call.end, text));
    Some(edits)
}

/// The template with its placeholders replaced: `{0}` is the first argument as written, `{0r}` the same as the
/// receiver of a method call (in parentheses if needed), `{0s}` the same as a `String` (a `char` literal as a string
/// literal, another `char` through `String.valueOf`), `{1..}` the arguments from the second on, and `{a.b.C}` a
/// reference to the class `a.b.C`, whose import edit is pushed to `edits`.
fn expand<'t>(
    template: &str,
    args: &'t [Tree],
    call: &'t Tree,
    context: &Context<'t>,
    edits: &mut Vec<Edit>,
) -> Option<String> {
    let unit = context.ancestors.first()?;
    let mut text = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        text.push_str(&rest[..open]);
        let close = open + rest[open..].find('}')?;
        let placeholder = &rest[open + 1..close];
        rest = &rest[close + 1..];
        let digits = placeholder.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            text.push_str(&class_reference(unit, placeholder, context, edits)?);
            continue;
        }
        let index: usize = placeholder[..digits].parse().ok()?;
        let arg = args.get(index)?;
        match &placeholder[digits..] {
            "" => text.push_str(context.source(arg)),
            "r" => text.push_str(&receiver(arg, context)),
            "s" => text.push_str(&as_string(arg, call, context, unit, edits)?),
            ".." => text.push_str(&context.text[arg.start..args.last()?.end]),
            _ => return None,
        }
    }
    text.push_str(rest);
    Some(text)
}

/// How the fix writes the class: a `java.lang` class by its simple name unless the file declares or imports another
/// class of that name, other classes as [`class_name`] does.
fn class_reference(unit: &Tree, qualified: &str, context: &Context, edits: &mut Vec<Edit>) -> Option<String> {
    let simple = simple_name(qualified);
    if qualified.strip_prefix("java.lang.") == Some(simple) {
        let clashes = declares_type(unit, simple) || imports_simple_name(unit, simple);
        return Some(if clashes { qualified } else { simple }.to_string());
    }
    Some(class_name(unit, qualified, context, edits).to_string())
}

/// The expression as the receiver of a method call: in parentheses unless it binds tighter than `.`.
fn receiver(arg: &Tree, context: &Context) -> String {
    let source = context.source(arg);
    let is_primary = matches!(
        &arg.kind,
        K::Ident(_)
            | K::MemberSelect { .. }
            | K::MethodInvocation { .. }
            | K::ArrayAccess { .. }
            | K::Parens(_)
            | K::NewClass { .. }
            | K::Literal(LitKind::String)
    );
    if is_primary { source.to_string() } else { format!("({source})") }
}

/// The `String` or `char` expression as a `String`: a `char` literal as the string literal of the character.
fn as_string<'t>(
    arg: &'t Tree,
    call: &'t Tree,
    context: &Context<'t>,
    unit: &Tree,
    edits: &mut Vec<Edit>,
) -> Option<String> {
    let source = context.source(arg);
    if matches!(arg.kind, K::Literal(LitKind::Char)) {
        let inner = &source[1..source.len() - 1];
        let inner = match inner {
            "\"" => "\\\"",
            "\\'" => "'",
            _ => inner,
        };
        return Some(format!("\"{inner}\""));
    }
    if type_name(arg, call, context).as_deref() == Some("char") {
        let string = class_reference(unit, STRING, context, edits)?;
        return Some(format!("{string}.valueOf({source})"));
    }
    Some(source.to_string())
}

/// The violation of `Joiner.on(separator).join(...)`.
fn joiner<'t>(tree: &'t Tree, context: &Context<'t>) -> Option<Diagnostic> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr: on, name } = &select.kind else { return None };
    let K::MethodInvocation { select: on_select, type_args: on_type_args, args: separator } = &on.kind else {
        return None;
    };
    let K::MemberSelect { expr: qualifier, name: on_name } = &on_select.kind else { return None };
    let unit = context.ancestors.first()?;
    let [separator] = separator.as_slice() else { return None };
    if name != "join" || on_name != "on" || args.is_empty() || !names_type(qualifier, JOINER, unit) {
        return None;
    }
    let fix = joiner_fix(separator, args, tree, context);
    let diagnostic = Diagnostic::new(Rule::JoinRepeatHelper, tree.start, "Joiner.join instead of String.join");
    let comment = has_comment_outside(tree, std::iter::once(separator).chain(args), context);
    let obstacle = comment || !type_args.is_empty() || !on_type_args.is_empty();
    finish(diagnostic, fix, obstacle, || {
        let mut edits = Vec::new();
        let string = class_reference(unit, STRING, context, &mut edits)?;
        let separator = as_string(separator, tree, context, unit, &mut edits)?;
        let elements = &context.text[args.first()?.start..args.last()?.end];
        edits.push(Edit::new(tree.start..tree.end, format!("{string}.join({separator}, {elements})")));
        Some(edits)
    })
}
