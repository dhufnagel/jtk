//! X009: types with an annotation that do not extend the class or implement the interface a configured rule
//! requires, such as test classes annotated with `@QuarkusTest` that must extend a shared base class (GitHub issue
//! #27). Reported at the type's name, without a fix.
//!
//! The option `rules` lists entries `{ annotation, extends, message }`; each entry whose annotation a type has is
//! checked on its own:
//! - `annotation`: the annotation, by simple name (`QuarkusTest`), which matches any annotation of that simple name,
//!   or by qualified name (`io.quarkus.test.junit.QuarkusTest`), which matches it written qualified or by a simple
//!   name unless a single-type import names another type so, as the options listing annotations do elsewhere.
//! - `extends`: the class the type must extend or the interface it must implement (an interface: extend), by
//!   qualified name. The type itself is not reported.
//! - `message`: why, shown after the required type, as in `Type 'OrderTest' annotated with @QuarkusTest must extend
//!   com.example.testing.BaseIntegrationTest: it manages the transactions`.
//!
//! The direct supertypes are resolved without a classpath, as Java's scopes do: by qualified name, a member type of
//! an enclosing type, a top-level type of the file, a single-type import, and otherwise a type of the file's package,
//! of a package imported on demand or of `java.lang`, the first the project declares (`names::type_name_candidates`).
//! Indirect supertypes come from the project index, which knows the supertypes of all top-level and member types of
//! the project; it is read only when X009 has rules and the file mentions the simple name of one of their
//! annotations.
//!
//! A supertype outside the project, other than the required one, may extend it (`NotFoundException` extends
//! `WebApplicationException`), so the type is not reported, unless the project declares the required type, which no
//! type outside the project can extend, and the supertype is named certainly: by a qualified name, a single-type
//! import or a type of the file. A simple name that is none of these and no type of the project's package or of a
//! package imported on demand may also be an inherited member type, a local class or a type imported statically,
//! which this resolution does not see, so it is not reported either: also `extends Object`. For the same reason,
//! without the project index (as in the language server) only types without supertypes and those with the required
//! one written directly are decided. Without rules, the rule reports nothing; it is not in the default set.

use std::collections::HashSet;

use crate::lint::names::{has_annotation, package_name, simple_name, supertype_candidates};
use crate::lint::options::SupertypeRule;
use crate::lint::project::{ProjectIndex, annotation_names};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    let name = type_qualified_name(class, context);
    for rule in &context.options.required_supertype.rules {
        if is_annotated(class, rule, unit, context.text)
            && name != rule.extends
            && !may_inherit(&name, class, &rule.extends, unit, context.project)
        {
            diagnostics.push(Diagnostic::new(Rule::RequiredSupertype, class.name_pos, message(class, rule)));
        }
    }
}

/// Whether the class has the rule's annotation: by qualified name or an imported simple name if the rule names it
/// qualified, by its simple name if not.
fn is_annotated(class: &ClassDecl, rule: &SupertypeRule, unit: &Tree, text: &str) -> bool {
    if rule.annotation.contains('.') {
        has_annotation(&class.mods.annotations, std::slice::from_ref(&rule.annotation), unit)
    } else {
        annotation_names(&class.mods.annotations, text).any(|name| name == rule.annotation)
    }
}

/// Whether the class of the qualified name `name` inherits the type `target` or may inherit it: directly, or through
/// the supertypes of the project's types. A supertype the project does not declare may inherit `target`, unless it
/// is named certainly (by a qualified name, an import or a type of the file) and the project declares `target`,
/// which no type outside the project can extend.
fn may_inherit(name: &str, class: &ClassDecl, target: &str, unit: &Tree, project: Option<&ProjectIndex>) -> bool {
    let target_in_project = project.is_some_and(|p| p.declares_qualified_type(target));
    let mut pending = supertype_candidates(name, class, unit);
    let mut visited = HashSet::new();
    while let Some(candidates) = pending.pop() {
        let declared = project.and_then(|p| candidates.iter().find(|c| p.declares_qualified_type(c)));
        match (project, declared) {
            (_, Some(name)) if name == target => return true,
            (Some(project), Some(name)) => {
                if visited.insert(name.clone()) {
                    pending.extend(project.supertypes(name).iter().cloned());
                }
            }
            _ if candidates.iter().any(|c| c == target) => return true,
            _ if candidates.len() > 1 || !target_in_project => return true,
            _ => {}
        }
    }
    false
}

/// The qualified name of a top-level or member class (`a.b.Outer.Inner`); local classes get one of the same form.
fn type_qualified_name(class: &ClassDecl, context: &Context) -> String {
    let package = package_name(context.ancestors[0]);
    let enclosing = context.ancestors.iter().filter_map(|tree| match &tree.kind {
        K::Class(outer) => Some(outer.name.as_str()),
        _ => None,
    });
    let names: Vec<&str> = Some(package.as_str())
        .filter(|p| !p.is_empty())
        .into_iter()
        .chain(enclosing)
        .chain([class.name.as_str()])
        .collect();
    names.join(".")
}

fn message(class: &ClassDecl, rule: &SupertypeRule) -> String {
    let annotation = simple_name(&rule.annotation);
    let required = format!("Type '{}' annotated with @{annotation} must extend {}", class.name, rule.extends);
    match &rule.message {
        Some(message) => format!("{required}: {message}"),
        None => required,
    }
}
