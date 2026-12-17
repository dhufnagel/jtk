//! M064: `final` on an instance field, the opposite of M012 (asked for in GitHub issue #16, for code bases that never
//! write `final` by hand, such as CDI beans with field injection or JPA entities). Fields of classes, enums, enum
//! constant bodies, anonymous classes and compact source files are checked; `static` fields, fields of interfaces
//! and annotation types (implicitly `static`) and record components are not. A declaration of several fields is
//! reported once.
//!
//! The fix removes the keyword and keeps annotations, other modifiers and comments. It is unsafe, unlike the issue
//! says, where the field may be a constant variable: of a primitive type or `String`, with a value made of literals,
//! names and operators (`final String LABEL = "a"`). Without `final` it would no longer be a constant, so a `case
//! LABEL` or an annotation value naming it would not compile, and concatenations with it would no longer be folded.
//!
//! Option `only-annotated`: the annotations, by qualified name, of the classes whose fields are checked (all if
//! empty), such as `jakarta.enterprise.context.ApplicationScoped`; matched like A002's `ignore-annotated`. M064 is
//! never selected together with M012 (see "Conflicting rules" in the README).

use crate::lint::names::has_annotation;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Modifier, Tree};

use super::shared_b::{final_keywords, may_be_constant};
use crate::lint::tree::modifier_removal;

pub fn check<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    let K::Vars(vars) = &tree.kind else { return };
    let Some(first) = vars.first() else { return };
    if first.mods.has(Modifier::Static) || !is_checked_class(context) {
        return;
    }
    let names: Vec<String> = vars.iter().map(|v| format!("'{}'", v.name)).collect();
    let message = match names.as_slice() {
        [name] => format!("Field {name} should not be final"),
        _ => format!("Fields {} should not be final", names.join(", ")),
    };
    let may_be_constant = vars.iter().any(|var| may_be_constant(var, context.ancestors[0]));
    for keyword in final_keywords(&first.mods) {
        let fix = vec![modifier_removal(keyword.clone(), context.text)];
        let diagnostic = Diagnostic::new(Rule::NoFinalField, keyword.start, message.clone());
        diagnostics.push(if may_be_constant { diagnostic.with_unsafe_fix(fix) } else { diagnostic.with_fix(fix) });
    }
}

/// Whether the declaration, whose parent is the checked tree's parent, declares fields of a class whose fields are
/// checked: instance fields are possible there, and the class has one of the `only-annotated` annotations if any.
fn is_checked_class(context: &Context) -> bool {
    let only_annotated = &context.options.no_final_field.only_annotated;
    match context.parent().map(|p| &p.kind) {
        Some(K::Class(class)) if matches!(class.kind, ClassKind::Class | ClassKind::Enum) => {
            only_annotated.is_empty() || has_annotation(&class.mods.annotations, only_annotated, context.ancestors[0])
        }
        Some(K::NewClass { .. } | K::CompilationUnit { .. }) => only_annotated.is_empty(),
        _ => false,
    }
}
