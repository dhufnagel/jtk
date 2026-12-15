//! Type names as the file writes them, resolved without a classpath: the qualified names of name trees, the file's
//! imports, the types it declares, and whether a written type or annotation names a given class.

use crate::lint::tree::for_each_descendant;
use jtk_parser::ast::{K, Mods, Tree};

/// The qualified name of a type or package (or annotation) without type arguments and annotations: `a.b.C<D>` is
/// `a.b.C`.
pub(in crate::lint) fn qualified_name(tree: &Tree) -> String {
    match &tree.kind {
        K::Ident(name) | K::Primitive(name) => name.clone(),
        K::MemberSelect { expr, name } => format!("{}.{name}", qualified_name(expr)),
        K::Parameterized { base, .. } | K::Annotated { base, .. } => qualified_name(base),
        _ => String::new(),
    }
}

/// The imports of the compilation unit.
pub(in crate::lint) fn imports(unit: &Tree) -> &[Tree] {
    match &unit.kind {
        K::CompilationUnit { imports, .. } => imports,
        _ => &[],
    }
}

/// The name a non-static import imports, and whether it is on demand: `import a.b.*;` imports `a.b` on demand.
pub(in crate::lint) fn type_import(import: &Tree) -> Option<(String, bool)> {
    let K::Import { is_static: false, name } = &import.kind else { return None };
    match &name.kind {
        K::MemberSelect { expr, name } if name == "*" => Some((qualified_name(expr), true)),
        _ => Some((qualified_name(name), false)),
    }
}

/// Whether the file declares a class or type parameter named `simple` anywhere.
pub(in crate::lint) fn declares_type(unit: &Tree, simple: &str) -> bool {
    let mut found = false;
    for_each_descendant(unit, &mut |tree, _| {
        found |= match &tree.kind {
            K::Class(class) => class.name == simple,
            K::TypeParameter { name, .. } => name == simple,
            _ => false,
        };
        !found
    });
    found
}

/// Whether the simple name `simple` refers to the type `qualified` through the file's imports: it is imported by a
/// single-type import, or by an on-demand import of its package while no other type of that name is imported or
/// declared in the file.
pub(in crate::lint) fn imports_type(unit: &Tree, simple: &str, qualified: &str) -> bool {
    let Some((package, last)) = qualified.rsplit_once('.') else { return false };
    if last != simple {
        return false;
    }
    let mut single = None;
    let mut on_demand = false;
    for (name, is_on_demand) in imports(unit).iter().filter_map(type_import) {
        if is_on_demand {
            on_demand |= name == package;
        } else if name.rsplit('.').next() == Some(simple) {
            single = Some(name);
        }
    }
    match single {
        Some(name) => name == qualified,
        None => on_demand && !declares_type(unit, simple),
    }
}

/// Whether the type or qualifier `tree` names the type `qualified`, by its qualified name or by an imported simple
/// name.
pub(in crate::lint) fn names_type(tree: &Tree, qualified: &str, unit: &Tree) -> bool {
    match &tree.kind {
        K::Ident(simple) => imports_type(unit, simple, qualified),
        K::MemberSelect { .. } => qualified_name(tree) == qualified,
        K::Parameterized { base, .. } | K::Annotated { base, .. } => names_type(base, qualified, unit),
        _ => false,
    }
}

/// Whether the qualifier is `String` or `java.lang.String`, and `String` is not declared or imported in the file.
pub(in crate::lint) fn is_java_lang_string(tree: &Tree, unit: &Tree) -> bool {
    match &tree.kind {
        K::Ident(name) => {
            name == "String"
                && !declares_type(unit, name)
                && !imports(unit)
                    .iter()
                    .filter_map(type_import)
                    .any(|(import, on_demand)| !on_demand && import.rsplit('.').next() == Some(name))
        }
        K::MemberSelect { .. } => names_type(tree, "java.lang.String", unit),
        _ => false,
    }
}

/// Whether the modifiers have an annotation naming the type `qualified`, resolved like [`names_type`]. Stricter than
/// [`has_annotation`], which also accepts the bare simple name.
pub(in crate::lint) fn has_annotation_of_type(mods: &Mods, qualified: &str, unit: &Tree) -> bool {
    mods.annotations.iter().any(|a| matches!(&a.kind, K::Annotation { ty, .. } if names_type(ty, qualified, unit)))
}

/// Whether a single-type import imports a type named `simple`.
pub(in crate::lint) fn imports_simple_name(unit: &Tree, simple: &str) -> bool {
    imports(unit)
        .iter()
        .filter_map(type_import)
        .any(|(name, on_demand)| !on_demand && name.rsplit('.').next() == Some(simple))
}
