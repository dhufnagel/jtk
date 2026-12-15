//! A003: a field that is not private (Checkstyle VisibilityModifier).
//!
//! Allowed are `static final` fields, a public `serialVersionUID`, and fields with one of the annotations of the
//! option `ignore-annotations`, by default JUnit's `@Rule` and `@ClassRule` and Guava's `@VisibleForTesting`. As in
//! Checkstyle, an annotation matches by its qualified name, or by its simple name unless a single-type import names
//! another type so; a configured list replaces the default. The options `package-allowed` and `protected-allowed`
//! allow package-private and protected fields. Interface and annotation constants are not fields in this sense.

use super::{qualified_name, simple_name, single_type_imports};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Modifier, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Vars(vars) = &tree.kind else { return };
    let is_field = match context.parent().map(|p| &p.kind) {
        Some(K::Class(class)) => !matches!(class.kind, ClassKind::Interface | ClassKind::Annotation),
        Some(K::NewClass { .. }) => true,
        _ => false,
    };
    if !is_field {
        return;
    }
    let options = &context.options.visibility_modifier;
    let mods = &vars[0].mods;
    let is_public = mods.has(Modifier::Public);
    let is_protected = mods.has(Modifier::Protected);
    if mods.has(Modifier::Private)
        || (is_protected && options.protected_allowed)
        || (!is_public && !is_protected && options.package_allowed)
        || (mods.has(Modifier::Static) && mods.has(Modifier::Final))
        || has_ignored_annotation(&mods.annotations, &options.ignore_annotations, context)
    {
        return;
    }
    for var in vars {
        if !(is_public && var.name == "serialVersionUID") {
            let message = format!("Variable '{}' must be private and have accessor methods", var.name);
            diagnostics.push(Diagnostic::new(Rule::VisibilityModifier, var.name_pos, message));
        }
    }
}

fn has_ignored_annotation(annotations: &[Tree], ignored: &[String], context: &Context) -> bool {
    annotations.iter().any(|annotation| {
        let K::Annotation { ty, .. } = &annotation.kind else { return false };
        let name = qualified_name(ty);
        ignored.contains(&name)
            || ignored.iter().any(|i| simple_name(i) == name) && !imports_other_type(&name, ignored, context)
    })
}

/// Whether the file imports a type with the simple name other than the ignored annotations.
fn imports_other_type(simple: &str, ignored: &[String], context: &Context) -> bool {
    single_type_imports(context.ancestors[0]).any(|name| simple_name(&name) == simple && !ignored.contains(&name))
}
