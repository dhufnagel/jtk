//! X007: annotations that require or forbid other annotations and attributes on the element they annotate, for
//! framework combinations that must or must not appear together, such as a scheduler annotation that must declare its
//! cluster behaviour or a relation attribute a team bans (GitHub issue #25).
//!
//! The option `rules` lists entries `{ annotation, when, requires-one-of, requires, forbids, requires-attributes,
//! forbids-attributes, forbids-attribute-values, message }`. Each entry applies to every occurrence of `annotation`
//! on a type, method, constructor, field, parameter of a method or constructor, or record component, if `when` is
//! missing or that annotation is present on the same element too. Each violated constraint is reported at the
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
//!   { CascadeType.PERSIST, CascadeType.ALL }` matches `CascadeType.ALL`).
//! - `message`: why, appended to each diagnostic of the entry.
//!
//! Annotations are named by simple name, which matches any annotation of that simple name, or by qualified name,
//! which matches the qualified name or the simple name unless a single-type import names another type so. The rule
//! is purely syntactic: it sees the annotations as written, not meta-annotations, inherited annotations or constants'
//! values. An entry without constraint is an error of the configuration. Without entries, the rule reports nothing; it
//! is not in the default set.

use crate::lint::names::{is_configured_annotation, simple_name};
use crate::lint::naming::is_field;
use crate::lint::options::AnnotationConstraint;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let rules = &context.options.annotation_constraint.rules;
    if rules.is_empty() {
        return;
    }
    let mut check_mods = |mods: &Mods| check_element(&mods.annotations, rules, context, diagnostics);
    match &tree.kind {
        K::Class(class) => {
            check_mods(&class.mods);
            class.record_components.iter().for_each(|component| check_mods(&component.mods));
        }
        K::Method(method) => {
            check_mods(&method.mods);
            method.params.iter().for_each(|param| check_mods(&param.mods));
        }
        K::Vars(vars) if is_field(context) => vars.iter().for_each(|var| check_mods(&var.mods)),
        _ => {}
    }
}

/// Checks the rules on the annotations of one element.
fn check_element(annotations: &[Tree], rules: &[AnnotationConstraint], context: &Context, out: &mut Vec<Diagnostic>) {
    let unit = context.ancestors[0];
    let present = |name: &str| {
        annotations
            .iter()
            .any(|a| matches!(&a.kind, K::Annotation { ty, .. } if is_configured_annotation(ty, name, unit)))
    };
    for annotation in annotations {
        let K::Annotation { ty, args } = &annotation.kind else { continue };
        for rule in rules {
            if !is_configured_annotation(ty, &rule.annotation, unit)
                || rule.when.as_deref().is_some_and(|w| !present(w))
            {
                continue;
            }
            let mut report = |violation: String| {
                let subject = match &rule.when {
                    Some(when) => format!("@{} with @{}", simple_name(&rule.annotation), simple_name(when)),
                    None => format!("@{}", simple_name(&rule.annotation)),
                };
                let message = match &rule.message {
                    Some(message) => format!("{subject} {violation}: {message}"),
                    None => format!("{subject} {violation}"),
                };
                out.push(Diagnostic::new(Rule::AnnotationConstraint, annotation.start, message));
            };
            if !rule.requires_one_of.is_empty() && !rule.requires_one_of.iter().any(|name| present(name)) {
                let names: Vec<_> = rule.requires_one_of.iter().map(|name| format!("@{}", simple_name(name))).collect();
                report(format!("requires one of {}", names.join(", ")));
            }
            for name in rule.requires.iter().filter(|name| !present(name)) {
                report(format!("requires @{}", simple_name(name)));
            }
            for name in rule.forbids.iter().filter(|name| present(name)) {
                report(format!("forbids @{}", simple_name(name)));
            }
            let attributes: Vec<_> = args.iter().map(attribute).collect();
            let value_of = |name: &str| attributes.iter().find(|(n, _)| *n == name).map(|(_, value)| *value);
            for name in rule.requires_attributes.iter().filter(|name| value_of(name).is_none()) {
                report(format!("requires the attribute '{name}'"));
            }
            for name in rule.forbids_attributes.iter().filter(|name| value_of(name).is_some()) {
                report(format!("forbids the attribute '{name}'"));
            }
            for (name, forbidden) in &rule.forbids_attribute_values {
                if value_of(name).is_some_and(|value| has_value(value, forbidden, context.text)) {
                    report(format!("forbids {name} = {forbidden}"));
                }
            }
        }
    }
}

/// The name and value of an annotation argument: `value` for the shorthand `@A(x)`.
fn attribute(arg: &Tree) -> (&str, &Tree) {
    match &arg.kind {
        K::Assign { lhs, rhs, .. } if let K::Ident(name) = &lhs.kind => (name, rhs),
        _ => ("value", arg),
    }
}

/// Whether the attribute value, as written and trimmed, is the configured one, a string literal with it as content,
/// or an array with such an element.
fn has_value(value: &Tree, configured: &str, text: &str) -> bool {
    let written = text[value.start..value.end].trim();
    let is_string_with_content = written.len() >= 2
        && written.starts_with('"')
        && written.ends_with('"')
        && written[1..written.len() - 1] == *configured;
    written == configured
        || is_string_with_content
        || matches!(&value.kind, K::NewArray { elem: None, init: Some(elements), .. }
            if elements.iter().any(|element| has_value(element, configured, text)))
}
