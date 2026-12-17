//! T068: a JUnit 5 `@ParameterizedTest` without a `name` (GitHub issue #56). JUnit then reports each case as
//! `[1] a, b, c`, by index and arguments, which says little in a failing build; a name such as
//! `"{0} is due on {1}"` says what the case checks. Not in the default set, as the issue asks.
//!
//! Reported is the annotation `@ParameterizedTest` of `org.junit.jupiter.params`, recognised by the imports or the
//! fully qualified name, if it has no `name` or one that counts as missing: a constant string (literal or
//! concatenation of literals) that is blank, one of JUnit's default patterns (`[{index}]
//! {argumentSetNameOrArgumentsWithNames}` since 5.11, `[{index}] {argumentsWithNames}` before, `[{index}]
//! {arguments}` before 5.6) or `{default_display_name}`, or one of the constants of `ParameterizedTest` with these
//! values, `DEFAULT_DISPLAY_NAME` and `DEFAULT_DISPLAY_NAME_PLACEHOLDER` (qualified or statically imported). A `name`
//! given by another constant (`name = CASE_NAME`) or a text block is not reported: its value is not checked.
//! Composed annotations meta-annotated with `@ParameterizedTest` are not recognised. Tests whose cases all come from
//! `Arguments.argumentSet("overdue invoice", ...)`, which JUnit 5.11 names by the set, are reported too: the
//! arguments source is not checked. A project that configures another default pattern
//! (`junit.jupiter.params.displayname.default`) should not enable the rule.
//!
//! Option `allow-default-for-single-argument` (default `false`): with `true`, methods with a single argument are not
//! reported, since `[1] overdue` names the case well enough. A single argument is a single parameter, not counting
//! the parameters of types `TestInfo` and `TestReporter`, which JUnit injects rather than the source providing them
//! (other injected parameters, such as `@TempDir Path`, count as arguments); an `ArgumentsAccessor` parameter or one
//! annotated with `@AggregateWith` collects several arguments and does not count as single. The types and the
//! annotation are recognised like `@ParameterizedTest`. Methods without parameters are reported either way.
//!
//! There is no fix: a good name cannot be generated.

use super::shared::Names;
use crate::lint::tree::{Context, constant_string};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, MethodDecl, Tree, VarDecl};

const PARAMETERIZED_TEST: &str = "org.junit.jupiter.params.ParameterizedTest";

/// The values of `name` that leave JUnit's default display name in place.
const DEFAULT_NAMES: &[&str] = &[
    "[{index}] {argumentSetNameOrArgumentsWithNames}",
    "[{index}] {argumentsWithNames}",
    "[{index}] {arguments}",
    "{default_display_name}",
];

/// The constants of `@ParameterizedTest` with a default display name.
const DEFAULT_NAME_CONSTANTS: &[&str] = &["DEFAULT_DISPLAY_NAME", "DEFAULT_DISPLAY_NAME_PLACEHOLDER"];

/// The parameter types that JUnit injects, which are no arguments of the cases.
const INJECTED_TYPES: &[&str] = &["org.junit.jupiter.api.TestInfo", "org.junit.jupiter.api.TestReporter"];

/// The parameter type that collects all arguments of a case.
const ARGUMENTS_ACCESSOR: &str = "org.junit.jupiter.params.aggregator.ArgumentsAccessor";

/// The annotation of a parameter that collects several arguments of a case.
const AGGREGATE_WITH: &str = "org.junit.jupiter.params.aggregator.AggregateWith";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let Some(names) = Names::new(context) else { return };
    let Some(annotation) =
        method.mods.annotations.iter().find(|a| names.annotation(a).as_deref() == Some(PARAMETERIZED_TEST))
    else {
        return;
    };
    let problem = match name_argument(annotation) {
        None => "without a `name`",
        Some(name) if is_default_name(name, &names, context) => "with an empty or default `name`",
        Some(_) => return,
    };
    if context.options.parameterized_test_name.allow_default_for_single_argument
        && has_single_argument(method, &names, context)
    {
        return;
    }
    let message = format!("`@ParameterizedTest` {problem}: its cases are reported as `[1] a, b`");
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

/// Whether the `name` leaves JUnit's default display name: a blank or default pattern, or a constant of
/// `@ParameterizedTest` with one.
fn is_default_name(name: &Tree, names: &Names, context: &Context) -> bool {
    if let Some(value) = constant_string(name, context.text) {
        return value.trim().is_empty() || DEFAULT_NAMES.contains(&value.as_str());
    }
    match &name.kind {
        K::MemberSelect { expr, name } if DEFAULT_NAME_CONSTANTS.contains(&name.as_str()) => {
            names.resolve_type(context.source(expr)).as_deref() == Some(PARAMETERIZED_TEST)
        }
        K::Ident(name) if DEFAULT_NAME_CONSTANTS.contains(&name.as_str()) => {
            names.imports_member_statically(PARAMETERIZED_TEST, name)
        }
        _ => false,
    }
}

/// Whether the cases of the method have a single argument: one parameter besides those JUnit injects, which does not
/// collect several arguments.
fn has_single_argument(method: &MethodDecl, names: &Names, context: &Context) -> bool {
    let arguments: Vec<&VarDecl> = method
        .params
        .iter()
        .filter(|p| !parameter_type(p, names, context).is_some_and(|t| INJECTED_TYPES.contains(&t.as_str())))
        .collect();
    match arguments.as_slice() {
        [param] => {
            let accessor = parameter_type(param, names, context).as_deref() == Some(ARGUMENTS_ACCESSOR);
            !accessor && !names.has_annotation(&param.mods, &[AGGREGATE_WITH])
        }
        _ => false,
    }
}

/// The type of the parameter, fully qualified, if known.
fn parameter_type(param: &VarDecl, names: &Names, context: &Context) -> Option<String> {
    param.ty.as_deref().and_then(|ty| names.resolve_type(context.source(ty)))
}
