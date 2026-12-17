//! M036: `Collections` helpers instead of `List.of`, `Set.of` and `Map.of` (Modernizer, IntelliJ
//! Java9CollectionFactory): since Java 9, the factories create unmodifiable collections directly. In the default set,
//! as GitHub issue #40 asks.
//!
//! Reported, on `Collections` that is `java.util.Collections` by its qualified name or through the imports:
//! - `Collections.emptyList()`, `emptySet()` and `emptyMap()`, instead of `List.of()`, `Set.of()` and `Map.of()`;
//! - `Collections.singletonList(x)`, `singleton(x)` and `singletonMap(k, v)`, instead of `List.of(x)`, `Set.of(x)`
//!   and `Map.of(k, v)`;
//! - `Collections.unmodifiableList(Arrays.asList(a, b))` and `unmodifiableList(new ArrayList<>(Arrays.asList(a, b)))`
//!   instead of `List.of(a, b)`, and `unmodifiableSet(new HashSet<>(Arrays.asList(a, b)))` instead of
//!   `Set.of(a, b)`. `Arrays` must be `java.util.Arrays`, the copy a plain `java.util.ArrayList` or
//!   `java.util.HashSet` (other sets keep an order or sort). Like `Arrays.asList(array)`, `List.of(array)` lists the
//!   elements of an object array and takes a primitive array as its one element.
//!
//! Not reported: calls with a literal `null` element, which the factories reject; statically imported helpers;
//! `Collections.EMPTY_LIST` and the like (raw constants, M035); helpers without a factory (`emptySortedSet()`,
//! `unmodifiableCollection(...)`, ...); `Arrays.asList(...)` alone, a fixed-size but modifiable view.
//!
//! Unsafe fix: `List.of(...)`, `Set.of(...)` or `Map.of(...)` with the elements as written, and the type arguments of
//! the call (`Collections.<String>emptyList()` → `List.<String>of()`), else those of the copy (`new HashSet<String>`)
//! or of `Arrays.<T>asList`, so that the type of the result stays the same. Unsafe even for `emptyList()` and for
//! non-null elements: the collections of the factories throw a `NullPointerException` on `contains(null)`,
//! `indexOf(null)`, `containsKey(null)` and the like, where those of `Collections` return false or -1, and they
//! reject null elements that variables may hold at run time. This deviates from issue #40, which calls the fix safe
//! for non-null literals and `new` expressions: their collections still differ on `contains(null)`. `Set.of` throws
//! on duplicate elements: there is no fix if two elements are written alike, and duplicate values of different
//! expressions are another reason why the fix is unsafe, as is the iteration order of `Set.of`, which changes from
//! run to run, unlike that of a `HashSet`. No fix for `singletonList(x)` and `singleton(x)` if `x` is an array (an
//! array creation, a cast to an array type or a variable declared with an array type): `List.of(array)` lists the
//! elements of the array instead of the array itself; other expressions of an array type are left to the review of
//! the unsafe fix. Also no fix with comments in the replaced code outside the elements. `List`, `Set` and `Map` are
//! written by their simple name if it refers to them, else imported like S189 imports `Stream`, or written qualified
//! where the simple name may refer to another type (`java.awt.List`). Imports of `Collections`, `Arrays`, `ArrayList` or
//! `HashSet` that become unused are left to the formatter, which removes unused imports.
//!
//! B174 (`return null` instead of an empty collection) also writes `List.of()` and the like; it reports `null`, not the
//! helpers, so the rules do not overlap.

use crate::lint::class_reference::class_name;
use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{names_type, simple_name};
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, LitKind, Tree};
use std::ops::Range;

const COLLECTIONS: &str = "java.util.Collections";
const ARRAYS: &str = "java.util.Arrays";

/// The helpers of `Collections` with their number of arguments and the factory class whose `of` replaces them.
const HELPERS: &[(&str, usize, &str)] = &[
    ("emptyList", 0, "java.util.List"),
    ("emptySet", 0, "java.util.Set"),
    ("emptyMap", 0, "java.util.Map"),
    ("singletonList", 1, "java.util.List"),
    ("singleton", 1, "java.util.Set"),
    ("singletonMap", 2, "java.util.Map"),
];

/// The unmodifiable wrappers of `Collections` with the class whose copy of `Arrays.asList(...)` they may wrap (the
/// list itself may also be wrapped if it is a `List`) and the factory class whose `of` replaces them.
const WRAPPERS: &[(&str, &str, &str)] = &[
    ("unmodifiableList", "java.util.ArrayList", "java.util.List"),
    ("unmodifiableSet", "java.util.HashSet", "java.util.Set"),
];

