//! A008: overloaded methods that are not declared next to each other (Checkstyle OverloadMethodsDeclarationOrder).
//!
//! As in Checkstyle, a method is reported if the previous method with its name is not directly before it. Stray
//! semicolons between members count as members. The methods of annotation types and of enum constant bodies are not
//! checked. Constructors are A109.

use std::collections::HashMap;

use super::{has_semicolon, line};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let members = match &tree.kind {
        K::Class(class) if class.kind != ClassKind::Annotation => &class.members,
        K::NewClass { body: Some(body), .. } => body,
        _ => return,
    };
    // The index in `members` and the start of the last method with each name.
    let mut last: HashMap<&str, (usize, usize)> = HashMap::new();
    for (i, member) in members.iter().enumerate() {
        let K::Method(method) = &member.kind else { continue };
        if method.ret.is_none() {
            continue;
        }
        if let Some(&(previous, previous_start)) = last.get(method.name.as_str())
            && (previous + 1 != i || has_semicolon(members[previous].end..member.start, context))
        {
            let message = format!(
                "All overloaded methods should be placed next to each other. Previous overloaded method located at \
                 line {}",
                line(previous_start, context.text)
            );
            diagnostics.push(Diagnostic::new(Rule::OverloadOrder, member.start, message));
        }
        last.insert(&method.name, (i, member.start));
    }
}
