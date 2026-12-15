//! How a fix writes a reference to a class: by its simple name, adding the import if needed, or by its qualified
//! name when the simple name may refer to another type.

use crate::lint::Edit;
use crate::lint::design::package_name;
use crate::lint::names::{declares_type, imports, type_import};
use crate::lint::tree::{Context, for_each_descendant};
use jtk_parser::ast::{K, Tree};

/// The edit that imports the type `qualified` in sorted position: it rewrites the first type import that sorts after
/// it, or the last import, so that the edits of two calls overlap and only one of them is applied per round. `None`
/// without imports.
pub(in crate::lint) fn import_edit(unit: &Tree, qualified: &str, context: &Context) -> Option<Edit> {
    let all = imports(unit);
    let next = all.iter().find(|i| type_import(i).is_some_and(|(name, _)| name.as_str() > qualified));
    Some(match next {
        Some(next) => Edit::new(next.start..next.end, format!("import {qualified};\n{}", context.source(next))),
        None => {
            let last = all.last()?;
            Edit::new(last.start..last.end, format!("{}\nimport {qualified};", context.source(last)))
        }
    })
}

/// How a fix refers to a class it writes.
pub(in crate::lint) enum Reference {
    /// By the simple name, which already refers to it.
    Simple,
    /// By the simple name, with this edit that imports it.
    Import(Edit),
    /// By the qualified name, as the simple name may refer to another type or the class cannot be imported.
    Qualified,
}

/// How a fix refers to the class `qualified`.
pub(in crate::lint) fn reference(unit: &Tree, qualified: &str, context: &Context) -> Reference {
    let (package, simple) = qualified.rsplit_once('.').unwrap_or(("", qualified));
    let type_imports: Vec<(String, bool)> = imports(unit).iter().filter_map(type_import).collect();
    let single = type_imports.iter().find(|(name, on_demand)| !on_demand && name.rsplit('.').next() == Some(simple));
    let declared = declares_type(unit, simple);
    match single {
        Some((name, _)) if name == qualified && !declared => return Reference::Simple,
        Some(_) => return Reference::Qualified,
        None if declared => return Reference::Qualified,
        None if package_name(unit) == package => return Reference::Simple,
        None => {}
    }
    // Without a single-type import, a simple name already used in the file may refer to a type of the same package
    // or an inherited member type.
    let used = uses_simple_name(unit, simple);
    let on_demand = type_imports.iter().any(|(name, on_demand)| *on_demand && name == package);
    match import_edit(unit, qualified, context) {
        _ if used && on_demand => Reference::Simple,
        Some(edit) if !used => Reference::Import(edit),
        _ => Reference::Qualified,
    }
}

/// Whether the simple name `simple` appears outside the imports.
fn uses_simple_name(unit: &Tree, simple: &str) -> bool {
    let mut used = false;
    for_each_descendant(unit, &mut |tree, _| {
        used |= matches!(&tree.kind, K::Ident(name) if name == simple);
        !used && !matches!(tree.kind, K::Import { .. })
    });
    used
}

/// The name by which a fix refers to the class `qualified`: the simple name, with the edit that imports it pushed to
/// `edits` if needed, or the qualified name.
pub(in crate::lint) fn class_name<'q>(
    unit: &Tree,
    qualified: &'q str,
    context: &Context,
    edits: &mut Vec<Edit>,
) -> &'q str {
    let simple = qualified.rsplit('.').next().unwrap_or(qualified);
    match reference(unit, qualified, context) {
        Reference::Simple => simple,
        Reference::Import(edit) => {
            edits.push(edit);
            simple
        }
        Reference::Qualified => qualified,
    }
}
