//! M042: reading or writing bytes and converting them instead of `Files.readString` and `Files.writeString`
//! (IntelliJ ReadWriteStringCanBeUsed): since Java 11, `Files` reads and writes a string with a charset directly.
//! In the default set, as GitHub issue #37 asks.
//!
//! Reports `new String(Files.readAllBytes(p))` and `new String(Files.readAllBytes(p), cs)`, and
//! `Files.write(p, s.getBytes())` and `Files.write(p, s.getBytes(cs), options...)`; `Files` must be
//! `java.nio.file.Files` through the file's imports (or written out), `String` must be `java.lang.String`.
//!
//! Fix: `Files.readString(p[, cs])` and `Files.writeString(p, s[, cs], options...)`. Both use UTF-8 without a charset,
//! so a UTF-8 charset (`StandardCharsets.UTF_8`, also qualified or statically imported) is dropped, and another charset
//! known to be a `Charset` (another constant of `StandardCharsets`, `Charset.forName(...)`, `Charset.defaultCharset()`)
//! is kept. Those fixes are safe. Deviating from the catalog, which marks the rule with ⚠️, they count as safe though
//! `readString` and `writeString` throw on malformed or unmappable characters where `new String` and `getBytes`
//! replace them: as GitHub issue #37 asks, and corrupt data fails instead of being changed silently.
//!
//! Without a charset, `new String` and `getBytes` use the platform's default charset, which is UTF-8 only since Java
//! 18 (JEP 400) and unless `file.encoding` sets another one; the rule does not know the project's Java version, so
//! that fix is unsafe, deviating from the issue, which asks for a safe fix. There is no fix for a charset name
//! (`"UTF-8"`), as `readString` and `writeString` take a `Charset` only and dropping the checked
//! `UnsupportedEncodingException` can make a `catch` fail to compile, for other charset expressions, whose type is
//! unknown, and for calls with comments in the replaced code.

use crate::lint::names::{imports, is_java_lang_string, names_type, qualified_name};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

const FILES: &str = "java.nio.file.Files";
const STANDARD_CHARSETS: &str = "java.nio.charset.StandardCharsets";
const CHARSET: &str = "java.nio.charset.Charset";

/// The charset of a conversion between bytes and a string, as far as the fix is concerned.
enum Charset<'t> {
    /// None given: the platform's default charset.
    Default,
    /// UTF-8, which `Files` uses without a charset.
    Utf8,
    /// Another expression known to be a `Charset`.
    Other(&'t Tree),
    /// A charset name or an expression of unknown type.
    Unknown,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(unit) = context.ancestors.first() else { return };
    match &tree.kind {
        K::NewClass { .. } => check_read(tree, unit, context, diagnostics),
        K::MethodInvocation { .. } => check_write(tree, unit, context, diagnostics),
        _ => {}
    }
}

/// Reports `new String(Files.readAllBytes(p)[, cs])`.
fn check_read(tree: &Tree, unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::NewClass { outer: None, type_args, ident, args, body: None } = &tree.kind else { return };
    let (Some(read), charset) = (args.first(), args.get(1)) else { return };
    let Some((files, [path])) = files_call(read, "readAllBytes", unit) else { return };
    if args.len() > 2 || !type_args.is_empty() || !is_java_lang_string(ident, unit) {
        return;
    }
    let diagnostic = Diagnostic::new(
        Rule::ReadWriteString,
        tree.start,
        "new String(Files.readAllBytes(...)) instead of Files.readString",
    );
    let charset = charset_of(charset, unit);
    let replacement =
        |charset: &str| format!("{}.readString({}{charset})", context.source(files), context.source(path));
    diagnostics.push(fixed(diagnostic, &charset, tree, context, |charset| {
        vec![Edit::new(tree.start..tree.end, replacement(charset))]
    }));
}

/// Reports `Files.write(p, s.getBytes([cs]), options...)`.
fn check_write(tree: &Tree, unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some((files, [_, bytes, ..])) = files_call(tree, "write", unit) else { return };
    let K::MethodInvocation { select, type_args, args } = &bytes.kind else { return };
    let K::MemberSelect { expr: string, name } = &select.kind else { return };
    if name != "getBytes" || !type_args.is_empty() || args.len() > 1 {
        return;
    }
    let K::MethodInvocation { select: write, .. } = &tree.kind else { return };
    let diagnostic = Diagnostic::new(
        Rule::ReadWriteString,
        tree.start,
        "Files.write(..., s.getBytes(...)) instead of Files.writeString",
    );
    let charset = charset_of(args.first(), unit);
    diagnostics.push(fixed(diagnostic, &charset, tree, context, |charset| {
        vec![
            Edit::new(write.start..write.end, format!("{}.writeString", context.source(files))),
            Edit::new(bytes.start..bytes.end, format!("{}{charset}", context.source(string))),
        ]
    }));
}

/// The qualifier `Files` and the arguments of the call of the method of `java.nio.file.Files`.
fn files_call<'t>(tree: &'t Tree, method: &str, unit: &Tree) -> Option<(&'t Tree, &'t [Tree])> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr: files, name } = &select.kind else { return None };
    (name == method && type_args.is_empty() && names_type(files, FILES, unit)).then_some((files, args.as_slice()))
}

/// The diagnostic with the fix that `edits` makes from the charset argument to write (empty or `, cs`): safe for a
/// known charset, unsafe for the default charset, none for an unknown one or with comments in the reported code.
fn fixed(
    diagnostic: Diagnostic,
    charset: &Charset,
    tree: &Tree,
    context: &Context,
    edits: impl FnOnce(&str) -> Vec<Edit>,
) -> Diagnostic {
    if context.tokens().has_comment(tree.start..tree.end) {
        return diagnostic;
    }
    match charset {
        Charset::Utf8 => diagnostic.with_fix(edits("")),
        Charset::Other(charset) => diagnostic.with_fix(edits(&format!(", {}", context.source(charset)))),
        Charset::Default => diagnostic.with_unsafe_fix(edits("")),
        Charset::Unknown => diagnostic,
    }
}

fn charset_of<'t>(charset: Option<&'t Tree>, unit: &Tree) -> Charset<'t> {
    let Some(charset) = charset else { return Charset::Default };
    let known = |name: &str| if name == "UTF_8" { Charset::Utf8 } else { Charset::Other(charset) };
    match &charset.kind {
        K::MemberSelect { expr, name } if names_type(expr, STANDARD_CHARSETS, unit) => known(name),
        K::Ident(name) if imports_standard_charset(unit, name) => known(name),
        K::MethodInvocation { select, .. } => match &select.kind {
            K::MemberSelect { expr, name }
                if (name == "forName" || name == "defaultCharset") && names_type(expr, CHARSET, unit) =>
            {
                Charset::Other(charset)
            }
            _ => Charset::Unknown,
        },
        _ => Charset::Unknown,
    }
}

/// Whether the file imports the constant `name` of `StandardCharsets` statically, alone or on demand.
fn imports_standard_charset(unit: &Tree, name: &str) -> bool {
    imports(unit).iter().any(|import| match &import.kind {
        K::Import { is_static: true, name: imported } => qualified_name(imported).is_some_and(|imported| {
            imported.strip_prefix(STANDARD_CHARSETS).is_some_and(|rest| rest == format!(".{name}") || rest == ".*")
        }),
        _ => false,
    })
}
