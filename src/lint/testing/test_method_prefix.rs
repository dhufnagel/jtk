//! T007: a test method whose name starts with `test` (Error Prone UnnecessaryTestMethodPrefix): the annotation
//! already says it is a test, and the name should state the behaviour. Not in the default set: renaming tests is a
//! matter of style, and the catalog does not mark the rule as a candidate.
//!
//! Test methods are those annotated with JUnit 4's `@Test` or JUnit 5's `@Test`, `@ParameterizedTest`,
//! `@RepeatedTest`, `@TestFactory` or `@TestTemplate`, recognised by the imports or the fully qualified name. Not
//! reported are methods annotated with `@Override`, whose name the overridden method dictates, and methods of classes
//! extending JUnit 3's `TestCase`, whose runner finds tests by the prefix. TestNG tests are not checked.
//!
//! A prefix only counts before the next word: followed by an uppercase letter (`testSum`), a digit (`test2Items`) or
//! `_` (`test_sum`), not in `testing()` or `tested()`, and not if nothing but underscores follows (`test()`,
//! `test_()`). Prefixes are case-sensitive.
//!
//! Option `prefixes` (default `["test"]`): the prefixes reported, such as `["test", "should", "when", "given"]`. If
//! several match, the longest is reported; a name with two prefixes (`testShouldSum`) loses one per fix round.
//!
//! Unsafe fix: the name without the prefix and the underscores after it, with its first word in lowercase as in
//! lowerCamelCase (`testSumItems` → `sumItems`, `test_sum` → `sum`, `testURLParsing` → `urlParsing`), in the
//! declaration and in the calls and method references in the file that are unqualified or on `this` or
//! `Outer.this`. It is unsafe because references from other files, `@MethodSource` in other classes, test filters
//! (`-Dtest=SumTest#testSum`) and test reports know the old name, and the new name may override or hide a method of a
//! superclass. There is no fix if the new name is a keyword (`testNew`, `testClass`) or starts with a digit
//! (`test2Items`), if a method in the file already has the new name or would get it from this rule (`testSum` and
//! `test_sum`), if the old name is declared more than once in the file, called or referenced on another receiver
//! (`other.testSum()`, `super.testSum()`), or mentioned as a word in a string literal (`@MethodSource("testSum")`,
//! reflection). Mentions in comments and Javadoc (`{@link #testSum()}`) are not renamed.
//!
//! Deviations from Error Prone, which handles JUnit 4 tests and the prefix `test` only: JUnit 5 test methods and other
//! prefixes are reported too. The word boundary (`_`, digits) and the lowercasing of a leading acronym are jtk's own
//! choices, as are the conditions for the fix.

use std::ops::Range;

use super::shared::{Names, compact};
use crate::lint::modernization::enhanced_for::{JAVA_KEYWORDS, occurs_as_word};
use crate::lint::tree::{Context, for_each_descendant};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, MethodDecl, Tree};

/// The annotations of the test methods, fully qualified.
const TEST_ANNOTATIONS: &[&str] = &[
    "org.junit.Test",
    "org.junit.jupiter.api.Test",
    "org.junit.jupiter.api.RepeatedTest",
    "org.junit.jupiter.api.TestFactory",
    "org.junit.jupiter.api.TestTemplate",
    "org.junit.jupiter.params.ParameterizedTest",
];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    if method.mods.annotations.is_empty() || is_override(method, context.text) {
        return;
    }
    let Some(names) = Names::new(context) else { return };
    if !names.has_annotation(&method.mods, TEST_ANNOTATIONS) || extends_test_case(context, &names) {
        return;
    }
    let prefixes = &context.options.test_method_prefix.prefixes;
    let Some((prefix, new_name)) = renamed(&method.name, prefixes) else { return };
    let message = format!("Test method name starts with the unnecessary prefix `{prefix}`");
    let diagnostic = Diagnostic::new(Rule::TestMethodPrefix, method.name_pos, message);
    let Some(unit) = context.ancestors.first().filter(|_| is_method_name(&new_name)) else {
        diagnostics.push(diagnostic);
        return;
    };
    let fix = references(unit, &method.name, &new_name, prefixes, context.text)
        .map(|ranges| ranges.into_iter().map(|range| Edit::new(range, new_name.clone())).collect::<Vec<_>>());
    diagnostics.push(match fix {
        Some(fix) => diagnostic.with_unsafe_fix(fix),
        None => diagnostic,
    });
}

