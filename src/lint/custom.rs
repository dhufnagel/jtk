//! Rules of group X: user-defined, which do nothing until configured.

mod forbidden_name;
mod package_type_constraint;

use super::Rule;

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::ForbiddenName, &[Tag::Method, Tag::Class, Tag::Vars], forbidden_name::check),
    (Rule::PackageTypeConstraint, &[Tag::Class], package_type_constraint::check),
];
