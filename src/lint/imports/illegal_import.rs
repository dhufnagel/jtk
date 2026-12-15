//! I002: an import from the `sun` packages or others set in `illegal-pkgs` (Checkstyle IllegalImport, PMD
//! DontImportSun): they are JDK internals that can change or disappear in any release. `illegal-classes` forbids
//! single imports, such as `java.util.logging.Logger` in a project that logs through a facade.
//!
//! As in Checkstyle, an import's name is the whole name after `import` or `import static`: `a.b.C.member` for a
//! static import, `a.b.*` on demand. A package matches the names that start with it and a `.`; a class matches only
//! its own name, so `import static java.util.logging.Logger.getLogger`, `java.util.logging.Logger.Nested` and
//! `java.util.logging.Logger.*` are not illegal for `java.util.logging.Logger`. With `regexp`, the entries are
//! regular expressions that match the whole name, packages followed by `.` and anything, so
//! `java\.util\.logging\.Logger(\..*)?` forbids the class with its members and nested classes.

use super::imported_name;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::Tree;

pub fn check(import: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let name = imported_name(import, context.text);
    if context.options.illegal_import.is_illegal(&name) {
        diagnostics.push(Diagnostic::new(Rule::IllegalImport, import.start, format!("Illegal import - {name}")));
    }
}
