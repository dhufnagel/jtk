//! X005: names of methods, types or fields that match a configured pattern, for naming conventions the N rules, with
//! one pattern per kind of element, cannot express, such as "lookups by id are called `get…`, searches `find…`" or "no
//! `…Manager` classes" (GitHub issue #23).
//!
//! The option `forbidden` lists entries `{ kind, pattern, visibility, message }`; the first entry that matches a
//! declaration is reported at its name:
//! - `kind`: `"method"` (default), `"type"` (classes, interfaces, enums, records and annotation types, local ones
//!   too) or `"field"` (fields of classes, interfaces and anonymous classes; not enum constants, record components or
//!   local variables, which are no fields the code declares as such).
//! - `pattern`: a regular expression searched for in the name, anchored only where it says so: `^get[A-Z]` matches
//!   `getName`, `(Impl|Manager)$` matches `UserManager`, `^find([A-Z]\w*)?ById$` matches `findUserById` but not
//!   `findUserByIdOrNull`, unlike the whole-name patterns of other options (`NamePattern`). An invalid pattern is an
//!   error of the configuration.
//! - `visibility`: the access levels checked, `public`, `protected`, `package-private` and `private`, all if missing.
//!   As in N004, members of interfaces and annotation types without modifier are public; other declarations without
//!   modifier, also members of anonymous classes and local classes, are package-private.
//! - `message`: why the name is forbidden or what to name it instead, as in `Method name 'getName' is forbidden:
//!   private methods name the result`; without it, the message names the pattern, as in `Type name 'UserManager'
//!   matches the forbidden pattern '(Impl|Manager)$'`.
//!
//! Skipped: constructors, methods annotated with `@Override` (their name is the supertype's), and declarations of
//! any kind annotated with one of the option `ignore-annotated`, by qualified name, such as `jakarta.ws.rs.GET`.
//! Methods that implement or override one without `@Override` are reported, as are elements of annotation types and
//! explicit record accessors. Without `forbidden` entries, the rule reports nothing; it is not in the default set.

use crate::lint::design::{has_annotation, has_override};
use crate::lint::naming::{access_modifier, is_field};
use crate::lint::options::{DeclarationKind, ForbiddenPattern};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, MethodDecl, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    match &tree.kind {
        K::Method(method) if !has_fixed_name(method) => {
            let violation = check_name(DeclarationKind::Method, &method.name, method.name_pos, &method.mods, context);
            diagnostics.extend(violation);
        }
        K::Class(class) => {
            diagnostics.extend(check_name(DeclarationKind::Type, &class.name, class.name_pos, &class.mods, context));
        }
        K::Vars(vars) if is_field(context) => {
            let violations =
                vars.iter().filter_map(|v| check_name(DeclarationKind::Field, &v.name, v.name_pos, &v.mods, context));
            diagnostics.extend(violations);
        }
        _ => {}
    }
}

/// Whether a method's name is not its own to choose: constructors and methods with `@Override`.
fn has_fixed_name(method: &MethodDecl) -> bool {
    method.ret.is_none() || has_override(&method.mods)
}

/// The violation of the first entry that forbids the name of a declaration of the kind, at `offset`, unless an
/// annotation of `ignore-annotated` skips the declaration.
fn check_name(kind: DeclarationKind, name: &str, offset: usize, mods: &Mods, context: &Context) -> Option<Diagnostic> {
    let options = &context.options.forbidden_name;
    if has_annotation(&mods.annotations, &options.ignore_annotated, context.ancestors[0]) {
        return None;
    }
    let access = access_modifier(mods, context);
    let forbidden = options.forbidden.iter().find(|entry| entry.forbids(kind, access, name))?;
    Some(Diagnostic::new(Rule::ForbiddenName, offset, message(kind, name, forbidden)))
}

fn message(kind: DeclarationKind, name: &str, forbidden: &ForbiddenPattern) -> String {
    let kind = match kind {
        DeclarationKind::Method => "Method",
        DeclarationKind::Type => "Type",
        DeclarationKind::Field => "Field",
    };
    match &forbidden.message {
        Some(message) => format!("{kind} name '{name}' is forbidden: {message}"),
        None => format!("{kind} name '{name}' matches the forbidden pattern '{}'", forbidden.pattern.as_str()),
    }
}
