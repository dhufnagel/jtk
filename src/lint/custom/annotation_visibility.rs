//! X008: an annotated declaration whose visibility the annotation does not allow (GitHub issue #26), for annotations
//! that only work with a given visibility, such as interceptor bindings on package-private methods, or that must not
//! be public, such as `@VisibleForTesting`.
//!
//! The option `rules` lists entries `{ annotation, visibility, message }`; every entry whose annotation a declaration
//! has and whose visibilities do not include the declaration's is reported at its name:
//! - `annotation`: a simple name, which matches every annotation of that simple name, written simply or qualified
//!   (`VisibleForTesting` matches `@com.google.common.annotations.VisibleForTesting`), or a qualified name, which
//!   matches the qualified annotation and its simple name unless a single-type import names another type so.
//! - `visibility`: the access levels allowed, `public`, `protected`, `package-private` or `private`, one as a string
//!   or several as a list. Forbidden visibilities are written as the list of the others: "must not be public" is
//!   `["protected", "package-private", "private"]`; a separate `forbid` form would say the same less directly.
//! - `message`: why, shown after the required visibility, as in `Method 'a' is annotated with @VisibleForInterception
//!   and must be package-private, not public: interceptors call it`.
//!
//! Checked are types (also nested, local and annotation types), methods, constructors and fields (one report for all
//! variables of a declaration), not enum constants, record components, parameters or local variables. Their access is
//! Java's: members of interfaces and annotation types without modifier are public, constructors of enums private,
//! other declarations without modifier, also members of anonymous and local classes, package-private.
//!
//! Unsafe fix, as code elsewhere may use the declaration with its old visibility, when the entry allows exactly one
//! visibility: replace the access modifier, remove it for package-private, or write it before the other modifiers
//! (after the annotations); annotations and comments stay where they are. No fix where Java does not allow the change:
//! members of interfaces and annotation types, enum constructors, local classes, top-level types made protected or
//! private or made public in a file of another name, abstract methods made private, methods with `@Override` (their
//! visibility depends on the supertype), record accessors (always public) and canonical record constructors (as
//! visible as the record). Without `rules` entries, the rule reports nothing; it is not in the default set.

use std::ops::Range;

use crate::lint::names::{has_override, refers_to_simple_or_qualified};
use crate::lint::naming::{access_modifier, is_field, is_interface_member};
use crate::lint::options::{AccessModifier, VisibilityRule};
use crate::lint::tree::{Context, modifier_removal};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, MethodDecl, Modifier, Mods, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let (declaration, mods) = match &tree.kind {
        K::Method(method) if method.ret.is_none() => {
            (Declaration::of("Constructor", &method.name, method.name_pos), &method.mods)
        }
        K::Method(method) => (Declaration::of("Method", &method.name, method.name_pos), &method.mods),
        K::Class(class) => (Declaration::of("Type", &class.name, class.name_pos), &class.mods),
        // The variables of one declaration share its modifiers: one report for all.
        K::Vars(vars) if is_field(context) => match vars.first() {
            Some(var) => (Declaration::of("Field", &var.name, var.name_pos), &var.mods),
            None => return,
        },
        _ => return,
    };
    let access = effective_access(tree, mods, context);
    let unit = context.ancestors[0];
    for rule in &context.options.annotation_visibility.rules {
        if !rule.visibility.contains(&access) && has_annotation_named(&mods.annotations, &rule.annotation, unit) {
            let message = message(&declaration, rule, access);
            let diagnostic = Diagnostic::new(Rule::AnnotationVisibility, declaration.offset, message);
            diagnostics.push(match access_fix(tree, mods, rule, context) {
                Some(fix) => diagnostic.with_unsafe_fix(fix),
                None => diagnostic,
            });
        }
    }
}

/// What a message names of the checked declaration, and where it is reported.
struct Declaration<'t> {
    kind: &'static str,
    name: &'t str,
    offset: usize,
}

impl<'t> Declaration<'t> {
    fn of(kind: &'static str, name: &'t str, offset: usize) -> Self {
        Declaration { kind, name, offset }
    }
}

/// The access of the declaration as Java determines it: members of interfaces and annotation types without modifier
/// are public, constructors of enums private.
fn effective_access(tree: &Tree, mods: &Mods, context: &Context) -> AccessModifier {
    let access = access_modifier(mods, context);
    if access == AccessModifier::PackagePrivate && is_enum_constructor(tree, context) {
        AccessModifier::Private
    } else {
        access
    }
}

fn is_enum_constructor(tree: &Tree, context: &Context) -> bool {
    matches!(&tree.kind, K::Method(method) if method.ret.is_none())
        && matches!(context.parent().map(|p| &p.kind), Some(K::Class(c)) if c.kind == ClassKind::Enum)
}

