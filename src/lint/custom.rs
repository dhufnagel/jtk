//! Rules of group X: user-defined, which do nothing until configured.

mod annotated_type_name;
mod annotation_constraint;
mod annotation_visibility;
mod forbidden_name;
mod restricted_call;
mod required_supertype;
mod package_type_constraint;
mod import_control;

use super::{Rule, RuleOptions};

use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::ForbiddenName, &[Tag::Method, Tag::Class, Tag::Vars], forbidden_name::check),
    (Rule::RestrictedCall, &[Tag::MethodInvocation, Tag::NewClass, Tag::MemberRef], restricted_call::check),
    (Rule::AnnotatedTypeName, &[Tag::Class], annotated_type_name::check),
    (Rule::AnnotationConstraint, &[Tag::Method, Tag::Class, Tag::Vars], annotation_constraint::check),
    (Rule::AnnotationVisibility, &[Tag::Method, Tag::Class, Tag::Vars], annotation_visibility::check),
    (Rule::RequiredSupertype, &[Tag::Class], required_supertype::check),
    (Rule::PackageTypeConstraint, &[Tag::Class], package_type_constraint::check),
    (Rule::ImportControl, &[Tag::CompilationUnit], import_control::check),
];

/// Whether X009 may check the supertypes of a type in the text: whether it mentions the simple name of the annotation
/// of one of its rules.
pub(super) fn may_need_supertypes(options: &RuleOptions, text: &str) -> bool {
    options.required_supertype.rules.iter().any(|rule| text.contains(super::names::simple_name(&rule.annotation)))
}
