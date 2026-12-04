//! B030: operators whose precedence is easy to misread, mixed without parentheses (Error Prone OperatorPrecedence):
//! `&&` inside `||` (`a && b || c`), and shift operators mixed with arithmetic (`a << b + c`, `a + b << c`). The
//! code is correct, but readers often group it differently than the compiler.
//!
//! Fix: parentheses around the inner operation, which keep the meaning: `(a && b) || c`, `a << (b + c)`. S006 leaves
//! these parentheses alone.

use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};

const CONDITIONAL: &[&str] = &["&&", "||"];
const SHIFT: &[&str] = &["<<", ">>", ">>>"];
const ARITHMETIC: &[&str] = &["+", "-", "*", "/", "%"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Binary { op: outer, lhs, rhs } = &tree.kind else { return };
    for operand in [lhs, rhs] {
        let K::Binary { op: inner, .. } = &operand.kind else { continue };
        if !is_confusing(inner, outer) {
            continue;
        }
        let message = format!("'{inner}' inside '{outer}' without parentheses: the precedence is easy to misread");
        let fix = Edit::new(operand.start..operand.end, format!("({})", context.source(operand)));
        diagnostics.push(Diagnostic::new(Rule::OperatorPrecedence, operand.start, message).with_fix(vec![fix]));
    }
}

/// Whether an operation directly inside another one, without parentheses, is easy to misread. The parentheses of
/// exactly these operations are not unnecessary for S006.
pub(in crate::lint) fn is_confusing(inner: &str, outer: &str) -> bool {
    let both = |group: &[&str]| group.contains(&inner) && group.contains(&outer);
    let one_each =
        |a: &[&str], b: &[&str]| a.contains(&inner) && b.contains(&outer) || b.contains(&inner) && a.contains(&outer);
    both(CONDITIONAL) && inner != outer || one_each(SHIFT, ARITHMETIC)
}
