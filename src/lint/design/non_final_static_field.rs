//! A048: a static field that is not final (Error Prone NonFinalStaticField, IntelliJ StaticNonFinalField; asked for in
//! GitHub issue #41): mutable static state is shared by all instances and threads and survives between tests.
//!
//! Fields of classes, enums, enum constant bodies, records, anonymous classes and compact source files are checked;
//! those of interfaces and annotation types are implicitly final. As in Error Prone, `volatile` fields (deliberately shared mutable state,
//! which cannot be final) are left out, and so are fields assigned, incremented or decremented in a method annotated
//! with JUnit's `@BeforeClass` or `@BeforeAll` (matched by name, in any class of the file), which the test lifecycle
//! forces to be static. A declaration of several variables reports each.
//!
//! A048 also reports the non-private static fields that A003 asks to make private (PMD MutableStaticState): making
//! such a field private does not make it constant. M012 and M064 leave static fields alone.
//!
//! The fix adds `final` after `static` when every variable of the declaration has a value and none is assigned,
//! incremented or decremented anywhere in the file (matched by name, so a local variable of the same name prevents
//! the fix too). It is safe when no other file can assign the fields: they are private, in a compact source file, or
//! in a private, local or anonymous class (not an enum constant body, which counts as its enum); otherwise it is
//! unsafe. Fields without a value get no fix: Error Prone adds a default value,
//! which changes nothing at runtime but hides that the field is set later, for example by reflection. With `final`,
//! a field of a primitive type or `String` with a constant value becomes a constant, which other classes inline.
//!
//! Option `ignore-annotated`: the annotations, by qualified name, of fields that a framework or test runner sets,
//! matched like A003's. The default is Error Prone's list (`@Inject` of `jakarta.inject`, `javax.inject` and Guice,
//! Mockito's `@Mock` and `@Captor`, `@LazyInit`, `@TestParameter`) with Spring's `@Autowired` and `@Value`, JUnit's
//! `@TempDir` and Lombok's `@Setter`; a configured list replaces it.

use crate::lint::names::has_annotation;
use crate::lint::naming::{is_field, is_interface_member};
use crate::lint::tree::{Context, for_each_descendant, is_assigned_in, is_member_assigned_in};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Modifier, Tree};

/// The annotations of the methods JUnit runs once before the tests of a class.
const BEFORE_ALL: &[&str] = &["org.junit.BeforeClass", "org.junit.jupiter.api.BeforeAll"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Vars(vars) = &tree.kind else { return };
    let in_compact_file = matches!(context.parent().map(|p| &p.kind), Some(K::CompilationUnit { .. }));
    let checked = (is_field(context) && !is_interface_member(context)) || in_compact_file;
    let mods = &vars[0].mods;
    let Some(static_keyword) = mods.keywords.iter().find(|(m, _)| *m == Modifier::Static).map(|(_, r)| r) else {
        return;
    };
    let unit = context.ancestors[0];
    if !checked
        || mods.has(Modifier::Final)
        || mods.has(Modifier::Volatile)
        || has_annotation(&mods.annotations, &context.options.non_final_static_field.ignore_annotated, unit)
        || vars.iter().any(|var| is_set_before_all_tests(unit, &var.name))
    {
        return;
    }
    let fixable = vars.iter().all(|var| var.init.is_some() && !is_assigned(unit, &var.name));
    let file_local = mods.has(Modifier::Private) || in_compact_file || is_in_file_local_class(context);
    for (index, var) in vars.iter().enumerate() {
        let message =
            format!("Static field '{}' should be final: keep mutable state in instances or inject it", var.name);
        let diagnostic = Diagnostic::new(Rule::NonFinalStaticField, var.name_pos, message);
        // The fix of the declaration goes with its first variable: equal insertions would all be applied.
        let fix = || vec![Edit::new(static_keyword.end..static_keyword.end, " final")];
        diagnostics.push(match (fixable && index == 0, file_local) {
            (false, _) => diagnostic,
            (true, true) => diagnostic.with_fix(fix()),
            (true, false) => diagnostic.with_unsafe_fix(fix()),
        });
    }
}

/// Whether a variable or field named `name` is assigned, incremented or decremented in the tree.
fn is_assigned(tree: &Tree, name: &str) -> bool {
    is_assigned_in(tree, name) || is_member_assigned_in(tree, name)
}

/// Whether a method annotated with `@BeforeClass` or `@BeforeAll` assigns a variable or field named `name`.
fn is_set_before_all_tests(unit: &Tree, name: &str) -> bool {
    let mut found = false;
    for_each_descendant(unit, &mut |tree, _| {
        if let K::Method(method) = &tree.kind
            && has_annotation(&method.mods.annotations, BEFORE_ALL, unit)
            && method.body.as_deref().is_some_and(|body| is_assigned(body, name))
        {
            found = true;
        }
        !found
    });
    found
}

/// Whether the field's class is private, local or anonymous, or nested in such a class, so that only code of the
/// file can assign its fields.
fn is_in_file_local_class(context: &Context) -> bool {
    context.ancestors[1..].iter().any(|ancestor| match &ancestor.kind {
        K::Class(class) => class.mods.has(Modifier::Private),
        _ => true,
    })
}
