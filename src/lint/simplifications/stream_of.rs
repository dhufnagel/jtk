//! S189: `Arrays.stream(new T[] {a, b})` or `Arrays.asList(a, b).stream()` instead of `Stream.of(a, b)` (GitHub issue
//! #55): the array or list is created only to stream the listed elements, which `Stream.of` does directly.
//!
//! Reported: `Arrays.stream` with a single argument that creates an array with at least one listed element, and
//! `stream()` on `Arrays.asList` with at least one listed element: a single argument only if it is certainly no array
//! (a literal other than `null`, `new C(...)` or a variable declared with a type other than an array type), as
//! `Arrays.asList(array)` lists the elements of an array. `Arrays.stream(array, from, to)`, arrays without
//! initializer, and empty ones (`new T[] {}`, `Arrays.asList()`, for which `Stream.empty()` would be the choice, see
//! S150) are not reported. `int`, `long` and `double` arrays stream through `IntStream.of`, `LongStream.of` and
//! `DoubleStream.of`, as `Arrays.stream` does; arrays of other primitives have no `Arrays.stream`.
//! `List.of(a, b).stream()` is not reported either: unlike `Stream.of`, it rejects null elements.
//!
//! Safe fix: `Stream.of(a, b)` (or `IntStream.of(a, b)`, ...), the same elements in the same order. `Stream.of`
//! infers the element type from the elements, while the array has the type it names: where the elements may have
//! another type than the array's `T` (`new Number[] {1, 2}`), the fix writes `Stream.<T>of(1, 2)`. They are known to
//! have the type `T` if they are literals of `T` (`String`, `Integer`, `Long`, `Double`, `Float`, `Character` or
//! `Boolean`), `new T(...)` or variables declared as `T`. `Arrays.asList` infers its type from the elements as
//! `Stream.of` does, so its type arguments are kept as they are. `Stream.of(x)` with a single argument streams the
//! elements of an array `x` like `Arrays.asList(x)`, but unlike `new T[] {x}`: so the fix is left out for a single
//! element if `T` is an array type, or if `T` is `Object`, `Serializable` or `Cloneable` and the element is not
//! certainly no array (as above). No fix either for `Byte`, `Short` and `Character` arrays whose elements are not
//! known to have that type, as constants such as `1` are narrowed in the initializer but not as arguments; for a
//! single `null` element (which `Stream.of` takes as a null array); for nested array initializers
//! (`new int[][] {{1}}`); for type annotations on the array's dimensions; or for comments in the replaced code
//! outside the elements.
//!
//! `Stream` is written by its simple name if it is imported (alone, or on demand while the file already uses the
//! simple name) or the file is in its package; otherwise the fix imports it like B148 imports `ZoneId`, or writes
//! `java.util.stream.Stream` where the simple name may refer to another type or the file has no imports to sort it
//! among. An import of `Arrays` that becomes unused is left to the formatter: `jtk` removes unused imports,
//! `jtk lint --fix` does not (no rule reports them).
//!
//! Limits: `Arrays` must be `java.util.Arrays` by its qualified name or through the imports; statically imported
//! `stream` and `asList` are not reported.

use crate::lint::class_reference::class_name;
use crate::lint::declarations::{Declared, declaration};
use crate::lint::design::simple_name;
use crate::lint::names::names_type;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree, VarDecl};

use super::shared_batch3::{is_declared_as, without_whitespace};

const ARRAYS: &str = "java.util.Arrays";
const STREAM: &str = "java.util.stream.Stream";

