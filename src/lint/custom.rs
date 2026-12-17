//! Rules of group X: user-defined, which do nothing until configured.

mod annotated_type_name;
mod annotation_constraint;
mod annotation_visibility;
mod forbidden_name;
mod restricted_call;

use super::Rule;

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::ForbiddenName, &[Tag::Method, Tag::Class, Tag::Vars], forbidden_name::check),
    (Rule::RestrictedCall, &[Tag::MethodInvocation, Tag::NewClass, Tag::MemberRef], restricted_call::check),
    (Rule::AnnotatedTypeName, &[Tag::Class], annotated_type_name::check),
    (Rule::AnnotationConstraint, &[Tag::Method, Tag::Class, Tag::Vars], annotation_constraint::check),
    (Rule::AnnotationVisibility, &[Tag::Method, Tag::Class, Tag::Vars], annotation_visibility::check),
];
