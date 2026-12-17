//! T006: a JUnit 5 test class or test member that is `public` or `protected` (PMD JUnit5TestShouldBePackagePrivate,
//! Sonar S5786): JUnit 5 runs package-private tests, and the wider visibility only suggests that other code uses them.
//!
//! Reported are the `public` or `protected` keywords of
//! - test methods, annotated with JUnit 5's `@Test`, `@ParameterizedTest`, `@RepeatedTest`, `@TestFactory` or
//!   `@TestTemplate`, and lifecycle methods, annotated with `@BeforeEach`, `@AfterEach`, `@BeforeAll` or `@AfterAll`,
//!   unless annotated with `@Override`, whose visibility the overridden method dictates;
//! - top-level test classes and `@Nested` classes.
//!
//! Annotations are recognised by the imports or the fully qualified name. A class counts as a test class if it or one
//! of its `@Nested` classes, at any depth, has a test method. Its members are only reported if the class and all
//! classes enclosing it are ordinary classes that subclasses or runners do not need visible: not abstract (abstract
//! bases), not extended by a class in the file, without JUnit 3 or 4 annotations on themselves or their members (such
//! as `@RunWith`, JUnit 4's `@Test` or `@Before`), not extending JUnit 3's `TestCase`, and, with the names used in the
//! project, neither mentioned in another file that does not declare a type of the same name nor extended by a class of
//! the same name (a subclass or a use in another package). Classes without test methods (helpers and bases) and
//! interfaces are not checked.
//!
//! The classes themselves are only reported with the names used in the project, which `jtk lint` reads and the
//! language server does not: without them, a subclass in another package cannot be ruled out. Test methods are
//! reported without them too.
//!
//! Deviations: PMD reports `public` only, and Sonar reports `protected` methods too but not `protected` classes;
//! jtk reports both keywords on methods and `@Nested` classes. `final` test classes are T008.
//!
//! Fix: removes the keyword and the spaces after it. It is unsafe in classes with a supertype (`extends` or
//! `implements`), where a method without `@Override` may override or implement one and then no longer compiles.

use super::shared::{Framework, JUNIT5_TESTS, Names, keyword, keyword_removal};
use crate::lint::names::{extended_class_names, has_override};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, Modifier, Mods, Tree};

/// The annotations of JUnit 5 lifecycle methods, fully qualified.
const LIFECYCLE_ANNOTATIONS: &[&str] = &[
    "org.junit.jupiter.api.BeforeEach",
    "org.junit.jupiter.api.AfterEach",
    "org.junit.jupiter.api.BeforeAll",
    "org.junit.jupiter.api.AfterAll",
];

/// The annotation of JUnit 5's inner test classes, fully qualified.
const NESTED: &[&str] = &["org.junit.jupiter.api.Nested"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let Some(names) = Names::new(context) else { return };
    let Some((unit, enclosing)) = enclosing_classes(context) else { return };
    let extended = extended_class_names(unit);
    let used_by_junit5_only = |class: &ClassDecl| is_used_by_junit5_only(class, &names, &extended, context);
    if !used_by_junit5_only(class) || !enclosing.iter().all(|c| used_by_junit5_only(c)) || !has_tests(class, &names) {
        return;
    }
    if context.project.is_some() && (enclosing.is_empty() || names.has_annotation(&class.mods, NESTED)) {
        report(&class.mods, "class", &class.name, false, context, diagnostics);
    }
    let has_supertype = class.extends.is_some() || !class.implements.is_empty();
    for member in &class.members {
        if let K::Method(method) = &member.kind
            && !has_override(&method.mods)
            && (names.has_annotation(&method.mods, JUNIT5_TESTS)
                || names.has_annotation(&method.mods, LIFECYCLE_ANNOTATIONS))
        {
            report(&method.mods, "method", &method.name, has_supertype, context, diagnostics);
        }
    }
}

/// The compilation unit and the classes enclosing the checked one, outermost first; `None` in a local or anonymous
/// class, which is no test class.
fn enclosing_classes<'t>(context: &Context<'t>) -> Option<(&'t Tree, Vec<&'t ClassDecl>)> {
    let (unit, enclosing) = context.ancestors.split_first()?;
    let classes = enclosing
        .iter()
        .map(|tree| match &tree.kind {
            K::Class(class) => Some(&**class),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some((unit, classes))
}

/// Reports the `public` or `protected` keyword among the modifiers of the test class or method.
fn report(mods: &Mods, what: &str, name: &str, unsafe_fix: bool, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    for (modifier, word) in [(Modifier::Public, "public"), (Modifier::Protected, "protected")] {
        if let Some(range) = keyword(mods, modifier) {
            let message = format!("Test {what} `{name}` is unnecessarily {word}");
            let fix = vec![keyword_removal(range.clone(), context.text)];
            let diagnostic = Diagnostic::new(Rule::PublicTest, range.start, message);
            diagnostics.push(if unsafe_fix { diagnostic.with_unsafe_fix(fix) } else { diagnostic.with_fix(fix) });
        }
    }
}

/// Whether nothing outside the class may need its members visible: it is an ordinary class that is not abstract, not
/// extended in the file, not run by JUnit 3 or 4, and not mentioned in another file of the project.
fn is_used_by_junit5_only(class: &ClassDecl, names: &Names, extended: &[String], context: &Context) -> bool {
    class.kind == ClassKind::Class
        && !class.mods.has(Modifier::Abstract)
        && !extended.contains(&class.name)
        && !names.extends_test_case(class)
        && !has_old_junit_annotation(class, names)
        && !context.project.is_some_and(|project| project.is_type_used_elsewhere(&class.name))
}

/// Whether the class or one of its members has an annotation of JUnit 3 or 4.
fn has_old_junit_annotation(class: &ClassDecl, names: &Names) -> bool {
    let is_old = |mods: &Mods| {
        names.annotations(mods).iter().any(|a| matches!(Framework::of(a), Some(Framework::JUnit3 | Framework::JUnit4)))
    };
    is_old(&class.mods)
        || class.members.iter().any(|member| match &member.kind {
            K::Method(method) => is_old(&method.mods),
            K::Vars(vars) => vars.first().is_some_and(|var| is_old(&var.mods)),
            _ => false,
        })
}

/// Whether the class or one of its `@Nested` classes, at any depth, has a JUnit 5 test method.
fn has_tests(class: &ClassDecl, names: &Names) -> bool {
    class.members.iter().any(|member| match &member.kind {
        K::Method(method) => names.has_annotation(&method.mods, JUNIT5_TESTS),
        K::Class(nested) => names.has_annotation(&nested.mods, NESTED) && has_tests(nested, names),
        _ => false,
    })
}
