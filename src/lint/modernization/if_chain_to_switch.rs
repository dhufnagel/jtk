//! M021: an `if`-`else if` chain that tests one variable against string literals, enum constants or types and could
//! be a `switch` (IntelliJ IfCanBeSwitch, Error Prone IfChainToSwitch, NetBeans "Convert to switch"), Java 21.
//!
//! A chain is reported when at least `min-branches` (default 3) of its conditions, from its start, test the same
//! name or field (`s`, `this.s`, `a.s`) in one of these ways, all the same:
//!
//! - string literals: `"a".equals(s)` or `s.equals("a")`;
//! - enum constants: `s == Color.RED`, `s == RED` or `Color.RED == s`, where `Color` is an enum declared in the same
//!   file with the constant `RED` (unqualified only in the body of that enum, where the name is in scope); without
//!   a classpath the type of other constants (`Type.CONSTANT`) is unknown, and a static field that is no enum
//!   constant is no valid case label;
//! - type patterns: `s instanceof Circle c` or a record pattern; a plain `s instanceof Circle` is left out, as its
//!   `case` needs a pattern variable.
//!
//! Strings and enums may be joined by `||` (`"a".equals(s) || "b".equals(s)` becomes `case "a", "b"`). The `else`
//! after the last matching condition, also a further `if` of another kind, becomes the `default` branch. A chain that
//! continues one whose condition matches too is part of that one; one that follows a different condition (`else if`)
//! is reported on its own.
//!
//! The whole rule needs Java 21, as the issue asks: type patterns need it, and the fix writes `case null` (Java 21)
//! to keep the meaning for `null`, which a switch would otherwise throw on. String and enum switches exist since Java
//! 7 and 5, but the selection gates rules as a whole.
//!
//! Unsafe fix to an arrow switch (`case "a" -> { ... }`), the bodies copied as they are. `default` becomes
//! `case null, default` unless a condition of the form `s.equals("a")` would throw on `null` already, and is
//! written (empty) where the chain has no `else` but `null` must not throw or a pattern switch must be exhaustive.
//! Unsafe because the types are unknown: the selector may not be a `String` or the enum (`Object o` with
//! `"a".equals(o)`), and a type may dominate a later one (`CharSequence` before `String`), which does not compile.
//! No fix with comments outside the bodies, duplicate labels, a body with a `break` that would end the switch or a
//! `yield`, or a pattern variable named after the chain (flow scoping can keep it in scope after an `if`).
//!
//! Option `min-branches`: the number of matching conditions that makes a chain reported.

use crate::lint::modernization::enhanced_switch::breaks_switch;
use crate::lint::modernization::instanceof_pattern::is_name_or_field;
use crate::lint::modernization::text_block::line_indentation;
use crate::lint::names::declared_type_decls;
use crate::lint::tree::{Context, for_each_descendant, occurs_as_word, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, LitKind, Tree};

pub fn check(statement: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::If { cond, then, else_ } = &statement.kind else { return };
    let Some(first) = case_test(cond, context) else { return };
    if continues_chain(statement, &first, context) {
        return;
    }
    let mut cases = vec![(first, &**then)];
    let mut rest = else_.as_deref();
    let default = loop {
        let Some(next) = rest else { break None };
        let K::If { cond, then, else_ } = &next.kind else { break Some(next) };
        match case_test(cond, context) {
            Some(test) if test.joins(&cases[0].0) => cases.push((test, then)),
            _ => break Some(next),
        }
        rest = else_.as_deref();
    };
    if cases.len() < context.options.if_chain_to_switch.min_branches {
        return;
    }
    let selector = cases[0].0.selector;
    let message = format!("if-else chain over {selector} can be a switch");
    let diagnostic = Diagnostic::new(Rule::IfChainToSwitch, statement.start, message);
    diagnostics.push(match switch_edit(statement, &cases, default, context) {
        Some(edit) => diagnostic.with_unsafe_fix(vec![edit]),
        None => diagnostic,
    });
}

