//! Rules of group A: design and structure of types and files.

mod constant_interface;
mod constructor_grouping;
mod declaration_usage_distance;
mod final_class;
mod magic_number;
mod mutable_exception;
mod one_top_level_class;
mod outer_type_filename;
mod overload_order;
mod package_directory;
mod utility_class_constructor;
mod visibility_modifier;

mod abstract_without_abstract;
mod throws_exception;

mod mutable_public_array;
mod protected_in_final_class;

use jtk_parser::ast::{ClassDecl, K, Tag, Tree};

// Batch 7.
mod commented_out_code;
mod public_constructor_in_abstract_class;
mod same_return_value;

mod non_final_static_field;
mod primitive_time_value;
mod public_member_in_non_public_type;
mod static_collection;

use super::Rule;
use super::tree::Context;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::UtilityClassConstructor, &[Tag::Class], utility_class_constructor::check),
    (Rule::FinalClass, &[Tag::Class], final_class::check),
    (Rule::VisibilityModifier, &[Tag::Vars], visibility_modifier::check),
    (Rule::MutableException, &[Tag::Class], mutable_exception::check),
    (Rule::ConstantInterface, &[Tag::Class], constant_interface::check),
    (Rule::OneTopLevelClass, &[Tag::CompilationUnit], one_top_level_class::check),
    (Rule::PackageDirectory, &[Tag::CompilationUnit], package_directory::check),
    (Rule::OverloadOrder, &[Tag::Class, Tag::NewClass], overload_order::check),
    (Rule::ConstructorGrouping, &[Tag::Class], constructor_grouping::check),
    (Rule::ThrowsException, &[Tag::Method], throws_exception::check),
    (Rule::AbstractWithoutAbstract, &[Tag::Class], abstract_without_abstract::check),
    (Rule::DeclarationUsageDistance, &[Tag::Block, Tag::Switch, Tag::SwitchExpr], declaration_usage_distance::check),
    (Rule::MagicNumber, &[Tag::Literal], magic_number::check),
    (Rule::OuterTypeFilename, &[Tag::CompilationUnit], outer_type_filename::check),
    (Rule::ProtectedInFinalClass, &[Tag::Class], protected_in_final_class::check),
    (Rule::MutablePublicArray, &[Tag::Vars], mutable_public_array::check),
    // Batch 7.
    (Rule::PublicConstructorInAbstractClass, &[Tag::Class], public_constructor_in_abstract_class::check),
    (Rule::CommentedOutCode, &[Tag::CompilationUnit], commented_out_code::check),
    (Rule::SameReturnValue, &[Tag::Method], same_return_value::check),
    (Rule::PrimitiveTimeValue, &[Tag::CompilationUnit], primitive_time_value::check),
    (Rule::NonFinalStaticField, &[Tag::Vars], non_final_static_field::check),
    (Rule::StaticCollection, &[Tag::Vars], static_collection::check),
    (Rule::PublicMemberInNonPublicType, &[Tag::Class], public_member_in_non_public_type::check),
];

/// Whether a stray semicolon, which counts as a member, is between two members.
fn has_semicolon(between: std::ops::Range<usize>, context: &Context) -> bool {
    context.tokens().in_range(between).any(|token| &context.text[token] == ";")
}

/// The line (from 1) of an offset.
fn line(offset: usize, text: &str) -> usize {
    text.as_bytes()[..offset].iter().filter(|&&b| b == b'\n').count() + 1
}

/// The top-level type declarations of a compilation unit.
fn top_level_types(unit: &Tree) -> impl Iterator<Item = (&Tree, &ClassDecl)> {
    let types = match &unit.kind {
        K::CompilationUnit { types, .. } => types.as_slice(),
        _ => &[],
    };
    types.iter().filter_map(|t| match &t.kind {
        K::Class(class) => Some((t, &**class)),
        _ => None,
    })
}
