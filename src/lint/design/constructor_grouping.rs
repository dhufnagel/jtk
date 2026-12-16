//! A109: constructors that are not declared next to each other (Checkstyle ConstructorsDeclarationGrouping).
//!
//! As in Checkstyle, the constructors of classes, enums and records are reported after the first member that follows
//! the first constructor. Stray semicolons between members count as members. Overloaded methods are A008.

use super::{has_semicolon, line};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    if matches!(class.kind, ClassKind::Annotation | ClassKind::Interface) {
        return;
    }
    let members = &class.members;
    let is_constructor = |m: &Tree| matches!(&m.kind, K::Method(method) if method.ret.is_none());
    let Some(first) = members.iter().position(is_constructor) else { return };
    let mut group_end = first + 1;
    while group_end < members.len()
        && is_constructor(&members[group_end])
        && !has_semicolon(members[group_end - 1].end..members[group_end].start, context)
    {
        group_end += 1;
    }
    let mut later = members[group_end..].iter().filter(|m| is_constructor(m)).peekable();
    if later.peek().is_none() {
        return;
    }
    let last_grouped = line(members[group_end - 1].start, context.text);
    for constructor in later {
        let message = format!(
            "Constructors should be grouped together. The last grouped constructor is declared at line {last_grouped}"
        );
        diagnostics.push(Diagnostic::new(Rule::ConstructorGrouping, constructor.start, message));
    }
}