/// A call to replace by `of` of a factory class.
struct Replaced<'t> {
    message: String,
    /// The qualified name of the factory class.
    factory: &'static str,
    /// The type arguments of `of`, if any.
    type_args: &'t [Tree],
    /// The elements passed on to `of`.
    elements: &'t [Tree],
    /// Where the elements are written: their range, or an empty range in the parentheses if there are none.
    elements_range: Range<usize>,
    fixable: bool,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return };
    let K::MemberSelect { expr: qualifier, name } = &select.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    let replaced = helper(tree, name, type_args, args, context).or_else(|| wrapper(name, type_args, args, context));
    let Some(replaced) = replaced else { return };
    let has_null = replaced.elements.iter().any(|e| matches!(strip_parens(e).kind, K::Literal(LitKind::Null)));
    if has_null || !names_type(qualifier, COLLECTIONS, unit) {
        return;
    }
    let diagnostic = Diagnostic::new(Rule::CollectionFactory, tree.start, replaced.message);
    let range = replaced.elements_range;
    let tokens = context.tokens();
    if !replaced.fixable || tokens.has_comment(tree.start..range.start) || tokens.has_comment(range.end..tree.end) {
        diagnostics.push(diagnostic);
        return;
    }
    let mut edits = Vec::new();
    let class = class_name(unit, replaced.factory, context, &mut edits);
    let witness = type_witness(replaced.type_args, context);
    edits.push(Edit::new(tree.start..tree.end, format!("{class}.{witness}of({})", &context.text[range])));
    diagnostics.push(diagnostic.with_unsafe_fix(edits));
}

/// `Collections.emptyList()`, `Collections.singletonList(x)` and the like.
fn helper<'t>(
    call: &Tree,
    name: &str,
    type_args: &'t [Tree],
    args: &'t [Tree],
    context: &Context,
) -> Option<Replaced<'t>> {
    let (_, _, factory) = HELPERS.iter().find(|(helper, count, _)| *helper == name && *count == args.len())?;
    let dots = if args.is_empty() { "" } else { "..." };
    Some(Replaced {
        message: format!("Collections.{name}({dots}) instead of {}.of({dots})", simple_name(factory)),
        factory,
        type_args,
        elements: args,
        elements_range: elements_range(args, call),
        // `Map.of(k, v)` has no variable arity.
        fixable: !matches!(args, [single] if is_array(single, call, context)),
    })
}

/// `Collections.unmodifiableList(Arrays.asList(...))`, `Collections.unmodifiableSet(new HashSet<>(Arrays.asList(...)))`
/// and the like.
fn wrapper<'t>(name: &str, type_args: &'t [Tree], args: &'t [Tree], context: &Context<'t>) -> Option<Replaced<'t>> {
    let (_, copy, factory) = WRAPPERS.iter().find(|(wrapper, _, _)| *wrapper == name)?;
    let [wrapped] = args else { return None };
    let unit = context.ancestors.first()?;
    let (copy_type_args, list) = match &wrapped.kind {
        K::NewClass { outer: None, type_args: none, ident, args: copied, body: None } if none.is_empty() => {
            let [list] = copied.as_slice() else { return None };
            if !names_type(ident, copy, unit) {
                return None;
            }
            let type_args = match &ident.kind {
                K::Parameterized { args, .. } => args.as_slice(),
                _ => &[],
            };
            (Some(type_args), list)
        }
        _ if *factory == "java.util.List" => (None, wrapped),
        _ => return None,
    };
    let K::MethodInvocation { select, type_args: list_type_args, args: elements } = &list.kind else { return None };
    let K::MemberSelect { expr: arrays, name: as_list } = &select.kind else { return None };
    if as_list != "asList" || !names_type(arrays, ARRAYS, unit) {
        return None;
    }
    let copied = match copy_type_args {
        Some(_) => format!("new {}<>(Arrays.asList(...))", simple_name(copy)),
        None => "Arrays.asList(...)".to_string(),
    };
    let type_args = [type_args, copy_type_args.unwrap_or_default(), list_type_args]
        .into_iter()
        .find(|args| !args.is_empty())
        .unwrap_or_default();
    let is_set = *factory == "java.util.Set";
    Some(Replaced {
        message: format!("Collections.{name}({copied}) instead of {}.of(...)", simple_name(factory)),
        factory,
        type_args,
        elements,
        elements_range: elements_range(elements, list),
        fixable: !is_set || !has_duplicates(elements, context),
    })
}

/// Whether the expression is or may well be an array: an array creation, a cast to an array type, or a variable
/// declared with an array type. `List.of(array)` and `Set.of(array)` take its elements, where `singletonList(array)`
/// and `singleton(array)` take the array as their one element.
fn is_array(expression: &Tree, call: &Tree, context: &Context) -> bool {
    match &strip_parens(expression).kind {
        K::NewArray { .. } => true,
        K::Cast { ty, .. } => matches!(ty.kind, K::ArrayType { .. }),
        K::Ident(name) => match declaration(call, &context.ancestors, name, context) {
            Some(Declared::Var(var)) => var.ty.as_deref().is_some_and(|ty| matches!(ty.kind, K::ArrayType { .. })),
            _ => false,
        },
        _ => false,
    }
}

/// Whether two elements are written alike, which `Set.of` rejects if they are equal.
fn has_duplicates(elements: &[Tree], context: &Context) -> bool {
    let written: Vec<&str> = elements.iter().map(|e| context.source(e)).collect();
    written.iter().enumerate().any(|(i, element)| written[..i].contains(element))
}

/// The range of the arguments of a call, or the empty range before its closing parenthesis if there are none.
fn elements_range(args: &[Tree], call: &Tree) -> Range<usize> {
    match (args.first(), args.last()) {
        (Some(first), Some(last)) => first.start..last.end,
        _ => call.end - 1..call.end - 1,
    }
}

/// The type arguments as written, in angle brackets, or nothing.
fn type_witness(type_args: &[Tree], context: &Context) -> String {
    match (type_args.first(), type_args.last()) {
        (Some(first), Some(last)) => format!("<{}>", &context.text[first.start..last.end]),
        _ => String::new(),
    }
}
