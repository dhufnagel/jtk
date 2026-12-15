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

use jtk_parser::ast::{ClassDecl, K, Mods, Tag, Tree, VarDecl};

// Batch 7.
mod commented_out_code;
mod public_constructor_in_abstract_class;
mod same_return_value;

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
];

/// Whether a stray semicolon, which counts as a member, is between two members.
fn has_semicolon(between: std::ops::Range<usize>, context: &Context) -> bool {
    context.tokens().in_range(between).any(|token| &context.text[token] == ";")
}

/// The line (from 1) of an offset.
fn line(offset: usize, text: &str) -> usize {
    text.as_bytes()[..offset].iter().filter(|&&b| b == b'\n').count() + 1
}

/// The qualified name of a type or package (or annotation) without type arguments and annotations: `a.b.C<D>` is
/// `a.b.C`.
fn qualified_name(tree: &Tree) -> String {
    let mut name = String::new();
    append_name(tree, &mut name);
    name
}

fn append_name(tree: &Tree, name: &mut String) {
    let segment = match &tree.kind {
        K::Ident(segment) | K::Primitive(segment) => segment,
        K::MemberSelect { expr, name: segment } => {
            append_name(expr, name);
            segment
        }
        K::Parameterized { base, .. } | K::Annotated { base, .. } => return append_name(base, name),
        K::ArrayType { elem, .. } => return append_name(elem, name),
        _ => return,
    };
    if !name.is_empty() {
        name.push('.');
    }
    name.push_str(segment);
}

/// The last segment of a qualified name.
pub(in crate::lint) fn simple_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The package a compilation unit declares, or `""`.
pub(in crate::lint) fn package_name(unit: &Tree) -> String {
    match &unit.kind {
        K::CompilationUnit { package: Some((_, name)), .. } => qualified_name(name),
        _ => String::new(),
    }
}

/// The imports of the compilation unit.
fn imports(unit: &Tree) -> &[Tree] {
    match &unit.kind {
        K::CompilationUnit { imports, .. } => imports,
        _ => &[],
    }
}

/// The qualified names of the single-type imports (not `a.*`), static ones included.
fn single_type_imports(unit: &Tree) -> impl Iterator<Item = String> + '_ {
    imports(unit).iter().filter_map(|import| match &import.kind {
        K::Import { name, .. } if !matches!(&name.kind, K::MemberSelect { name, .. } if name == "*") => {
            Some(qualified_name(name))
        }
        _ => None,
    })
}

/// Whether one of the annotations is one of the names, qualified (`jakarta.persistence.Entity`). As in Checkstyle, an
/// annotation matches by its qualified name, or by its simple name unless a single-type import of the compilation
/// unit names another type so.
///
/// This is looser than the PMD-style matching of A010's test annotations, which needs the qualified name or a
/// single-type import, and stricter than the rules that match well-known annotations by simple name alone (such as
/// `@Override`): it serves the options that list annotations by qualified name, whose simple names may clash.
pub(in crate::lint) fn has_annotation<S: AsRef<str>>(annotations: &[Tree], names: &[S], unit: &Tree) -> bool {
    annotations.iter().any(|annotation| match &annotation.kind {
        K::Annotation { ty, .. } => refers_to_one_of(ty, names, unit),
        _ => false,
    })
}

/// Whether the type, as written, refers to one of the names (qualified): by its qualified name, or by its simple name
/// unless a single-type import of the compilation unit names another type so.
fn refers_to_one_of<S: AsRef<str>>(ty: &Tree, names: &[S], unit: &Tree) -> bool {
    let name = qualified_name(ty);
    is_one_of(&name, names)
        || (names.iter().any(|n| simple_name(n.as_ref()) == name) && !imports_other_type(&name, names, unit))
}

/// Whether the compilation unit imports a type with the simple name other than the names.
fn imports_other_type<S: AsRef<str>>(simple: &str, names: &[S], unit: &Tree) -> bool {
    single_type_imports(unit).any(|name| simple_name(&name) == simple && !is_one_of(&name, names))
}

fn is_one_of<S: AsRef<str>>(name: &str, names: &[S]) -> bool {
    names.iter().any(|n| n.as_ref() == name)
}

/// Whether one of the parameters has one of the types, qualified (`jakarta.interceptor.InvocationContext`), matched
/// as `has_annotation` matches annotations. Type arguments do not matter; arrays and varargs do not match.
pub(in crate::lint) fn has_parameter_type(params: &[VarDecl], names: &[String], unit: &Tree) -> bool {
    params.iter().filter_map(|param| param.ty.as_deref()).any(|ty| match &ty.kind {
        K::ArrayType { .. } => false,
        _ => refers_to_one_of(ty, names, unit),
    })
}

/// Whether the modifiers have `@Override`, matched by simple name.
pub(in crate::lint) fn has_override(mods: &Mods) -> bool {
    mods.annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => match &ty.kind {
            K::Ident(name) | K::MemberSelect { name, .. } => name == "Override",
            _ => false,
        },
        _ => false,
    })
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
