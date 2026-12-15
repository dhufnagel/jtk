//! T007: a test method whose name starts with `test` or another configured prefix (Error Prone
//! UnnecessaryTestMethodPrefix): the annotation already says it is a test, and the name should state the behaviour.
//! Not in the default set: renaming tests is a matter of style, and the catalog does not mark the rule as a candidate.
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
//! superclass outside the file. There is no fix if the new name is a keyword (`testNew`, `testClass`, also the
//! contextual `var`, `yield` and `record`), starts with a digit (`test2Items`) or is a method of `Object`
//! (`testHashCode`, `testToString`); if a method in the file already has the new name or would get it from this rule
//! (`testSum` and `test_sum`), or the new name is called unqualified (a statically imported `fail()`); if the old
//! name is declared more than once in the file, called or referenced on another receiver (`other.testSum()`,
//! `super.testSum()`), called unqualified in another class with a supertype (an anonymous `new ArrayList<>() {...}`
//! calling `testSize()` would then call its `size()`), or mentioned as a word in a string literal
//! (`@MethodSource("testSum")`, reflection). Mentions in comments and Javadoc (`{@link #testSum()}`) are not renamed.
//!
//! Deviations from Error Prone, which handles JUnit 4 tests and the prefix `test` only: JUnit 5 test methods and other
//! prefixes are reported too. The word boundary (`_`, digits) and the lowercasing of a leading acronym are jtk's own
//! choices, as are the conditions for the fix.

use std::ops::Range;

use super::shared::Names;
use crate::lint::design::has_annotation;
use crate::lint::modernization::enhanced_for::{JAVA_KEYWORDS, occurs_as_word};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

/// The annotation of methods that override another one, whose name they must keep.
const OVERRIDE: &str = "java.lang.Override";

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
    let (Some(unit), Some(K::Class(class))) = (context.ancestors.first(), context.parent().map(|p| &p.kind)) else {
        return;
    };
    if method.mods.annotations.is_empty() || has_annotation(&method.mods.annotations, &[OVERRIDE.to_string()], unit) {
        return;
    }
    let names = Names::of(unit, context.text);
    if !names.has_annotation(&method.mods, TEST_ANNOTATIONS) || names.extends_test_case(class) {
        return;
    }
    let Some((prefix, new_name)) = renamed(&method.name, &context.options.test_method_prefix.prefixes) else {
        return;
    };
    let message = format!("Test method name starts with the unnecessary prefix `{prefix}`");
    let diagnostic = Diagnostic::new(Rule::TestMethodPrefix, method.name_pos, message);
    let fix = Rename::ranges(context, &method.name, &new_name)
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

/// The methods of `Object`: a test method cannot take their names.
const OBJECT_METHODS: &[&str] =
    &["clone", "equals", "finalize", "getClass", "hashCode", "notify", "notifyAll", "toString", "wait"];

/// The search of a file for the places to rename a method.
struct Rename<'a> {
    /// The class declaring the method.
    class: &'a Tree,
    old: &'a str,
    new: &'a str,
    prefixes: &'a [String],
    text: &'a str,
    /// The ranges of the old name found so far.
    ranges: Vec<Range<usize>>,
    declarations: usize,
    /// Whether no place found so far forbids the rename.
    safe: bool,
}

impl Rename<'_> {
    /// The ranges of the old name in the file's only declaration of a method so named, and of its calls and method
    /// references, unqualified or on `this`. `None` if renaming them to the new name may change or break the code:
    /// a method has the new name, would get it from this rule or is called by it unqualified (a statically imported or
    /// inherited one), the old name is declared more than once, called on another object, called unqualified in a
    /// subclass (where it may then call an inherited method) or mentioned in a string.
    fn ranges(context: &Context, old: &str, new: &str) -> Option<Vec<Range<usize>>> {
        let (unit, class) = (context.ancestors.first()?, context.parent()?);
        if OBJECT_METHODS.contains(&new) || !is_method_name(new) {
            return None;
        }
        let prefixes = &context.options.test_method_prefix.prefixes;
        let text = context.text;
        let mut rename = Rename { class, old, new, prefixes, text, ranges: Vec::new(), declarations: 0, safe: true };
        rename.visit(unit, false);
        (rename.safe && rename.declarations == 1).then_some(rename.ranges)
    }

    /// Visits the tree and its descendants; `in_subclass` if they are in a class with a supertype other than the class
    /// declaring the method.
    fn visit(&mut self, tree: &Tree, in_subclass: bool) {
        let (old, new) = (self.old, self.new);
        // `Some(None)` where the tree forbids the rename.
        let place = match &tree.kind {
            K::Method(method) if self.takes_new_name(&method.name) => Some(None),
            K::Method(method) if method.name == old => {
                self.declarations += 1;
                Some(Some(method.name_pos..method.name_pos + old.len()))
            }
            K::MethodInvocation { select, .. } => match &select.kind {
                K::Ident(name) if name == new => Some(None),
                K::Ident(name) if name == old => Some((!in_subclass).then_some(select.start..select.end)),
                K::MemberSelect { expr, name } if name == old => {
                    Some(self.name_at_end(select).filter(|_| is_this(expr)))
                }
                _ => None,
            },
            K::MemberRef { qual, name: Some(name), .. } if name == old => {
                Some(self.name_at_end(tree).filter(|_| is_this(qual)))
            }
            K::Literal(LitKind::String) if occurs_as_word(old, &self.text[tree.start..tree.end]) => Some(None),
            _ => None,
        };
        match place {
            Some(Some(range)) => self.ranges.push(range),
            Some(None) => self.safe = false,
            None => {}
        }
        if !self.safe {
            return;
        }
        let in_subclass = match &tree.kind {
            K::Class(_) if std::ptr::eq(tree, self.class) => false,
            K::Class(class) => in_subclass || class.extends.is_some() || !class.implements.is_empty(),
            K::NewClass { body, .. } => in_subclass || body.is_some(),
            _ => in_subclass,
        };
        tree.for_each_child(&mut |child| self.visit(child, in_subclass));
    }

    /// Whether a method so named has the new name or would get it from this rule.
    fn takes_new_name(&self, name: &str) -> bool {
        name == self.new || name != self.old && renamed(name, self.prefixes).is_some_and(|(_, n)| n == self.new)
    }

    /// The range of the old name at the end of the tree.
    fn name_at_end(&self, tree: &Tree) -> Option<Range<usize>> {
        Some(tree.end - self.old.len()..tree.end).filter(|r| self.text.get(r.clone()) == Some(self.old))
    }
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