/// What a condition tests.
struct CaseTest<'t> {
    /// The source of the tested name or field.
    selector: &'t str,
    kind: LabelKind<'t>,
    /// The sources of the case labels.
    labels: Vec<&'t str>,
    /// Whether the test throws when the selector is `null` (`s.equals("a")`).
    throws_on_null: bool,
    /// The names of the pattern variables the test declares.
    bindings: Vec<&'t str>,
}

#[derive(PartialEq)]
enum LabelKind<'t> {
    String,
    /// The enum's simple name.
    Enum(&'t str),
    Pattern,
}

impl CaseTest<'_> {
    fn joins(&self, other: &CaseTest) -> bool {
        self.selector == other.selector && self.kind == other.kind
    }
}

/// What the condition tests, if it can be a case label.
fn case_test<'t>(condition: &'t Tree, context: &Context<'t>) -> Option<CaseTest<'t>> {
    let condition = strip_parens(condition);
    match &condition.kind {
        K::Binary { op, lhs, rhs } if op == "||" => {
            let (mut left, right) = (case_test(lhs, context)?, case_test(rhs, context)?);
            if !left.joins(&right) || left.kind == LabelKind::Pattern {
                return None;
            }
            left.labels.extend(right.labels);
            left.throws_on_null |= right.throws_on_null;
            left.bindings.extend(right.bindings);
            Some(left)
        }
        K::Binary { op, lhs, rhs } if op == "==" => {
            let (lhs, rhs) = (strip_parens(lhs), strip_parens(rhs));
            let (selector, (enum_name, constant)) = match enum_constant(rhs, context) {
                Some(constant) => (lhs, constant),
                None => (rhs, enum_constant(lhs, context)?),
            };
            is_name_or_field(selector).then(|| CaseTest {
                selector: context.source(selector),
                kind: LabelKind::Enum(enum_name),
                labels: vec![constant],
                throws_on_null: false,
                bindings: Vec::new(),
            })
        }
        K::MethodInvocation { select, args, .. } => {
            let K::MemberSelect { expr, name } = &select.kind else { return None };
            let [argument] = args.as_slice() else { return None };
            let (expr, argument) = (strip_parens(expr), strip_parens(argument));
            if name != "equals" {
                return None;
            }
            let (selector, literal, throws_on_null) = if is_string_literal(expr) {
                (argument, expr, false)
            } else if is_string_literal(argument) {
                (expr, argument, true)
            } else {
                return None;
            };
            is_name_or_field(selector).then(|| CaseTest {
                selector: context.source(selector),
                kind: LabelKind::String,
                labels: vec![context.source(literal)],
                throws_on_null,
                bindings: Vec::new(),
            })
        }
        K::InstanceOf { expr, target } => {
            let expr = strip_parens(expr);
            let is_pattern = matches!(target.kind, K::BindingPattern { .. } | K::RecordPattern { .. });
            (is_pattern && is_name_or_field(expr)).then(|| CaseTest {
                selector: context.source(expr),
                kind: LabelKind::Pattern,
                labels: vec![context.source(target)],
                throws_on_null: false,
                bindings: bindings(target),
            })
        }
        _ => None,
    }
}

/// Whether the `if` is the `else` of an `if` whose condition belongs to the same chain, which is reported there.
fn continues_chain(statement: &Tree, first: &CaseTest, context: &Context) -> bool {
    let Some(parent) = context.parent() else { return false };
    let K::If { cond, else_: Some(else_), .. } = &parent.kind else { return false };
    std::ptr::eq(&**else_, statement) && case_test(cond, context).is_some_and(|t| t.joins(first))
}

