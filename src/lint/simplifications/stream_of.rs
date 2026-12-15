//! S189: `Arrays.stream(new T[] {a, b})` or `Arrays.asList(a, b).stream()` instead of `Stream.of(a, b)` (GitHub issue
//! #55): the array or list is created only to stream the listed elements, which `Stream.of` does directly.
//!
//! Reported: `Arrays.stream` with a single argument that creates an array with at least one listed element, and
//! `stream()` on `Arrays.asList` with at least one argument. `Arrays.stream(array, from, to)`, arrays without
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
//! known to have the type `T`. No fix either for `Byte`, `Short` and `Character` arrays whose elements are not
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

use crate::lint::logging::shared::{Declared, class_name, declaration, names_type};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};

use super::shared_batch3::without_whitespace;

const ARRAYS: &str = "java.util.Arrays";

/// A stream created from listed elements.
struct Listed<'t> {
    message: String,
    /// The qualified name of the stream class whose `of` takes the elements.
    stream: &'static str,
    /// The type argument `of` needs, if any.
    type_arg: Option<String>,
    elements: &'t [Tree],
    fixable: bool,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return };
    let K::MemberSelect { expr, name } = &select.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    if name != "stream" || !type_args.is_empty() {
        return;
    }
    let listed = match args.as_slice() {
        [array] if names_type(expr, ARRAYS, unit) => from_array(array, tree, context),
        [] => from_list(expr, unit, context),
        _ => None,
    };
    let Some(listed) = listed else { return };
    // Both kinds of calls are reported only with elements.
    let (Some(first), Some(last)) = (listed.elements.first(), listed.elements.last()) else { return };
    let diagnostic = Diagnostic::new(Rule::StreamOf, tree.start, listed.message);
    let tokens = context.tokens();
    if !listed.fixable || tokens.has_comment(tree.start..first.start) || tokens.has_comment(last.end..tree.end) {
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

/// `Arrays.stream(new T[] {...})`, with the array creation `array`.
fn from_array<'t>(array: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<Listed<'t>> {
    let K::NewArray { elem: Some(elem), dims, dim_annotations, init: Some(elements) } = &array.kind else {
        return None;
    };
    if !dims.is_empty() || elements.is_empty() {
        return None;
    }
    let nested = elements.iter().any(|e| matches!(e.kind, K::NewArray { elem: None, .. }));
    let annotated = dim_annotations.iter().any(|a| !a.is_empty());
    if let ([_], K::Primitive(primitive)) = (dim_annotations.as_slice(), &elem.kind) {
        let stream = match primitive.as_str() {
            "int" => "java.util.stream.IntStream",
            "long" => "java.util.stream.LongStream",
            "double" => "java.util.stream.DoubleStream",
            _ => return None,
        };
        let simple = stream.rsplit('.').next().unwrap_or(stream);
        let message = format!("Arrays.stream(new {primitive}[] {{...}}) instead of {simple}.of(...)");
        return Some(Listed { message, stream, type_arg: None, elements, fixable: !annotated });
    }
    // One entry per pair of brackets: the array's component type has one pair less.
    let dimensions = dim_annotations.len();
    let component = format!("{}{}", without_whitespace(context.source(elem)), "[]".repeat(dimensions - 1));
    let typed = elements.iter().all(|e| has_type(e, &component, call, context));
    let simple = component.strip_prefix("java.lang.").unwrap_or(&component);
    // Constants such as `1` in `new Short[] {1}` are narrowed in the array initializer, but not as arguments.
    let narrowed = matches!(simple, "Byte" | "Short" | "Character") && !typed;
    let fixable = !nested
        && !annotated
        && !narrowed
        && match elements.as_slice() {
            [single] if matches!(single.kind, K::Literal(LitKind::Null)) => false,
            // `Stream.of(x)` streams the elements of an array `x`, also where `x` is declared as `T`.
            [_] if component.ends_with("[]") => false,
            [_] => typed || !may_be_array(&component),
            _ => true,
        };
    Some(Listed {
        message: "Arrays.stream(new T[] {...}) instead of Stream.of(...)".to_string(),
        stream: "java.util.stream.Stream",
        type_arg: (!typed).then_some(component),
        elements,
        fixable,
    })
}

/// `Arrays.asList(...).stream()`, with the receiver `list` of `stream()`.
fn from_list<'t>(list: &'t Tree, unit: &Tree, context: &Context<'t>) -> Option<Listed<'t>> {
    let K::MethodInvocation { select, type_args, args: elements } = &list.kind else { return None };
    let K::MemberSelect { expr: arrays, name } = &select.kind else { return None };
    if name != "asList" || elements.is_empty() || !names_type(arrays, ARRAYS, unit) {
        return None;
    }
    let single_null = matches!(elements.as_slice(), [e] if matches!(e.kind, K::Literal(LitKind::Null)));
    Some(Listed {
        message: "Arrays.asList(...).stream() instead of Stream.of(...)".to_string(),
        stream: "java.util.stream.Stream",
        type_arg: type_args.first().map(|t| context.source(t).to_string()),
        elements,
        fixable: !single_null,
    })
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
    let simple = ty.strip_prefix("java.lang.").unwrap_or(ty);
    match &element.kind {
        K::Literal(kind) => LITERAL_TYPES.iter().any(|(name, k)| *name == simple && k == kind),
        K::NewClass { outer: None, type_args, ident, body: None, .. } => {
            let created = without_whitespace(context.source(ident));
            type_args.is_empty() && !created.ends_with("<>") && created == ty
        }
        K::Ident(name) => match declaration(call, &context.ancestors, name, context) {
            Some(Declared::Var(var)) => var.ty.as_deref().is_some_and(|t| without_whitespace(context.source(t)) == ty),
            _ => false,
        },
        _ => false,
    }
}

/// Whether a value of the non-array type `ty` may be an array, which `Stream.<T>of` would stream the elements of.
fn may_be_array(ty: &str) -> bool {
    let simple = ty.rsplit('.').next().unwrap_or(ty);
    matches!(simple, "Object" | "Serializable" | "Cloneable")
}