/// A stream created from listed elements.
struct Listed<'t> {
    message: String,
    /// The qualified name of the stream class whose `of` takes the elements.
    stream: &'static str,
    /// The type argument `of` needs, if any.
    type_arg: Option<String>,
    /// At least one element.
    elements: &'t [Tree],
    fixable: bool,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some((receiver, args)) = stream_call(tree) else { return };
    let Some(unit) = context.ancestors.first() else { return };
    let listed = match args {
        [array] if names_type(receiver, ARRAYS, unit) => from_array(array, tree, context),
        [] => from_list(receiver, tree, unit, context),
        _ => None,
    };
    let Some(listed) = listed else { return };
    let (Some(first), Some(last)) = (listed.elements.first(), listed.elements.last()) else { return };
    let diagnostic = Diagnostic::new(Rule::StreamOf, tree.start, listed.message);
    let tokens = context.tokens();
    let comment_outside_elements =
        tokens.has_comment(tree.start..first.start) || tokens.has_comment(last.end..tree.end);
    if !listed.fixable || comment_outside_elements {
        diagnostics.push(diagnostic);
        return;
    }
    let mut edits = Vec::new();
    let stream = class_name(unit, listed.stream, context, &mut edits);
    let type_arg = listed.type_arg.map(|t| format!("<{t}>")).unwrap_or_default();
    let elements = &context.text[first.start..last.end];
    edits.push(Edit::new(tree.start..tree.end, format!("{stream}.{type_arg}of({elements})")));
    diagnostics.push(diagnostic.with_fix(edits));
}

/// The receiver and arguments of a call `receiver.stream(...)` without type arguments.
fn stream_call(tree: &Tree) -> Option<(&Tree, &[Tree])> {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return None };
    let K::MemberSelect { expr, name } = &select.kind else { return None };
    (name == "stream" && type_args.is_empty()).then_some((expr, args.as_slice()))
}

/// `Arrays.stream(new T[] {...})`, with the array creation `array`.
fn from_array<'t>(array: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<Listed<'t>> {
    let K::NewArray { elem: Some(elem), dims, dim_annotations, init: Some(elements) } = &array.kind else {
        return None;
    };
    if !dims.is_empty() || elements.is_empty() {
        return None;
    }
    let annotated = dim_annotations.iter().any(|a| !a.is_empty());
    match (dim_annotations.as_slice(), &elem.kind) {
        ([_], K::Primitive(primitive)) => from_primitive_array(primitive, elements, annotated),
        _ => {
            let brackets = dim_annotations.len();
            let component = component_type(elem, brackets, context);
            Some(from_object_array(component, elements, annotated, call, context))
        }
    }
}

/// `Arrays.stream(new int[] {...})` and the like, which stream through `IntStream.of(...)` and the like.
fn from_primitive_array<'t>(primitive: &str, elements: &'t [Tree], annotated: bool) -> Option<Listed<'t>> {
    let stream = match primitive {
        "int" => "java.util.stream.IntStream",
        "long" => "java.util.stream.LongStream",
        "double" => "java.util.stream.DoubleStream",
        _ => return None,
    };
    let message = format!("Arrays.stream(new {primitive}[] {{...}}) instead of {}.of(...)", simple_name(stream));
    Some(Listed { message, stream, type_arg: None, elements, fixable: !annotated })
}

/// `Arrays.stream(new T[] {...})` for a reference type `T`, the array's component type.
fn from_object_array<'t>(
    component: String,
    elements: &'t [Tree],
    annotated: bool,
    call: &'t Tree,
    context: &Context<'t>,
) -> Listed<'t> {
    let typed = elements.iter().all(|e| has_type(e, &component, call, context));
    let fixable = !annotated
        && !has_nested_initializer(elements)
        && !is_narrowed(&component, typed)
        && streams_listed_elements(elements, &component, call, context);
    Listed {
        message: "Arrays.stream(new T[] {...}) instead of Stream.of(...)".to_string(),
        stream: STREAM,
        type_arg: (!typed).then_some(component),
        elements,
        fixable,
    }
}

/// The component type, without whitespace, of an array of the element type `elem` with `brackets` pairs of brackets.
fn component_type(elem: &Tree, brackets: usize, context: &Context) -> String {
    format!("{}{}", without_whitespace(context.source(elem)), "[]".repeat(brackets - 1))
}

/// Whether an element is an array initializer of its own (`{1}` in `new int[][] {{1}}`).
fn has_nested_initializer(elements: &[Tree]) -> bool {
    elements.iter().any(|e| matches!(e.kind, K::NewArray { elem: None, .. }))
}

/// Whether constants among the elements may be narrowed to the component type, which happens in the array
/// initializer (`new Short[] {1}`) but not for arguments.
fn is_narrowed(component: &str, typed: bool) -> bool {
    !typed && matches!(without_java_lang(component), "Byte" | "Short" | "Character")
}

