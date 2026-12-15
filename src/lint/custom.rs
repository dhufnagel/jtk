//! Rules of group X: user-defined, which do nothing until configured.

mod forbidden_method_name;

use super::Rule;

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] =
    &[(Rule::ForbiddenMethodName, &[Tag::Method], forbidden_method_name::check)];
