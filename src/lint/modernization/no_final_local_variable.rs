//! M063: `final` on a local variable, the opposite of M015 (asked for in GitHub issue #11, for style guides that find
//! `final` on effectively final variables noise). Also on the variables of basic and enhanced `for` loops, resources
//! of `try`-with-resources and pattern variables (`o instanceof final String s`), and on variables without a value or
//! assigned later, which M015 leaves alone. A declaration of several variables is reported once.
//!
//! The fix removes the keyword and keeps annotations, other modifiers and comments; `final var` becomes `var`. It is
//! safe, except for a variable that may be a constant (of a primitive type or `String`, with a value of literals,
//! names and operators) whose name a `case` label or an annotation value in its scope mentions: without `final` these
//! would not compile. Code that relies on such a variable in a constant condition (`while (t)` without a `return`
//! after it) may not compile either; that is too rare to make every fix unsafe. M063 is never selected together with
//! M015 (see "Conflicting rules" in the README).

use crate::lint::tree::{Context, for_each_descendant};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree, VarDecl};

use super::shared_b::{final_keywords, may_be_constant};
use crate::lint::tree::modifier_removal;

pub fn check<'t>(tree: &'t Tree, context: &Context<'t>, diagnostics: &mut Vec<Diagnostic>) {
    let vars: &[VarDecl] = match &tree.kind {
        // Fields of classes, anonymous classes and compact source files.
        K::Vars(_)
            if matches!(
                context.parent().map(|p| &p.kind),
                Some(K::Class(_) | K::NewClass { .. } | K::CompilationUnit { .. })
            ) =>
        {
            return;
        }
        K::Vars(vars) => vars,
        K::ForEach { var, .. } | K::BindingPattern { var } | K::Var(var) => std::slice::from_ref(&**var),
        _ => return,
    };
    let Some(first) = vars.first() else { return };
    let names: Vec<String> = vars.iter().map(|v| format!("'{}'", v.name)).collect();
    let message = match names.as_slice() {
        [name] => format!("Variable {name} should not be final"),
        _ => format!("Variables {} should not be final", names.join(", ")),
    };
    // The variables are visible in the parent: a block, a `for` loop or a `try` statement.
    let needs_constant = context.parent().is_some_and(|scope| {
        vars.iter().any(|v| may_be_constant(v, context.ancestors[0]) && is_used_as_constant(scope, &v.name))
    });
    for keyword in final_keywords(&first.mods) {
        let fix = vec![modifier_removal(keyword.clone(), context.text)];
        let diagnostic = Diagnostic::new(Rule::NoFinalLocalVariable, keyword.start, message.clone());
        diagnostics.push(if needs_constant { diagnostic.with_unsafe_fix(fix) } else { diagnostic.with_fix(fix) });
    }
}

/// Whether a `case` label or an annotation value below `scope` mentions the name, which then may need to be a
/// constant.
fn is_used_as_constant(scope: &Tree, name: &str) -> bool {
    let mut found = false;
    for_each_descendant(scope, &mut |tree, _| {
        found |= match &tree.kind {
            K::Switch { cases, .. } | K::SwitchExpr { cases, .. } => {
                cases.iter().flat_map(|c| &c.labels).any(|label| mentions(label, name))
            }
            K::Annotation { args, .. } => args.iter().any(|arg| mentions(arg, name)),
            _ => false,
        };
        !found
    });
    found
}

/// Whether the tree is or contains the identifier.
fn mentions(tree: &Tree, name: &str) -> bool {
    let mut found = matches!(&tree.kind, K::Ident(n) if n == name);
    for_each_descendant(tree, &mut |child, _| {
        found |= matches!(&child.kind, K::Ident(n) if n == name);
        !found
    });
    found
}
