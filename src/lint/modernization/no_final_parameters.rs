//! M062: `final` on a method, constructor, lambda or `catch` parameter, the opposite of M011 (asked for in GitHub issue
//! #11, for style guides that find `final` on effectively final variables noise). Parameters of methods without a body
//! are reported too (S008 also calls their `final` redundant); record components cannot be `final`.
//!
//! The safe fix removes the keyword and keeps annotations, other modifiers and comments. M062 is never selected
//! together with M011 (see "Conflicting rules" in the README).

use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree, VarDecl};

use super::shared_b::final_keywords;
use crate::lint::tree::modifier_removal;

pub fn check<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    let parameters: Vec<&VarDecl> = match &tree.kind {
        K::Method(method) => method.params.iter().collect(),
        K::Lambda { params, .. } => params.iter().collect(),
        K::Try { catches, .. } => catches.iter().map(|c| &c.param).collect(),
        _ => return,
    };
    for parameter in parameters {
        for keyword in final_keywords(&parameter.mods) {
            let message = format!("Parameter '{}' should not be final", parameter.name);
            let fix = modifier_removal(keyword.clone(), context.text);
            diagnostics.push(Diagnostic::new(Rule::NoFinalParameters, keyword.start, message).with_fix(vec![fix]));
        }
    }
}
