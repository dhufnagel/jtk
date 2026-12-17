//! T068: a JUnit 5 `@ParameterizedTest` without a `name` (GitHub issue #56). JUnit then reports each case as
//! `[1] a, b, c`, by index and arguments, which says little in a failing build; a name such as
//! `"{0} is due on {1}"` says what the case checks. Not in the default set, as the issue asks.
//!
//! Reported is the annotation `@ParameterizedTest` of `org.junit.jupiter.params`, recognised by the imports or the
//! fully qualified name, if it has no `name` or one that counts as missing: a constant string (literal or
//! concatenation of literals) that is blank, JUnit's default pattern `[{index}] {argumentsWithNames}`, the default
//! of JUnit before 5.6 `[{index}] {arguments}`, or `{default_display_name}`, which is also the value of the constant
//! `ParameterizedTest.DEFAULT_DISPLAY_NAME` (reported too, qualified or statically imported). A `name` given by
//! another constant (`name = CASE_NAME`) is not reported: its value is unknown. Composed annotations meta-annotated
//! with `@ParameterizedTest` are not recognised. A project that configures another default pattern
//! (`junit.jupiter.params.displayname.default`) should not enable the rule.
//!
//! Option `allow-default-for-single-argument` (default `false`): with `true`, methods with a single argument are not
//! reported, since `[1] overdue` names the case well enough. A single argument is a single parameter, not counting
//! the parameters of types `TestInfo` and `TestReporter`, which JUnit injects rather than the source providing them;
//! an `ArgumentsAccessor` parameter or one annotated with `@AggregateWith` collects several arguments and does not
//! count as single. Methods without parameters are reported either way.
//!
//! There is no fix: a good name cannot be generated.

use super::shared::Names;
use crate::lint::names::{has_annotation, has_parameter_type, single_type_imports};
use crate::lint::tree::{Context, constant_string};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, MethodDecl, Tree, VarDecl};

const PARAMETERIZED_TEST: &str = "org.junit.jupiter.params.ParameterizedTest";

/// The values of `name` that leave JUnit's default display name in place.
const DEFAULT_NAMES: &[&str] = &["[{index}] {argumentsWithNames}", "[{index}] {arguments}", "{default_display_name}"];

/// The constant of `@ParameterizedTest` with the default display name.
const DEFAULT_DISPLAY_NAME: &str = "DEFAULT_DISPLAY_NAME";

/// The parameter types that JUnit injects, which are no arguments of the cases.
const INJECTED_TYPES: &[&str] = &["org.junit.jupiter.api.TestInfo", "org.junit.jupiter.api.TestReporter"];

/// The parameter type that collects all arguments of a case.
const ARGUMENTS_ACCESSOR: &str = "org.junit.jupiter.params.aggregator.ArgumentsAccessor";

/// The annotation of a parameter that collects several arguments of a case.
const AGGREGATE_WITH: &str = "org.junit.jupiter.params.aggregator.AggregateWith";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let Some(&unit) = context.ancestors.first() else { return };
    let names = Names::of(unit, context.text);
    let Some(annotation) =
        method.mods.annotations.iter().find(|a| names.annotation(a).as_deref() == Some(PARAMETERIZED_TEST))
    else {
        return;
    };
    let message = match name_argument(annotation) {
        None => "`@ParameterizedTest` without a `name`",
        Some(name) if is_default_name(name, &names, context) => "`@ParameterizedTest` with an empty or default `name`",
        Some(_) => return,
    };
    if context.options.parameterized_test_name.allow_default_for_single_argument && has_single_argument(method, unit) {
        return;
    }
    let message = format!("{message}: its cases are reported as `[1] a, b`");
    diagnostics.push(Diagnostic::new(Rule::ParameterizedTestName, annotation.start, message));
}

/// The value of the annotation's `name` element, if given.
fn name_argument(annotation: &Tree) -> Option<&Tree> {
    let K::Annotation { args, .. } = &annotation.kind else { return None };
    args.iter().find_map(|arg| match &arg.kind {
        K::Assign { lhs, rhs, .. } => matches!(&lhs.kind, K::Ident(name) if name == "name").then_some(&**rhs),
        _ => None,
    })
}

/// Whether the `name` leaves JUnit's default display name: a blank or default pattern, or the constant
/// `DEFAULT_DISPLAY_NAME`.
fn is_default_name(name: &Tree, names: &Names, context: &Context) -> bool {
    if let Some(value) = constant_string(name, context.text) {
        return value.trim().is_empty() || DEFAULT_NAMES.contains(&value.as_str());
    }
    match &name.kind {
        K::MemberSelect { expr, name } if name == DEFAULT_DISPLAY_NAME => {
            names.resolve_type(context.source(expr)).as_deref() == Some(PARAMETERIZED_TEST)
        }
        K::Ident(name) if name == DEFAULT_DISPLAY_NAME => {
            let import = format!("{PARAMETERIZED_TEST}.{DEFAULT_DISPLAY_NAME}");
            single_type_imports(context.ancestors[0]).any(|i| i == import)
        }
        _ => false,
    }
}

/// Whether the cases of the method have a single argument: one parameter besides those JUnit injects, which does not
/// collect several arguments.
fn has_single_argument(method: &MethodDecl, unit: &Tree) -> bool {
    let injected = strings(INJECTED_TYPES);
    let arguments: Vec<&VarDecl> =
        method.params.iter().filter(|p| !has_parameter_type(std::slice::from_ref(*p), &injected, unit)).collect();
    match arguments.as_slice() {
        [param] => {
            let accessor = has_parameter_type(std::slice::from_ref(*param), &strings(&[ARGUMENTS_ACCESSOR]), unit);
            !accessor && !has_annotation(&param.mods.annotations, &[AGGREGATE_WITH], unit)
        }
        _ => false,
    }
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}
