//! X007: annotations that require or forbid other annotations and attributes on the element they annotate, for
//! framework combinations that must or must not appear together, such as a scheduler annotation that must declare its
//! cluster behaviour or a relation attribute a team bans (GitHub issue #25).
//!
//! The option `rules` lists entries `{ annotation, when, requires-one-of, requires, forbids, requires-attributes,
//! forbids-attributes, forbids-attribute-values, message }`. Each entry applies to every occurrence of `annotation`
//! on a type, method, constructor, field, enum constant, parameter of a method or constructor, or record component
//! (not on local variables or lambda parameters), if `when` is missing or that annotation is present on the same
//! element too. Each violated constraint is reported at the
//! annotation, one diagnostic per missing or forbidden annotation, attribute or value:
//! - `requires-one-of`: at least one of the annotations is present, as in `@Scheduled requires one of @ClusterWide,
//!   @NodeLocal`.
//! - `requires`: all of the annotations are present (not in the issue, the counterpart of `requires-one-of`).
//! - `forbids`: none of the annotations is present.
//! - `requires-attributes` and `forbids-attributes`: the annotation sets, or does not set, the attributes; the
//!   shorthand `@A(x)` sets `value`. Defaults of attributes the annotation does not write are unknown.
//! - `forbids-attribute-values`: a table attribute → value; the value as written, trimmed, equals the configured one,
//!   so `{ orphanRemoval = "true" }` (or `true`) matches `orphanRemoval = true` and `{ fetch = "FetchType.EAGER" }`
//!   matches `fetch = FetchType.EAGER` but not `fetch = EAGER`. A string literal also matches its content (`"legacy"`
//!   matches `schema = "legacy"`), and an element of an array value matches as the array does (`cascade =
//!   { CascadeType.PERSIST, CascadeType.ALL }` matches `CascadeType.ALL`). TOML integers stand for their decimal
//!   text; other values must be strings or booleans.
//! - `message`: why, appended to each diagnostic of the entry.
//!
//! Annotations are named by simple name, which matches any annotation of that simple name, or by qualified name,
//! which matches the qualified name or the simple name unless a single-type import names another type so. The rule
//! is purely syntactic: it sees the annotations as written, not meta-annotations, inherited annotations or constants'
//! values. An entry without constraint is an error of the configuration. Without entries, the rule reports nothing; it
//! is not in the default set.

use crate::lint::names::{annotation_argument, refers_to_simple_or_qualified, simple_name};
use crate::lint::naming::is_field;
use crate::lint::options::AnnotationConstraint;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    if context.options.annotation_constraint.rules.is_empty() {
        return;
    }
    let mut check_mods = |mods: &Mods| check_element(&mods.annotations, context, diagnostics);
    match &tree.kind {
        K::Class(class) => {
            check_mods(&class.mods);
            class.record_components.iter().for_each(|component| check_mods(&component.mods));
            class.enum_constants.iter().for_each(|constant| check_mods(&constant.mods));
        }
        K::Method(method) => {
            check_mods(&method.mods);
            method.params.iter().for_each(|param| check_mods(&param.mods));
        }
        K::Vars(vars) if is_field(context) => vars.iter().for_each(|var| check_mods(&var.mods)),
        _ => {}
    }
}

/// Reports the violations of the entries that apply to the annotations of one element.
fn check_element(annotations: &[Tree], context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let element = Element { annotations, context };
    for annotation in annotations {
        let entries = context.options.annotation_constraint.rules.iter();
        for entry in entries.filter(|entry| element.applies(entry, annotation)) {
            let subject = subject(entry);
            for violation in element.violations(entry, annotation) {
                let message = match &entry.message {
                    Some(message) => format!("{subject} {violation}: {message}"),
                    None => format!("{subject} {violation}"),
                };
                diagnostics.push(Diagnostic::new(Rule::AnnotationConstraint, annotation.start, message));
            }
        }
    }
}

/// The annotations of a type, member, parameter or record component.
struct Element<'a, 't> {
    annotations: &'a [Tree],
    context: &'a Context<'t>,
}

impl Element<'_, '_> {
    /// Whether the element has an annotation of the configured name.
    fn has(&self, configured: &str) -> bool {
        let unit = self.context.ancestors[0];
        self.annotations.iter().any(|a| is_annotation(a, configured, unit))
    }

    /// Whether the entry constrains the annotation of the element: it names it, and the element has the `when` one.
    fn applies(&self, entry: &AnnotationConstraint, annotation: &Tree) -> bool {
        is_annotation(annotation, &entry.annotation, self.context.ancestors[0])
            && entry.when.as_deref().is_none_or(|when| self.has(when))
    }

    /// What the annotation and the element violate of the entry, such as `requires @NodeLocal`.
    fn violations(&self, entry: &AnnotationConstraint, annotation: &Tree) -> Vec<String> {
        let mut violations = Vec::new();
        if !entry.requires_one_of.is_empty() && !entry.requires_one_of.iter().any(|name| self.has(name)) {
            let names: Vec<_> = entry.requires_one_of.iter().map(|name| at(name)).collect();
            violations.push(format!("requires one of {}", names.join(", ")));
        }
        let missing = entry.requires.iter().filter(|name| !self.has(name));
        violations.extend(missing.map(|name| format!("requires {}", at(name))));
        let forbidden = entry.forbids.iter().filter(|name| self.has(name));
        violations.extend(forbidden.map(|name| format!("forbids {}", at(name))));
        let unset = entry.requires_attributes.iter().filter(|name| annotation_argument(annotation, name).is_none());
        violations.extend(unset.map(|name| format!("requires the attribute '{name}'")));
        let set = entry.forbids_attributes.iter().filter(|name| annotation_argument(annotation, name).is_some());
        violations.extend(set.map(|name| format!("forbids the attribute '{name}'")));
        let forbidden_values = entry.forbids_attribute_values.iter().filter(|(name, forbidden)| {
            annotation_argument(annotation, name).is_some_and(|value| has_value(value, forbidden, self.context))
        });
        violations.extend(forbidden_values.map(|(name, forbidden)| format!("forbids {name} = {forbidden}")));
        violations
    }
}

fn is_annotation(annotation: &Tree, configured: &str, unit: &Tree) -> bool {
    matches!(&annotation.kind, K::Annotation { ty, .. } if refers_to_simple_or_qualified(ty, &[configured], unit))
}

/// What the messages of the entry start with: `@Scheduled`, or `@Scheduled with @ClusterWide`.
fn subject(entry: &AnnotationConstraint) -> String {
    match &entry.when {
        Some(when) => format!("{} with {}", at(&entry.annotation), at(when)),
        None => at(&entry.annotation),
    }
}

/// A configured annotation as messages show it: `@Scheduled` for `io.quarkus.scheduler.Scheduled`.
fn at(configured: &str) -> String {
    format!("@{}", simple_name(configured))
}

/// Whether the attribute value, as written and trimmed, is the configured one, a string literal with it as content,
/// or an array with such an element.
fn has_value(value: &Tree, configured: &str, context: &Context) -> bool {
    let written = context.source(value).trim();
    written == configured
        || is_string_literal_of(written, configured)
        || matches!(&value.kind, K::NewArray { elem: None, init: Some(elements), .. }
            if elements.iter().any(|element| has_value(element, configured, context)))
}

/// Whether the text is a string literal with the content, without escape sequences resolved.
fn is_string_literal_of(written: &str, content: &str) -> bool {
    written.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) == Some(content)
}