/// The prefix of the name and the name without it, if the name starts with one of the prefixes.
fn renamed<'p>(name: &str, prefixes: &'p [String]) -> Option<(&'p str, String)> {
    strip_prefix(name, prefixes).map(|(prefix, rest)| (prefix, decapitalize(rest)))
}

/// The ranges of the name in the file's only declaration of a method so named, and of its calls and method
/// references, unqualified or on `this`. `None` if renaming them to the new name may change or break the code: a
/// method has the new name or would get it from this rule, the old name is declared more than once, called on another
/// object or mentioned in a string.
fn references(unit: &Tree, old: &str, new: &str, prefixes: &[String], text: &str) -> Option<Vec<Range<usize>>> {
    let mut ranges = Vec::new();
    let mut declarations = 0;
    let mut safe = true;
    let name_at_end = |tree: &Tree| Some(tree.end - old.len()..tree.end).filter(|r| text.get(r.clone()) == Some(old));
    let takes_new_name =
        |name: &str| name == new || name != old && renamed(name, prefixes).is_some_and(|(_, n)| n == new);
    for_each_descendant(unit, &mut |tree, _| {
        let range = match &tree.kind {
            K::Method(method) if takes_new_name(&method.name) => None,
            K::Method(method) if method.name == old => {
                declarations += 1;
                Some(method.name_pos..method.name_pos + old.len())
            }
            K::MethodInvocation { select, .. } => match &select.kind {
                K::Ident(name) if name == old => Some(select.start..select.end),
                K::MemberSelect { expr, name } if name == old => name_at_end(select).filter(|_| is_this(expr)),
                _ => return safe,
            },
            K::MemberRef { qual, name: Some(name), .. } if name == old => name_at_end(tree).filter(|_| is_this(qual)),
            K::Literal(LitKind::String) if occurs_as_word(old, &text[tree.start..tree.end]) => None,
            _ => return safe,
        };
        match range {
            Some(range) => ranges.push(range),
            None => safe = false,
        }
        safe
    });
    (safe && declarations == 1).then_some(ranges)
}

/// Whether the expression is `this` or a qualified `Outer.this`.
fn is_this(expression: &Tree) -> bool {
    match &expression.kind {
        K::Ident(name) => name == "this",
        K::MemberSelect { name, .. } => name == "this",
        _ => false,
    }
}

/// The longest of the prefixes that the name starts with, followed by an uppercase letter, a digit or `_`, and the
/// rest of the name after it and the underscores following it, if anything is left.
fn strip_prefix<'n, 'p>(name: &'n str, prefixes: &'p [String]) -> Option<(&'p str, &'n str)> {
    prefixes
        .iter()
        .filter(|p| !p.is_empty())
        .filter_map(|p| Some((p.as_str(), name.strip_prefix(p.as_str())?)))
        .filter(|(_, rest)| rest.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit() || c == '_'))
        .map(|(p, rest)| (p, rest.trim_start_matches('_')))
        .filter(|(_, rest)| !rest.is_empty())
        .max_by_key(|(p, _)| p.len())
}

/// The name with its first word in lowercase, as in lowerCamelCase: `SumItems` → `sumItems`, `URLParsing` →
/// `urlParsing`, `URL` → `url`.
fn decapitalize(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let upper = chars.iter().take_while(|c| c.is_uppercase()).count();
    let lower = match chars.get(upper) {
        Some(c) if upper > 1 && c.is_lowercase() => upper - 1,
        _ => upper.max(1),
    };
    chars[..lower].iter().flat_map(|c| c.to_lowercase()).chain(chars[lower..].iter().copied()).collect()
}

/// Whether the name can be the name of a method: no keyword, not starting with a digit.
fn is_method_name(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit()) && !JAVA_KEYWORDS.contains(&name)
}

/// Whether the method overrides another one, whose name it must keep.
fn is_override(method: &MethodDecl, text: &str) -> bool {
    method.mods.annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => {
            matches!(compact(&text[ty.start..ty.end]).as_str(), "Override" | "java.lang.Override")
        }
        _ => false,
    })
}

/// Whether the class declaring the method extends JUnit 3's `TestCase`, whose runner finds tests by the prefix.
fn extends_test_case(context: &Context, names: &Names) -> bool {
    let Some(K::Class(class)) = context.parent().map(|p| &p.kind) else { return false };
    class.extends.as_ref().is_some_and(|e| {
        names.resolve_type(&context.text[e.start..e.end]).as_deref() == Some("junit.framework.TestCase")
    })
}
