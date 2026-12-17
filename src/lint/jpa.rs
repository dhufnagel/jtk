//! Rules of group J: JPA (Jakarta Persistence and `javax.persistence`, Hibernate).

mod entity_constructor_visibility;
mod ordinal_enum_attribute;
mod shared;

use super::Rule;

use jtk_parser::ast::Tag;

pub(super) use shared::may_declare_persistent_types;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::OrdinalEnumAttribute, &[Tag::Class], ordinal_enum_attribute::check),
    (Rule::EntityConstructorVisibility, &[Tag::Class], entity_constructor_visibility::check),
];
