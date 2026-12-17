//! Rules of group X: user-defined, which do nothing until configured.

mod annotation_constraint;
mod forbidden_name;

use super::Rule;

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::ForbiddenName, &[Tag::Method, Tag::Class, Tag::Vars], forbidden_name::check),
    (Rule::AnnotationConstraint, &[Tag::Method, Tag::Class, Tag::Vars], annotation_constraint::check),
];