/// The edits that give the declaration the one visibility the rule allows, if Java lets it have that visibility.
fn access_fix(tree: &Tree, mods: &Mods, rule: &VisibilityRule, context: &Context) -> Option<Vec<Edit>> {
    let [target] = rule.visibility[..] else { return None };
    if !can_have(tree, mods, target, context) {
        return None;
    }
    let edit = match (access_keyword(mods), target) {
        (Some(keyword), AccessModifier::PackagePrivate) => modifier_removal(keyword, context.text),
        (Some(keyword), _) => Edit::new(keyword, target.label()),
        (None, _) => {
            let before = match mods.keywords.first() {
                Some((_, first)) => first.start,
                None => {
                    let after_annotations = mods.annotations.last().map_or(mods.start, |a| a.end);
                    context.tokens().next(after_annotations)?.start
                }
            };
            Edit::new(before..before, format!("{} ", target.label()))
        }
    };
    Some(vec![edit])
}

/// Whether Java allows the declaration the visibility `target` once its access modifier changes: not for members of
/// interfaces and annotation types (whose access only `private` methods with a body could change), local classes,
/// enum constructors, top-level types other than public or package-private ones or made public in a file of another
/// name, private abstract methods, methods with `@Override` (which may not reduce the visibility they inherit), record
/// accessors and canonical record constructors.
fn can_have(tree: &Tree, mods: &Mods, target: AccessModifier, context: &Context) -> bool {
    if is_interface_member(context) || is_enum_constructor(tree, context) {
        return false;
    }
    match (&tree.kind, context.parent().map(|p| &p.kind)) {
        (K::Class(class), Some(K::CompilationUnit { .. })) => match target {
            AccessModifier::Public => {
                context.path.and_then(|path| path.file_stem()).is_none_or(|stem| stem == class.name.as_str())
            }
            AccessModifier::PackagePrivate => true,
            _ => false,
        },
        (K::Method(method), Some(K::Class(class))) if class.kind == ClassKind::Record => {
            !is_record_accessor(method, class)
                && !is_canonical_constructor(method, class, context)
                && can_change_method(method, mods, target)
        }
        (K::Method(method), Some(K::Class(_) | K::NewClass { .. })) => can_change_method(method, mods, target),
        (_, Some(K::Class(_) | K::NewClass { .. })) => true,
        _ => false,
    }
}

fn can_change_method(method: &MethodDecl, mods: &Mods, target: AccessModifier) -> bool {
    !method.compact_ctor && !has_override(mods) && !(target == AccessModifier::Private && mods.has(Modifier::Abstract))
}

/// Whether the method is the accessor of a record component: no parameters, the component's name.
fn is_record_accessor(method: &MethodDecl, record: &ClassDecl) -> bool {
    method.ret.is_some() && method.params.is_empty() && record.record_components.iter().any(|c| c.name == method.name)
}

/// Whether the constructor is the canonical one of the record: compact, or with the component types, as written.
fn is_canonical_constructor(method: &MethodDecl, record: &ClassDecl, context: &Context) -> bool {
    let type_text = |ty: Option<&Tree>| ty.map(|ty| context.source(ty));
    method.ret.is_none()
        && (method.compact_ctor
            || method.params.len() == record.record_components.len()
                && method
                    .params
                    .iter()
                    .zip(&record.record_components)
                    .all(|(param, component)| type_text(param.ty.as_deref()) == type_text(component.ty.as_deref())))
}

/// The range of the access modifier keyword, if any.
fn access_keyword(mods: &Mods) -> Option<Range<usize>> {
    let access = [Modifier::Public, Modifier::Protected, Modifier::Private];
    mods.keywords.iter().find(|(modifier, _)| access.contains(modifier)).map(|(_, range)| range.clone())
}

fn message(declaration: &Declaration, rule: &VisibilityRule, access: AccessModifier) -> String {
    let Declaration { kind, name, .. } = declaration;
    let allowed = alternatives(&rule.visibility);
    let mut message =
        format!("{kind} '{name}' is annotated with @{} and must be {allowed}, not {}", rule.annotation, access.label());
    if let Some(reason) = &rule.message {
        message.push_str(": ");
        message.push_str(reason);
    }
    message
}

/// The access levels as in "public, protected or package-private".
fn alternatives(levels: &[AccessModifier]) -> String {
    let labels: Vec<&str> = levels.iter().map(|level| level.label()).collect();
    match labels.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Whether one of the annotations is the one configured by simple or qualified name.
fn has_annotation_named(annotations: &[Tree], configured: &str, unit: &Tree) -> bool {
    annotations
        .iter()
        .any(|a| matches!(&a.kind, K::Annotation { ty, .. } if refers_to_simple_or_qualified(ty, &[configured], unit)))
}
