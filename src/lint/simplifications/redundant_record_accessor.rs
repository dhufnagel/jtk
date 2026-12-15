//! S188: an explicit record accessor that only returns its component (Sonar S6207, IntelliJ RedundantRecordAccessor):
//! a `public`, non-`static` method of a record without parameters, type parameters or `throws`, named like a
//! component, whose body is just `return x;` or `return this.x;` for that component. The compiler generates the same
//! accessor.
//!
//! Safe fix: remove the method with its lines, and one blank line next to it so that no double blank line or blank
//! line after the opening or before the closing brace is left. There is no fix when the method has comments in it,
//! on its lines or right above it (a Javadoc would be lost, a trailing comment would be left on its own) or
//! annotations other than `@Override` (Jackson or validation annotations, which do not always mean the same on the
//! component because of their targets); these are reported all the same.
//!
//! Narrower than the originals: methods with modifiers other than `public` and `final` (such as `synchronized`) are
//! skipped.

use crate::lint::bugs::member_removal;
use crate::lint::design::has_annotation;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, MethodDecl, Modifier, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    if class.kind != ClassKind::Record {
        return;
    }
    for member in &class.members {
        let K::Method(method) = &member.kind else { continue };
        if !class.record_components.iter().any(|c| c.name == method.name) || !is_plain_accessor(method) {
            continue;
        }
        let message = format!("Redundant accessor: the record generates the same `{}()`", method.name);
        let mut diagnostic = Diagnostic::new(Rule::RedundantRecordAccessor, member.start, message);
        if is_removable(member, method, context) {
            diagnostic = diagnostic.with_fix(vec![member_removal(member, context)]);
        }
        diagnostics.push(diagnostic);
    }
}

/// Whether the method has the form of an accessor and only returns the component of its name.
fn is_plain_accessor(method: &MethodDecl) -> bool {
    let Some(K::Block { stmts, .. }) = method.body.as_deref().map(|b| &b.kind) else { return false };
    let [statement] = stmts.as_slice() else { return false };
    let K::Return(Some(value)) = &statement.kind else { return false };
    let returns_component = match &value.kind {
        K::Ident(name) => *name == method.name,
        K::MemberSelect { expr, name } => {
            *name == method.name && matches!(&expr.kind, K::Ident(this) if this == "this")
        }
        _ => false,
    };
    returns_component
        && method.mods.has(Modifier::Public)
        && method.mods.keywords.iter().all(|(m, _)| matches!(m, Modifier::Public | Modifier::Final))
        && method.ret.is_some()
        && method.params.is_empty()
        && method.receiver.is_none()
        && method.type_params.is_empty()
        && method.throws.is_empty()
}

/// Whether removing the method loses nothing: no annotations but `@Override`, and no comments in it, on its lines or
/// on the lines above it (a trailing comment of the previous member does not count).
fn is_removable(member: &Tree, method: &MethodDecl, context: &Context) -> bool {
    let (text, tokens) = (context.text, context.tokens());
    let previous_end = tokens.previous(member.start).map_or(0, |token| token.end);
    let start = text[previous_end..member.start].find('\n').map_or(previous_end, |i| previous_end + i);
    let end = text[member.end..].find('\n').map_or(text.len(), |i| member.end + i);
    let overrides = ["java.lang.Override".to_string()];
    let unit = context.ancestors[0];
    let only_override =
        method.mods.annotations.iter().all(|a| has_annotation(std::slice::from_ref(a), &overrides, unit));
    only_override && method.return_type_annotations.is_empty() && !tokens.has_comment(start..end)
}
