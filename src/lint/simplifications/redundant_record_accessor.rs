//! S188: an explicit record accessor that only returns its component (Sonar S6207, IntelliJ RedundantRecordAccessor):
//! a `public`, non-`static` method of a record without parameters, type parameters or `throws`, named like a
//! component, whose body is just `return x;` or `return this.x;` (also in parentheses) for that component. The
//! compiler generates the same accessor.
//!
//! Safe fix: remove the method with its lines, and one blank line next to it so that no double blank line or blank
//! line after the opening or before the closing brace is left. There is no fix when the method has comments in it,
//! on its lines or right above it (a Javadoc would be lost, a trailing comment would be left on its own) or
//! annotations other than `@Override` (Jackson or validation annotations, which do not always mean the same on the
//! component because of their targets); these are reported all the same.
//!
//! Narrower than the originals: methods with modifiers other than `public` and `final` (such as `synchronized`) are
//! skipped.

use super::shared_batch3::{refers_to, without_whitespace};
use crate::lint::tree::{Context, member_comment_range, member_removal, strip_parens};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, MethodDecl, Modifier, Tree};

const OVERRIDE: &str = "java.lang.Override";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    if class.kind != ClassKind::Record {
        return;
    }
    let methods = class.members.iter().filter_map(|member| match &member.kind {
        K::Method(method) => Some((member, method)),
        _ => None,
    });
    let is_component = |method: &MethodDecl| class.record_components.iter().any(|c| c.name == method.name);
    for (member, method) in methods.filter(|(_, method)| is_component(method) && is_plain_accessor(method)) {
        let message = format!("Redundant accessor: the record generates the same `{}()`", method.name);
        let diagnostic = Diagnostic::new(Rule::RedundantRecordAccessor, member.start, message);
        diagnostics.push(if is_removable(member, method, context) {
            diagnostic.with_fix(vec![member_removal(member, context)])
        } else {
            diagnostic
        });
    }
}

/// Whether the method has the form of an accessor and only returns the component of its name.
fn is_plain_accessor(method: &MethodDecl) -> bool {
    has_accessor_signature(method) && returns_own_component(method)
}

/// Whether the method is `public` (and at most `final`), not generic, and returns a value without parameters or
/// `throws`, like a generated accessor.
fn has_accessor_signature(method: &MethodDecl) -> bool {
    let only_public_or_final =
        method.mods.keywords.iter().all(|(m, _)| matches!(m, Modifier::Public | Modifier::Final));
    method.mods.has(Modifier::Public)
        && only_public_or_final
        && method.ret.is_some()
        && method.params.is_empty()
        && method.receiver.is_none()
        && method.type_params.is_empty()
        && method.throws.is_empty()
}

/// Whether the method's body is only `return x;` or `return this.x;` (in parentheses or not) for the component `x`
/// of its name.
fn returns_own_component(method: &MethodDecl) -> bool {
    let Some(K::Block { stmts, .. }) = method.body.as_deref().map(|b| &b.kind) else { return false };
    let [statement] = stmts.as_slice() else { return false };
    let K::Return(Some(value)) = &statement.kind else { return false };
    match &strip_parens(value).kind {
        K::Ident(name) => *name == method.name,
        K::MemberSelect { expr, name } => {
            *name == method.name && matches!(&expr.kind, K::Ident(this) if this == "this")
        }
        _ => false,
    }
}

/// Whether removing the method loses nothing: no annotations but `@Override`, and no comments in it, on its lines or
/// on the lines above it (a trailing comment of the previous member does not count).
fn is_removable(member: &Tree, method: &MethodDecl, context: &Context) -> bool {
    let is_override = |a: &Tree| match &a.kind {
        K::Annotation { ty, .. } => {
            refers_to(&without_whitespace(context.source(ty)), OVERRIDE, &context.ancestors, context)
        }
        _ => false,
    };
    let only_override = method.mods.annotations.iter().all(is_override);
    let has_comment = context.tokens().has_comment(member_comment_range(member, context));
    only_override && method.return_type_annotations.is_empty() && !has_comment
}