/// Whether `Stream.<T>of` streams the elements themselves: `Stream.of(x)` with a single argument streams the
/// elements of an array `x`, also where `x` is declared as `T`, and takes a single `null` as a null array.
fn streams_listed_elements(elements: &[Tree], component: &str, call: &Tree, context: &Context) -> bool {
    match elements {
        [single] if is_null(single) => false,
        [_] if component.ends_with("[]") => false,
        [single] => !may_be_array(single, component, call, context),
        _ => true,
    }
}

/// `Arrays.asList(...).stream()`, with the receiver `list` of `stream()`.
fn from_list<'t>(list: &'t Tree, call: &'t Tree, unit: &Tree, context: &Context<'t>) -> Option<Listed<'t>> {
    let K::MethodInvocation { select, type_args, args: elements } = &list.kind else { return None };
    let K::MemberSelect { expr: arrays, name } = &select.kind else { return None };
    if name != "asList" || !lists_elements(elements, call, context) || !names_type(arrays, ARRAYS, unit) {
        return None;
    }
    Some(Listed {
        message: "Arrays.asList(...).stream() instead of Stream.of(...)".to_string(),
        stream: STREAM,
        type_arg: type_args.first().map(|t| context.source(t).to_string()),
        elements,
        fixable: true,
    })
}

/// Whether the arguments of `Arrays.asList` are elements, at least one, and not a single array (or `null`) whose
/// elements `asList` would list.
fn lists_elements(args: &[Tree], call: &Tree, context: &Context) -> bool {
    match args {
        [] => false,
        [single] => is_certainly_no_array(single, call, context),
        _ => true,
    }
}

/// The boxed types whose literals have the kind.
const LITERAL_TYPES: &[(&str, LitKind)] = &[
    ("String", LitKind::String),
    ("Integer", LitKind::Int),
    ("Long", LitKind::Long),
    ("Double", LitKind::Double),
    ("Float", LitKind::Float),
    ("Character", LitKind::Char),
    ("Boolean", LitKind::Boolean),
];

/// Whether the element is known to have exactly the type `ty` (written without whitespace).
fn has_type(element: &Tree, ty: &str, call: &Tree, context: &Context) -> bool {
    match &element.kind {
        K::Literal(kind) => LITERAL_TYPES.iter().any(|(name, k)| *name == without_java_lang(ty) && k == kind),
        K::NewClass { outer: None, type_args, ident, body: None, .. } => {
            let created = without_whitespace(context.source(ident));
            type_args.is_empty() && !created.ends_with("<>") && created == ty
        }
        K::Ident(name) => declared_variable(name, call, context).is_some_and(|var| is_declared_as(var, ty, context)),
        _ => false,
    }
}

/// Whether a single element may be an array, which `Stream.<T>of` would stream the elements of: if the component
/// type `T` (not an array type) is a supertype of arrays and the element's own type is not known to be no array.
fn may_be_array(element: &Tree, component: &str, call: &Tree, context: &Context) -> bool {
    let is_array_supertype = matches!(simple_name(component), "Object" | "Serializable" | "Cloneable");
    is_array_supertype && !is_certainly_no_array(element, call, context)
}

/// Whether the expression's type is known not to be an array type: a literal other than `null`, the creation of an
/// object, or a variable declared with another type.
fn is_certainly_no_array(expression: &Tree, call: &Tree, context: &Context) -> bool {
    match &expression.kind {
        K::Literal(kind) => *kind != LitKind::Null,
        K::NewClass { .. } => true,
        K::Ident(name) => declared_variable(name, call, context)
            .and_then(|var| var.ty.as_deref())
            .is_some_and(|ty| !matches!(ty.kind, K::ArrayType { .. })),
        _ => false,
    }
}

/// The declaration of the variable `name` used in `call`.
fn declared_variable<'t>(name: &str, call: &'t Tree, context: &Context<'t>) -> Option<&'t VarDecl> {
    match declaration(call, &context.ancestors, name, context) {
        Some(Declared::Var(var)) => Some(var),
        _ => None,
    }
}

fn is_null(tree: &Tree) -> bool {
    matches!(tree.kind, K::Literal(LitKind::Null))
}

/// The simple name of a type of `java.lang` written by its qualified name.
fn without_java_lang(ty: &str) -> &str {
    ty.strip_prefix("java.lang.").unwrap_or(ty)
}
