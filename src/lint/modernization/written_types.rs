//! The type an expression has as far as the source shows it without type resolution: that of a literal, a cast, a
//! `new` expression or the declaration of a variable.

use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{is_java_lang_type, names_type};
use crate::lint::tree::{Context, strip_parens};
use jtk_parser::ast::{K, LitKind, Tree, VarDecl};

/// The type of an expression as written.
pub(super) enum WrittenType<'t> {
    /// The type of a literal: `String`, `char`, `int` or `boolean`.
    Literal(&'static str),
    /// A type as written in a cast, a `new` expression or a declaration.
    Type(&'t Tree),
    /// An array created by `new`, with the element type and the number of dimensions.
    Array(&'t Tree, usize),
}

impl WrittenType<'_> {
    /// The simple name of the type, with `[]` for each array dimension and without type arguments.
    pub fn simple_name(&self) -> Option<String> {
        match self {
            WrittenType::Literal(name) => Some(name.to_string()),
            WrittenType::Type(ty) => simple_type_name(ty),
            WrittenType::Array(elem, dims) => Some(format!("{}{}", simple_type_name(elem)?, "[]".repeat(*dims))),
        }
    }

    /// Whether the type is the class `qualified`, resolved through the file's imports (see [`names_type`]); a
    /// `java.lang` class also by its simple name unless the file declares or imports another class of that name.
    pub fn is(&self, qualified: &str, unit: &Tree) -> bool {
        match self {
            WrittenType::Literal(name) => qualified == "java.lang.String" && *name == "String",
            WrittenType::Type(ty) => is_type(ty, qualified, unit),
            WrittenType::Array(..) => false,
        }
    }
}

/// Whether the written type names the class `qualified`, as [`WrittenType::is`] tells.
pub(super) fn is_type(ty: &Tree, qualified: &str, unit: &Tree) -> bool {
    if qualified.strip_prefix("java.lang.").is_some_and(|simple| !simple.contains('.')) {
        is_java_lang_type(ty, qualified, unit)
    } else {
        names_type(ty, qualified, unit)
    }
}

/// The type of the expression `arg` of the call `call` as written. For a variable declared with `var`, the type of
/// its initializer, unless that is a name, which the call may see shadowed. `None` if it is not known.
pub(super) fn written_type<'t>(arg: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<WrittenType<'t>> {
    match &strip_parens(arg).kind {
        K::Literal(LitKind::String) => Some(WrittenType::Literal("String")),
        K::Literal(LitKind::Char) => Some(WrittenType::Literal("char")),
        K::Literal(LitKind::Int) => Some(WrittenType::Literal("int")),
        K::Literal(LitKind::Boolean) => Some(WrittenType::Literal("boolean")),
        K::Cast { ty, .. } => Some(WrittenType::Type(ty)),
        K::NewClass { ident, .. } => Some(WrittenType::Type(ident)),
        K::NewArray { elem: Some(elem), dims, .. } => Some(WrittenType::Array(elem, dims.len().max(1))),
        K::Ident(name) => match declaration(call, &context.ancestors, name, context)? {
            Declared::Var(VarDecl { ty: Some(ty), .. }) => Some(WrittenType::Type(ty)),
            Declared::Var(VarDecl { ty: None, init: Some(init), .. }) if !matches!(init.kind, K::Ident(_)) => {
                written_type(init, call, context)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The simple name of the type of `arg` as written (see [`WrittenType::simple_name`]).
pub(super) fn type_name<'t>(arg: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<String> {
    written_type(arg, call, context)?.simple_name()
}

/// The simple name of a type as written, with `[]` for each array dimension and without type arguments.
fn simple_type_name(ty: &Tree) -> Option<String> {
    match &ty.kind {
        K::Ident(name) | K::Primitive(name) | K::MemberSelect { name, .. } => Some(name.clone()),
        K::Parameterized { base, .. } | K::Annotated { base, .. } => simple_type_name(base),
        K::ArrayType { elem, dims } => Some(format!("{}{}", simple_type_name(elem)?, "[]".repeat(dims.len()))),
        _ => None,
    }
}
