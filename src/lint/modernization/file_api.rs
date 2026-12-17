//! M044: the `java.io.File` API instead of `java.nio.file` (Modernizer java.io.File, FileInputStream, FileReader,
//! FileWriter; Picnic FileRules): `Path` and `Files` report errors with exceptions rather than `false`, and know
//! symbolic links, attributes and other file systems. In the default set, as GitHub issue #37 asks.
//!
//! Reports constructor calls of `java.io.File`, `FileInputStream`, `FileOutputStream`, `FileReader` and `FileWriter`
//! (through the file's imports, or written out; anonymous subclasses too), and calls of `File.createTempFile`.
//! Declarations of these types are not reported: they are often dictated by APIs, and the call that creates the
//! object is where the code would change.
//!
//! The fix is offered only where the replacement is local:
//! - safe: `new File(s).toPath()` becomes `Path.of(s)`, which accepts the same `String` or `URI` and fails the same
//!   way; `Path` is imported unless the simple name is taken, else written out. Not for two arguments (a parent of
//!   type `File` would not compile, an empty parent means the root), anonymous subclasses or comments in the call.
//! - unsafe: `File.createTempFile(prefix, suffix)` becomes `Files.createTempFile(prefix, suffix).toFile()` (Picnic
//!   FilesCreateTempFileToFile), which creates the file readable by its owner only and accepts prefixes shorter than
//!   three characters. Not with a directory, which `File.createTempFile` takes as `null` for the default one.
//!
//! The streams, readers and writers have no fix: `Files.newInputStream`, `Files.newBufferedReader` and others return
//! other types, throw other exceptions (`NoSuchFileException`) and need a `Path` instead of a `String` or `File`.
//!
//! Gated to Java 11 (`Path.of`), although `java.nio.file` exists since Java 7: the rules do not know the Java version
//! to write `Paths.get` instead, which M043 reports from Java 11.

use crate::lint::class_reference::class_name;
use crate::lint::names::{names_type, simple_name};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

/// The `java.io` types whose construction is reported.
const REPORTED_TYPES: &[&str] = &[
    "java.io.File",
    "java.io.FileInputStream",
    "java.io.FileOutputStream",
    "java.io.FileReader",
    "java.io.FileWriter",
];

const FILE: &str = "java.io.File";
const PATH: &str = "java.nio.file.Path";
const FILES: &str = "java.nio.file.Files";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    match &tree.kind {
        K::NewClass { ident, .. } => check_construction(tree, ident, context, diagnostics),
        K::MethodInvocation { .. } => check_create_temp_file(tree, context, diagnostics),
        _ => {}
    }
}

/// Reports `new File(...)` and the like, with the fix of `new File(s).toPath()`.
fn check_construction(tree: &Tree, ident: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(unit) = context.ancestors.first() else { return };
    let Some(qualified) = REPORTED_TYPES.iter().find(|qualified| names_type(ident, qualified, unit)) else { return };
    let message = format!("new {} instead of java.nio.file", simple_name(qualified));
    let diagnostic = Diagnostic::new(Rule::FileApi, tree.start, message);
    let edits = if *qualified == FILE { to_path_edits(tree, unit, context) } else { None };
    diagnostics.push(match edits {
        Some(edits) => diagnostic.with_fix(edits),
        None => diagnostic,
    });
}

/// The edits that replace `new File(s).toPath()` by `Path.of(s)`, with the import of `Path` if needed.
fn to_path_edits(tree: &Tree, unit: &Tree, context: &Context) -> Option<Vec<Edit>> {
    let K::NewClass { outer: None, type_args, args, body: None, .. } = &tree.kind else { return None };
    let [name] = args.as_slice() else { return None };
    let call = context.grandparent().filter(|call| is_to_path_call(call, tree))?;
    let tokens = context.tokens();
    let has_comment = tokens.has_comment(tree.start..name.start) || tokens.has_comment(name.end..call.end);
    if !type_args.is_empty() || has_comment {
        return None;
    }
    let mut edits = Vec::new();
    let path = class_name(unit, PATH, context, &mut edits);
    edits.push(Edit::new(call.start..call.end, format!("{path}.of({})", context.source(name))));
    Some(edits)
}

/// Whether `call` is `receiver.toPath()`.
fn is_to_path_call(call: &Tree, receiver: &Tree) -> bool {
    let K::MethodInvocation { select, type_args, args } = &call.kind else { return false };
    let K::MemberSelect { expr, name } = &select.kind else { return false };
    expr.start == receiver.start
        && expr.end == receiver.end
        && name == "toPath"
        && type_args.is_empty()
        && args.is_empty()
}

/// Reports `File.createTempFile(...)`, with the unsafe fix `Files.createTempFile(prefix, suffix).toFile()` for two
/// arguments.
fn check_create_temp_file(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return };
    let K::MemberSelect { expr: qualifier, name } = &select.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    if name != "createTempFile" || !type_args.is_empty() || !names_type(qualifier, FILE, unit) {
        return;
    }
    let diagnostic = Diagnostic::new(Rule::FileApi, tree.start, "File.createTempFile instead of Files.createTempFile");
    if args.len() != 2 || context.tokens().has_comment(select.start..select.end) {
        return diagnostics.push(diagnostic);
    }
    let mut edits = Vec::new();
    let files = class_name(unit, FILES, context, &mut edits);
    edits.push(Edit::new(select.start..select.end, format!("{files}.createTempFile")));
    edits.push(Edit::new(tree.end..tree.end, ".toFile()"));
    diagnostics.push(diagnostic.with_unsafe_fix(edits));
}
