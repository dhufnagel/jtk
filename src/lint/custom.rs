//! Rules of group X: user-defined, which do nothing until configured.

mod forbidden_name;
mod required_supertype;

use super::{Rule, RuleOptions};

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::ForbiddenName, &[Tag::Method, Tag::Class, Tag::Vars], forbidden_name::check),
    (Rule::RequiredSupertype, &[Tag::Class], required_supertype::check),
];

/// Whether X009 may check the supertypes of a type in the text: whether it mentions the simple name of the annotation
/// of one of its rules.
pub(super) fn may_need_supertypes(options: &RuleOptions, text: &str) -> bool {
    options.required_supertype.rules.iter().any(|rule| text.contains(super::names::simple_name(&rule.annotation)))
}
