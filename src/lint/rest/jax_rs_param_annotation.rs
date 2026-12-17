//! R004: Jakarta REST's parameter annotations in files that use Quarkus REST (GitHub issue #18). Quarkus REST's
//! `@RestQuery`, `@RestPath`, `@RestHeader`, `@RestForm`, `@RestCookie` and `@RestMatrix` take the name from the
//! annotated variable; mixing them with `@QueryParam` and friends makes resources inconsistent:
//!
//! ```java
//! List<Item> list(@QueryParam("page") int page)   // reported
//! List<Item> list(@RestQuery int page)            // ok
//! ```
//!
//! Reported: `@QueryParam`, `@PathParam`, `@HeaderParam`, `@FormParam`, `@CookieParam` and `@MatrixParam`
//! (`jakarta.ws.rs` or `javax.ws.rs`, which Quarkus 2's RESTEasy Reactive used) on method and constructor parameters,
//! fields and record components, in files that import from `org.jboss.resteasy.reactive` (a type, a member or on
//! demand), or in all files with the option `quarkus-rest`. The issue names five annotations; `@MatrixParam` is
//! reported as well, since Quarkus REST has `@RestMatrix` for it. Not reported: methods annotated with them (setters
//! of bean parameters), as Quarkus REST's annotations only apply to parameters and fields; the members of anonymous
//! classes and enum constant bodies; types annotated with one of the option `ignore-annotated` and the types nested in
//! them, by default MicroProfile's `@RegisterRestClient`, as the issue asks (REST clients may keep Jakarta REST's
//! annotations). Annotations match as in [`has_annotation`](crate::lint::names::has_annotation).
//!
//! Fix (safe): replace the annotation's name with Quarkus REST's, imported unless the simple name refers to another
//! type, and remove the import of the old one if the annotation is its only use (see `import_removal`; formatting
//! removes it once several annotations that used it are all fixed). The value is dropped where the variable's name
//! gives the same name: equal to it, or for `@RestHeader` the variable's name in header case, compared ignoring case
//! (`@HeaderParam("X-Request-ID") String xRequestId`; a name with a run of uppercase letters such as `xURL`, or with
//! `_` or `$`, keeps its value, as Quarkus REST may split those differently). Other values stay as written, constants
//! included. The value stays as well on an annotation that several field declarators share
//! (`@QueryParam("q") String q, query;`) and when a comment is inside its parentheses. No fix for an empty value
//! (`@PathParam("")`), which Quarkus REST would replace with the variable's name. Dropping the value relies on the
//! parameter names in the class files, which Quarkus projects compile with `-parameters`.
//!
//! Options: `quarkus-rest` (default `false`), whether all files are checked, for projects whose resources use only
//! Jakarta REST's annotations; `ignore-annotated` (default
//! `["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`), as in R002; a configured list replaces the
//! default. In the default set: without the option, files that do not import from Quarkus REST are not reported.

use super::shared::{
    annotation_value, class_variables, import_removal, in_annotated_type, is_annotation, string_value,
};
use crate::lint::class_reference::class_name;
use crate::lint::names::{imports, qualified_name};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassDecl, K, Tree};

/// The package of Quarkus REST's annotations, whose imports mark a file as using Quarkus REST.
const QUARKUS_REST: &str = "org.jboss.resteasy.reactive";

/// A Jakarta REST annotation and the Quarkus REST annotation that replaces it.
struct Replacement {
    /// The simple name of the Jakarta REST annotation.
    jax_rs: &'static str,
    /// Its qualified names: Jakarta REST's, and Java EE's that Quarkus 2's RESTEasy Reactive used.
    qualified: [&'static str; 2],
    /// The simple name of the Quarkus REST annotation.
    quarkus: &'static str,
    /// Whether the Quarkus REST annotation derives the name from the variable's in header case (`@RestHeader`).
    header: bool,
}

impl Replacement {
    const fn new(jax_rs: &'static str, qualified: [&'static str; 2], quarkus: &'static str) -> Self {
        Replacement { jax_rs, qualified, quarkus, header: false }
    }

    /// Whether the Quarkus REST annotation without a value on the variable named `variable` binds the name `name`:
    /// the variable's name, or for `@RestHeader` the variable's name in header case (`requestId` binds `Request-Id`;
    /// header names are case-insensitive).
    fn implies(&self, name: &str, variable: &str) -> bool {
        if self.header {
            header_name(variable).is_some_and(|header| header.eq_ignore_ascii_case(name))
        } else {
            name == variable
        }
    }
}

/// The Jakarta REST parameter annotations and their replacements.
const REPLACEMENTS: &[Replacement] = &[
    Replacement::new("QueryParam", ["jakarta.ws.rs.QueryParam", "javax.ws.rs.QueryParam"], "RestQuery"),
    Replacement::new("PathParam", ["jakarta.ws.rs.PathParam", "javax.ws.rs.PathParam"], "RestPath"),
    Replacement {
        header: true,
        ..Replacement::new("HeaderParam", ["jakarta.ws.rs.HeaderParam", "javax.ws.rs.HeaderParam"], "RestHeader")
    },
    Replacement::new("FormParam", ["jakarta.ws.rs.FormParam", "javax.ws.rs.FormParam"], "RestForm"),
    Replacement::new("CookieParam", ["jakarta.ws.rs.CookieParam", "javax.ws.rs.CookieParam"], "RestCookie"),
    Replacement::new("MatrixParam", ["jakarta.ws.rs.MatrixParam", "javax.ws.rs.MatrixParam"], "RestMatrix"),
];

