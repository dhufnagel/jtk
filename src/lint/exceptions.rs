//! Rules of group E: exceptions and resources.

mod rethrowing_catch;
mod wrapped_in_same_exception;

use super::Rule;

use jtk_parser::ast::{Catch, K, Tag, Tree};

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::RethrowingCatch, &[Tag::Try], rethrowing_catch::check),
    (Rule::WrappedInSameException, &[Tag::Try], wrapped_in_same_exception::check),
];

/// The thrown expression if the catch clause's block is a single `throw` statement.
fn only_throw(catch: &Catch) -> Option<&Tree> {
    match &catch.block.kind {
        K::Block { stmts, .. } => match stmts.as_slice() {
            [Tree { kind: K::Throw(expression), .. }] => Some(expression),
            _ => None,
        },
        _ => None,
    }
}
