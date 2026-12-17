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
use crate::lint::names::names_type;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

/// The `java.io` types whose construction is reported.
const TYPES: &[&str] = &[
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
    if matches!(tree.kind, K::MethodInvocation { .. }) {
        return check_create_temp_file(tree, context, diagnostics);
    }
    let K::NewClass { ident, .. } = &tree.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    let Some(qualified) = TYPES.iter().find(|qualified| names_type(ident, qualified, unit)) else { return };
    let simple = qualified.rsplit('.').next().unwrap_or(qualified);
    let diagnostic = Diagnostic::new(Rule::FileApi, tree.start, format!("new {simple} instead of java.nio.file"));
    diagnostics.push(match to_path_edits(tree, qualified, unit, context) {
        Some(edits) => diagnostic.with_fix(edits),
        None => diagnostic,
    });
}

/// The edits that replace `new File(s).toPath()` by `Path.of(s)`, with the import of `Path` if needed.
fn to_path_edits(tree: &Tree, qualified: &str, unit: &Tree, context: &Context) -> Option<Vec<Edit>> {
    let K::NewClass { outer: None, type_args, args, body: None, .. } = &tree.kind else { return None };
    let [name] = args.as_slice() else { return None };
    let (Some(select), Some(call)) = (context.parent(), context.grandparent()) else { return None };
    let is_to_path =
        matches!(&select.kind, K::MemberSelect { expr, name } if expr.start == tree.start && name == "toPath");
    let is_call = matches!(&call.kind, K::MethodInvocation { select: s, type_args, args } if s.start == select.start
        && s.end == select.end && type_args.is_empty() && args.is_empty());
    let tokens = context.tokens();
    let has_comment = tokens.has_comment(tree.start..name.start) || tokens.has_comment(name.end..call.end);
    if qualified != FILE || !type_args.is_empty() || !is_to_path || !is_call || has_comment {
        return None;
    }
    let mut edits = Vec::new();
    let path = class_name(unit, PATH, context, &mut edits);
    edits.push(Edit::new(call.start..call.end, format!("{path}.of({})", context.source(name))));
    Some(edits)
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