/// `Color.RED` or `RED` naming a constant of an enum declared in the file: the enum's simple name and the constant.
fn enum_constant<'t>(tree: &'t Tree, context: &Context<'t>) -> Option<(&'t str, &'t str)> {
    let unit: &'t Tree = context.ancestors.first()?;
    let enums = declared_type_decls(unit).into_iter().filter(|(_, class)| class.kind == ClassKind::Enum);
    let has_constant = |class: &ClassDecl, name: &str| class.enum_constants.iter().any(|c| c.name == name);
    match &tree.kind {
        K::MemberSelect { expr, name } => {
            let K::Ident(type_name) = &expr.kind else { return None };
            let found = enums.into_iter().any(|(_, class)| class.name == *type_name && has_constant(class, name));
            found.then_some((type_name.as_str(), name.as_str()))
        }
        K::Ident(name) => context.ancestors.iter().rev().find_map(|ancestor| match &ancestor.kind {
            K::Class(class) if class.kind == ClassKind::Enum && has_constant(class, name) => {
                Some((class.name.as_str(), name.as_str()))
            }
            _ => None,
        }),
        _ => None,
    }
}

fn is_string_literal(tree: &Tree) -> bool {
    matches!(tree.kind, K::Literal(LitKind::String))
}

/// The edit that writes the chain as a switch, if that keeps the code valid apart from the types.
fn switch_edit(
    statement: &Tree,
    cases: &[(CaseTest, &Tree)],
    default: Option<&Tree>,
    context: &Context,
) -> Option<Edit> {
    let text = context.text;
    let bodies: Vec<&Tree> = cases.iter().map(|(_, body)| *body).chain(default).collect();
    let in_body = |offset: usize| bodies.iter().any(|b| b.start <= offset && offset < b.end);
    if context.tokens().comments_in(statement.start..statement.end).any(|c| !in_body(c.start))
        || bodies.iter().any(|b| breaks_switch(b) || has_yield(b))
    {
        return None;
    }
    let labels: Vec<&str> = cases.iter().flat_map(|(test, _)| test.labels.iter().copied()).collect();
    if labels.iter().enumerate().any(|(i, label)| labels[..i].contains(label)) {
        return None;
    }
    // A pattern variable of a branch that cannot complete normally while the others can is in scope after the
    // chain (`if (!(o instanceof A a)) ...`-like flow scoping), but not after a switch.
    let block_end =
        context.ancestors.iter().rev().find(|a| matches!(a.kind, K::Block { .. })).map_or(text.len(), |b| b.end);
    let after = &text[statement.end..block_end];
    if cases.iter().flat_map(|(test, _)| &test.bindings).any(|name| occurs_as_word(name, after)) {
        return None;
    }
    let indent = line_indentation(statement.start, text);
    let mut code = format!("switch ({}) {{\n", cases[0].0.selector);
    for (test, body) in cases {
        code.push_str(&format!("{indent}case {} -> {}\n", test.labels.join(", "), arm(body, context)));
    }
    let throws_on_null = cases.iter().any(|(test, _)| test.throws_on_null);
    let default_label = if throws_on_null { "default" } else { "case null, default" };
    match default {
        Some(body) => code.push_str(&format!("{indent}{default_label} -> {}\n", arm(body, context))),
        None if !throws_on_null || cases[0].0.kind == LabelKind::Pattern => {
            code.push_str(&format!("{indent}{default_label} -> {{}}\n"));
        }
        None => {}
    }
    code.push_str(indent);
    code.push('}');
    Some(Edit::new(statement.start..statement.end, code))
}

/// The right side of an arrow case: a block or expression statement as it is, other statements in a block.
fn arm(body: &Tree, context: &Context) -> String {
    match body.kind {
        K::Block { .. } | K::ExprStmt(_) | K::Throw(_) => context.source(body).to_string(),
        _ => format!("{{ {} }}", context.source(body)),
    }
}

/// The names of the variables a pattern declares, nested ones included.
fn bindings<'t>(pattern: &'t Tree) -> Vec<&'t str> {
    let mut names = Vec::new();
    let mut add = |tree: &'t Tree| {
        if let K::BindingPattern { var } = &tree.kind {
            names.push(var.name.as_str());
        }
    };
    add(pattern);
    for_each_descendant(pattern, &mut |tree, _| {
        add(tree);
        true
    });
    names
}

fn has_yield(tree: &Tree) -> bool {
    let mut found = matches!(tree.kind, K::Yield(_));
    tree.for_each_child(&mut |child| found = found || has_yield(child));
    found
}
