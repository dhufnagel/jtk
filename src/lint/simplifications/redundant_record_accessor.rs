//! S188: an explicit record accessor that only returns its component (Sonar S6207, IntelliJ RedundantRecordAccessor):
//! a `public`, non-`static` method of a record without parameters, type parameters or `throws`, named like a
//! component, whose body is just `return x;` or `return this.x;` for that component. The compiler generates the same
//! accessor.
//!
//! Safe fix: remove the method with its lines, and one blank line next to it so that no double blank line or blank
//! line before the closing brace is left. There is no fix when the method has comments in or right before it (a
//! Javadoc would be lost) or annotations other than `@Override` (Jackson or validation annotations, which do not
//! always mean the same on the component because of their targets); these are reported all the same.
//!
//! Narrower than the originals: methods with modifiers other than `public` and `final` (such as `synchronized`) are
//! skipped.

use std::ops::Range;

use crate::lint::design::has_annotation;
use crate::lint::tree::{Context, span_removal_range};
use crate::lint::{Diagnostic, Edit, Rule};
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
            diagnostic =
                diagnostic.with_fix(vec![Edit::new(removal_range(member.start..member.end, context.text), "")]);
        }
        diagnostics.push(diagnostic);
    }
}

/// Whether the method has the form of an accessor and only returns the component of its name.
fn is_plain_accessor(method: &MethodDecl) -> bool {
    let allowed = |m: &Modifier| matches!(m, Modifier::Public | Modifier::Final);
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
        && method.mods.keywords.iter().all(|(m, _)| allowed(m))
        && method.ret.is_some()
        && method.params.is_empty()
        && method.receiver.is_none()
        && method.type_params.is_empty()
        && method.throws.is_empty()
}

/// Whether removing the method loses nothing: no comments and no annotations but `@Override`.
fn is_removable(member: &Tree, method: &MethodDecl, context: &Context) -> bool {
    let tokens = context.tokens();
    let before = tokens.previous(member.start).map_or(0, |token| token.end);
    let unit = context.ancestors[0];
    let only_override =
        method.mods.annotations.iter().all(|annotation| {
            has_annotation(std::slice::from_ref(annotation), &["java.lang.Override".to_string()], unit)
        });
    only_override && method.return_type_annotations.is_empty() && !tokens.has_comment(before..member.end)
}

/// The range that removes the method's lines, with the blank line before it if a blank line or the closing brace
/// follows, or with the blank line after it if the opening brace precedes it.
fn removal_range(span: Range<usize>, text: &str) -> Range<usize> {
    let range = span_removal_range(span, text);
    if !text[..range.start].ends_with('\n') || !text[range.end.saturating_sub(1)..].starts_with('\n') {
        return range;
    }
    let previous_start = text[..range.start - 1].rfind('\n').map_or(0, |i| i + 1);
    let previous = text[previous_start..range.start].trim();
    let next_end = text[range.end..].find('\n').map_or(text.len(), |i| range.end + i + 1);
    let next = text[range.end..next_end].trim();
    if previous.is_empty() && (next.is_empty() || next.starts_with('}')) {
        previous_start..range.end
    } else if previous.ends_with('{') && next.is_empty() {
        range.start..next_end
    } else {
        range
    }
}
