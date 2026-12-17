//! R005: implicitly nullable query parameters and request record components (GitHub issue #21). A query parameter
//! without a value arrives as null. Either the API requires it (`@NotNull`) or says that it is optional (`Optional`);
//! a plain nullable type hides that decision:
//!
//! ```java
//! List<Item> list(@RestQuery String filter)                 // reported
//! List<Item> list(@RestQuery Optional<String> filter)       // not reported
//! List<Item> list(@RestQuery @NotNull String filter)        // not reported
//! ```
//!
//! Reported at the name: method and constructor parameters, fields and record components annotated with Quarkus
//! REST's `@RestQuery` or Jakarta REST's `@QueryParam` (`jakarta.ws.rs` or `javax.ws.rs`); fields and record
//! components are those of bean parameters. With the option `record-packages`, also all components of the records
//! declared in files whose package matches one of the patterns (request and response bodies, say).
//!
//! Not reported, as their value is never implicitly null (annotations count on the variable and as type-use
//! annotations, `java.lang.@NotNull String`):
//! - primitive types;
//! - `Optional`, `OptionalInt`, `OptionalLong` and `OptionalDouble` (`java.util`);
//! - variables annotated with `@NotNull`, `@NotBlank` or `@NotEmpty` (`jakarta.validation.constraints` or
//!   `javax.validation.constraints`), which make a value required; other `@NotNull` annotations (JetBrains, Lombok)
//!   are reported, as the API does not reject a missing value with them;
//! - variables annotated with `@DefaultValue` (`jakarta.ws.rs` or `javax.ws.rs`), whose value is never missing;
//! - variables annotated with `@Nullable` (of Jakarta Annotations, JSR 305, JSpecify, JetBrains, SpotBugs or Spring),
//!   which are explicitly nullable: the issue asks for a decision, and that is one (an addition to the issue);
//! - query parameters of the types `List`, `Set` and `SortedSet` (`java.util`) and arrays, which are bound to an empty
//!   collection or array when the parameter is missing (record components of the `record-packages` with these types
//!   are reported unless they are query parameters: a JSON body without the property binds null);
//! - the members of REST clients (types annotated with MicroProfile's `@RegisterRestClient`, and the types nested in
//!   them), where a null argument omits the parameter and the called API decides what is required (an addition to
//!   the issue, as in R001).
//!
//! Not checked either: `@QueryParam` on setters, and the members of anonymous classes and enum constant bodies.
//!
//! Annotations and types match as in [`has_annotation`](crate::lint::names::has_annotation): by their qualified name,
//! or by their simple name unless a single-type import names another type so. No fix: whether a parameter is
//! required or optional is the API's decision.
//!
//! Option: `record-packages` (default `[]`), globs of package names whose segments are separated by dots: `*`
//! matches within a segment and `**` any segments, so `**.api` matches `api` and `com.acme.api` but not
//! `com.acme.api.v1` (`**.api.**` does); `?`, `[…]` and `{a,b}` work as in the globs of `exclude`. Globs rather than
//! the regular expressions of other options, as the issue asks for `**.api`. Files without a package declaration
//! never match. Not in the default set: many APIs use nullable query parameters on purpose, and `Optional` parameters
//! are an anti-pattern elsewhere.

use super::REGISTER_REST_CLIENT;
use super::shared::{in_annotated_type, query_param_annotation};
use crate::lint::names::{has_annotation, package_name, refers_to_one_of};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, K, Tree, VarDecl};

const OPTIONALS: &[&str] =
    &["java.util.Optional", "java.util.OptionalInt", "java.util.OptionalLong", "java.util.OptionalDouble"];

/// The annotations that declare a value required (the constraints of Bean Validation that reject null), give it a
/// value when it is missing (`@DefaultValue`), or declare it nullable.
const DECISIONS: &[&str] = &[
    "jakarta.validation.constraints.NotNull",
    "javax.validation.constraints.NotNull",
    "jakarta.validation.constraints.NotBlank",
    "javax.validation.constraints.NotBlank",
    "jakarta.validation.constraints.NotEmpty",
    "javax.validation.constraints.NotEmpty",
    "jakarta.ws.rs.DefaultValue",
    "javax.ws.rs.DefaultValue",
    "jakarta.annotation.Nullable",
    "javax.annotation.Nullable",
    "org.jspecify.annotations.Nullable",
    "org.jetbrains.annotations.Nullable",
    "edu.umd.cs.findbugs.annotations.Nullable",
    "org.springframework.lang.Nullable",
];

/// The collection types of query parameters, which are bound to an empty collection when the parameter is missing.
const COLLECTIONS: &[&str] = &["java.util.List", "java.util.Set", "java.util.SortedSet"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    if in_annotated_type(tree, &[REGISTER_REST_CLIENT], context) {
        return;
    }
    let unit = context.ancestors[0];
    let in_record_package = context.options.implicitly_nullable.record_packages.matches(&package_name(unit));
    for var in variables(class) {
        let kind = if query_param_annotation(&var.mods.annotations, unit).is_some() {
            Kind::QueryParameter
        } else if var.is_record_component && in_record_package {
            Kind::RecordComponent
        } else {
            continue;
        };
        if is_implicitly_nullable(var, kind, unit) {
            let message = format!("{} '{}' may be null: declare it @NotNull or Optional", kind.label(), var.name);
            diagnostics.push(Diagnostic::new(Rule::ImplicitlyNullable, var.name_pos, message));
        }
    }
}

/// What a checked variable is.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Annotated with `@RestQuery` or `@QueryParam`.
    QueryParameter,
    /// A component of a record in one of the `record-packages`, not annotated so.
    RecordComponent,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::QueryParameter => "Query parameter",
            Kind::RecordComponent => "Record component",
        }
    }
}

/// The variables the class declares: its record components, fields, and method and constructor parameters.
fn variables(class: &ClassDecl) -> impl Iterator<Item = &VarDecl> {
    let members = class.members.iter().flat_map(|member| match &member.kind {
        K::Method(method) => method.params.as_slice(),
        K::Vars(fields) => fields.as_slice(),
        _ => &[],
    });
    class.record_components.iter().chain(members)
}

/// Whether the variable's value may be null without the code saying so.
fn is_implicitly_nullable(var: &VarDecl, kind: Kind, unit: &Tree) -> bool {
    let Some(ty) = var.ty.as_deref() else { return false };
    let (type_annotations, ty) = unannotated(ty);
    let bound_empty_when_missing = kind == Kind::QueryParameter;
    let never_null = match &ty.kind {
        K::Primitive(_) => true,
        K::ArrayType { .. } => bound_empty_when_missing,
        _ => {
            refers_to_one_of(ty, OPTIONALS, unit)
                || (bound_empty_when_missing && refers_to_one_of(ty, COLLECTIONS, unit))
        }
    };
    !never_null
        && !has_annotation(&var.mods.annotations, DECISIONS, unit)
        && !has_annotation(type_annotations, DECISIONS, unit)
}

/// The type-use annotations of the type (`java.lang.@NotNull String`, `String @NotEmpty []`), and the type without
/// them.
fn unannotated(ty: &Tree) -> (&[Tree], &Tree) {
    match &ty.kind {
        K::Annotated { annotations, base } => (annotations, base),
        _ => (&[], ty),
    }
}
