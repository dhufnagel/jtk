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
//! The direct supertypes are resolved without a classpath: by qualified name, a single-type import, a type of the
//! file, and otherwise a type of the file's package, of a package imported on demand or of `java.lang`, the first the
//! project declares. Indirect supertypes come from the project index, which knows the supertypes of all top-level and
//! member types of the project; it is read only when X009 has rules and the file mentions the simple name of one of
//! their annotations.
//!
//! A supertype outside the project, other than the required one, may extend it only if the required type is outside
//! the project too: then the type is not reported, as it may (`NotFoundException` extends `WebApplicationException`),
//! and is reported only if the project declares the required type, which no type outside the project can extend.
//! For the same reason, without the project index (as in the language server) only types without supertypes and
//! those with the required one written directly are decided. Without rules, the rule reports nothing; it is not in
//! the default set.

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
    for rule in &context.options.required_supertype.rules {
        if is_annotated(class, rule, unit, context.text)
            && qualified_name(class, context) != rule.extends
            && inherits(class, &rule.extends, unit, context.project) == Inherits::No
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

/// Whether a type has a supertype, as far as known.
#[derive(PartialEq)]
enum Inherits {
    Yes,
    No,
    /// A supertype outside the project, other than the required one, may inherit it.
    Unknown,
}

/// Whether the class inherits the type `target`: directly, or through the supertypes of the project's types. A
/// supertype outside the project (or any other than `target` without the project index) cannot inherit `target` if
/// the project declares it; otherwise whether it does is unknown.
fn inherits(class: &ClassDecl, target: &str, unit: &Tree, project: Option<&ProjectIndex>) -> Inherits {
    let target_in_project = project.is_some_and(|p| p.declares_type(target));
    let mut pending = supertype_candidates(class, unit);
    let mut visited = HashSet::new();
    let mut unknown = false;
    while let Some(candidates) = pending.pop() {
        let declared = project.and_then(|p| Some((p, candidates.iter().find(|c| p.declares_type(c))?)));
        match declared {
            Some((_, name)) if name == target => return Inherits::Yes,
            Some((project, name)) => {
                if visited.insert(name.clone()) {
                    pending.extend(project.supertypes(name).iter().cloned());
                }
            }
            None if candidates.iter().any(|c| c == target) => return Inherits::Yes,
            None => unknown |= !target_in_project,
        }
    }
    if unknown { Inherits::Unknown } else { Inherits::No }
}

/// The qualified name of a top-level or member class (`a.b.Outer.Inner`); local classes get one of the same form.
fn qualified_name(class: &ClassDecl, context: &Context) -> String {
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