/// The header name that `@RestHeader` derives from the variable's name: its words, split before uppercase letters,
/// each capitalized and joined by hyphens (`iAmTheParam` → `I-Am-The-Param`). `None` for names whose split may differ
/// in Quarkus REST, which keeps runs of uppercase letters together (`URL`, `JBoss`), and for names with other than
/// ASCII letters and digits (`_`, `$`).
fn header_name(variable: &str) -> Option<String> {
    let bytes = variable.as_bytes();
    let consecutive_uppercase = bytes.windows(2).any(|pair| pair.iter().all(u8::is_ascii_uppercase));
    if !bytes.iter().all(u8::is_ascii_alphanumeric) || consecutive_uppercase {
        return None;
    }
    let mut header = String::new();
    for (i, c) in variable.char_indices() {
        if i == 0 {
            header.push(c.to_ascii_uppercase());
        } else if c.is_ascii_uppercase() {
            header.push('-');
            header.push(c);
        } else {
            header.push(c);
        }
    }
    Some(header)
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let options = &context.options.jax_rs_param_annotation;
    let unit = context.ancestors[0];
    if !options.quarkus_rest && !uses_quarkus_rest(unit) || in_annotated_type(tree, &options.ignore_annotated, context)
    {
        return;
    }
    for found in jax_rs_annotations(class, unit) {
        let replacement = found.replacement;
        let message = format!("Use @{} instead of @{}", replacement.quarkus, replacement.jax_rs);
        let diagnostic = Diagnostic::new(Rule::JaxRsParamAnnotation, found.annotation.start, message);
        diagnostics.push(match fix(&found, context) {
            Some(edits) => diagnostic.with_fix(edits),
            None => diagnostic,
        });
    }
}

/// Whether the file imports from Quarkus REST's package (types, members or on demand).
fn uses_quarkus_rest(unit: &Tree) -> bool {
    imports(unit).iter().any(|import| match &import.kind {
        K::Import { name, .. } => {
            qualified_name(name).is_some_and(|name| name.starts_with(&format!("{QUARKUS_REST}.")))
        }
        _ => false,
    })
}

/// A Jakarta REST parameter annotation found on a variable.
struct Found<'t> {
    annotation: &'t Tree,
    replacement: &'static Replacement,
    /// The name of the annotated variable; `None` for an annotation that several declarators share
    /// (`@QueryParam("a") String a, b;`).
    variable: Option<&'t str>,
}

/// The Jakarta REST parameter annotations of the class's record components, fields, and method and constructor
/// parameters, each once.
fn jax_rs_annotations<'t>(class: &'t ClassDecl, unit: &Tree) -> Vec<Found<'t>> {
    let mut found: Vec<Found> = Vec::new();
    for var in class_variables(class) {
        for annotation in &var.mods.annotations {
            let Some(replacement) = replacement(annotation, unit) else { continue };
            match found.last_mut() {
                Some(last) if last.annotation.start == annotation.start => last.variable = None,
                _ => found.push(Found { annotation, replacement, variable: Some(&var.name) }),
            }
        }
    }
    found
}

/// The edits that replace the annotation with Quarkus REST's, without the name if the variable's name gives the same
/// one, and that import the new annotation and remove the import of the old one if no longer used. `None` without a
/// value or with an empty one, which Quarkus REST would replace with the variable's name.
fn fix(found: &Found, context: &Context) -> Option<Vec<Edit>> {
    let K::Annotation { ty, args } = &found.annotation.kind else { return None };
    let value = annotation_value(found.annotation)?;
    let name = string_value(value, context);
    if name.as_deref() == Some("") {
        return None;
    }
    let implied = match (found.variable, &name) {
        (Some(variable), Some(name)) => found.replacement.implies(name, variable),
        _ => false,
    };
    let drop_value = implied && args.len() == 1 && !context.tokens().has_comment(ty.end..found.annotation.end);
    let unit = context.ancestors[0];
    let mut edits = Vec::new();
    let qualified = format!("{QUARKUS_REST}.{}", found.replacement.quarkus);
    let rest = class_name(unit, &qualified, context, &mut edits).to_string();
    let end = if drop_value { found.annotation.end } else { ty.end };
    edits.push(Edit::new(ty.start..end, rest));
    if let Some(removal) = import_removal(found.annotation, context) {
        merge_import_edits(&mut edits, removal, &qualified);
    }
    Some(edits)
}

/// Adds the removal of the old import to the edits. Where the edit that adds the new import rewrites the old import
/// instead (as it rewrites the import that sorts after the new one, or the last import), that edit writes the new
/// import in place of the old one.
fn merge_import_edits(edits: &mut Vec<Edit>, removal: Edit, qualified: &str) {
    let overlaps = |edit: &&mut Edit| edit.range.start < removal.range.end && removal.range.start < edit.range.end;
    match edits.iter_mut().find(overlaps) {
        Some(addition) => addition.replacement = format!("import {qualified};"),
        None => edits.push(removal),
    }
}

/// The replacement of the annotation if it is one of Jakarta REST's parameter annotations.
fn replacement(annotation: &Tree, unit: &Tree) -> Option<&'static Replacement> {
    REPLACEMENTS.iter().find(|r| is_annotation(annotation, &r.qualified, unit))
}
