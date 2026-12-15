//! A065: a method without parameters whose every `return` yields the same constant (IntelliJ SameReturnValue), such as
//! `private String defaultCurrency() { return "EUR"; }`: a constant field says the same more plainly, and a value that
//! is always the same tells the caller nothing.
//!
//! No fix. A constant is a literal other than `null` (`1` and `1L` differ, as their text does), a negated number
//! literal (`-1.0`), or a name in constant case (`DEFAULT`, `Color.RED`, `Integer.MAX_VALUE`) that is no field of the
//! enclosing type other than a `static final` one. Two returns yield the same constant if they are written alike;
//! `RED` and `Color.RED` count as different. Returning `null` is left to other rules (such as B174). Returns in
//! lambdas and in local and anonymous classes belong to those, not to the method. Statements before the return do not
//! matter: like IntelliJ, `{ log(); return true; }` is reported, as its result is still useless to the caller.
//!
//! IntelliJ looks at all methods, each together with its overriding methods. Without the class hierarchy, and to leave
//! out APIs, a method is only checked if it can neither be overridden nor be called from other packages: `private`
//! methods, and package-private methods that are `static`, or that are `final` or belong to a `final` class, a record
//! or an enum without constant bodies and whose type extends no class (a package-private method may override one of a
//! superclass in the same package without `@Override`). The catalog names `private`, `final` and `static` methods;
//! public and protected ones are left out as well, as on realistic code they were mostly deliberate API: static
//! factories returning a shared instance (`Collections.emptySet()`, `Base64.getEncoder()`) and accessors that keep
//! callers from inlining a constant whose value may change later. For the same reason, a named constant is only
//! reported in `private` methods (package-private `getInstance()` methods are accessors too). Methods with
//! `@Override`, parameters, no body (`abstract`, `native`) or return type `void`, and constructors are never checked;
//! in interfaces, anonymous classes and enum constant bodies only `private` methods are.
//!
//! Also left out are idioms that need a method: `readResolve()` and `writeReplace()` of serialization, methods with an
//! `assert` statement (checks for `assert isValid();` that return `true`), and the holder idiom, which returns the
//! field of a class the file declares (`Holder.INSTANCE`) so that the instance is only created on the first call.
//!
//! Option `ignore-annotated` (empty by default): the annotations, by qualified name, of methods to skip, such as those
//! a framework calls for a fixed value. Methods a framework calls are mostly public or override one, which the rule
//! leaves out anyway, so the list starts empty.

use crate::lint::design::has_annotation;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, LitKind, MethodDecl, Modifier, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let (Some(ret), Some(body)) = (&method.ret, &method.body) else { return };
    if matches!(&ret.kind, K::Primitive(name) if name == "void")
        || !method.params.is_empty()
        || matches!(method.name.as_str(), "readResolve" | "writeReplace")
        || has_override(method)
        || has_annotation(
            &method.mods.annotations,
            &context.options.same_return_value.ignore_annotated,
            context.ancestors[0],
        )
        || !is_checked(tree, method, context)
    {
        return;
    }
    let class = match context.parent().map(|p| &p.kind) {
        Some(K::Class(class)) => Some(&**class),
        _ => None,
    };
    let mut returns = Vec::new();
    let mut asserts = false;
    collect_returns(body, &mut returns, &mut asserts);
    let mut values = returns.iter().map(|r| r.as_deref().and_then(|e| constant(e, class, context.text)));
    let Some(Some(first)) = values.next() else { return };
    if asserts || !values.all(|v| v.as_ref() == Some(&first)) {
        return;
    }
    let text = match first {
        Constant::Literal(text) => text,
        // Other methods returning a named constant are accessors, mostly of a shared instance (`getInstance()`).
        Constant::Name(name) if method.mods.has(Modifier::Private) && !is_holder(&name, context.ancestors[0]) => name,
        Constant::Name(_) => return,
    };
    let message = format!("method always returns {text}");
    diagnostics.push(Diagnostic::new(Rule::SameReturnValue, method.name_pos, message));
}

fn has_override(method: &MethodDecl) -> bool {
    method.mods.annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => match &ty.kind {
            K::Ident(name) | K::MemberSelect { name, .. } => name == "Override",
            _ => false,
        },
        _ => false,
    })
}

/// Whether the method can neither be overridden nor be part of an API, as far as the source of the file tells.
fn is_checked(tree: &Tree, method: &MethodDecl, context: &Context) -> bool {
    let mods = &method.mods;
    if mods.has(Modifier::Private) {
        return true;
    }
    let Some(K::Class(class)) = context.parent().map(|p| &p.kind) else { return false };
    let in_final_type = match class.kind {
        ClassKind::Class => class.mods.has(Modifier::Final),
        ClassKind::Record => true,
        ClassKind::Enum => class.enum_constants.iter().all(|c| c.body.is_none()),
        ClassKind::Interface | ClassKind::Annotation => return false,
    };
    let in_members = class.members.iter().any(|m| std::ptr::eq(m, tree));
    in_members
        && !mods.has(Modifier::Public)
        && !mods.has(Modifier::Protected)
        && (mods.has(Modifier::Static) || (mods.has(Modifier::Final) || in_final_type) && class.extends.is_none())
}

/// Adds the `return` statements of the method body, without those of lambdas and nested classes, and notes whether
/// it has an `assert` statement.
fn collect_returns<'t>(tree: &'t Tree, returns: &mut Vec<&'t Option<Box<Tree>>>, asserts: &mut bool) {
    match &tree.kind {
        K::Return(expr) => returns.push(expr),
        K::Assert { .. } => *asserts = true,
        K::Lambda { .. } | K::Class(_) | K::NewClass { .. } => {}
        _ => tree.for_each_child(&mut |child| collect_returns(child, returns, asserts)),
    }
}

/// Whether the constant is a field of a class (not an enum) that the compilation unit declares, as in the holder
/// idiom, where calling the method loads the class `Holder` of `Holder.INSTANCE` and so creates the instance lazily.
fn is_holder(constant: &str, unit: &Tree) -> bool {
    let Some((qualifier, _)) = constant.rsplit_once('.') else { return false };
    fn declares(tree: &Tree, name: &str) -> bool {
        match &tree.kind {
            K::Class(class) if class.kind == ClassKind::Class && class.name == name => true,
            _ => {
                let mut found = false;
                tree.for_each_child(&mut |child| found = found || declares(child, name));
                found
            }
        }
    }
    declares(unit, qualifier.rsplit('.').next().unwrap_or(qualifier))
}

/// A constant a method returns, as written.
#[derive(PartialEq)]
enum Constant {
    /// A literal, possibly negated: `"EUR"`, `-1.5`.
    Literal(String),
    /// The name of a constant: `DEFAULT`, `Color.RED`.
    Name(String),
}

/// The constant the expression is, or `None` if it is none.
fn constant(expr: &Tree, class: Option<&ClassDecl>, text: &str) -> Option<Constant> {
    match &expr.kind {
        K::Literal(kind) => (*kind != LitKind::Null).then(|| Constant::Literal(text[expr.start..expr.end].to_string())),
        K::Unary { op, postfix: false, expr: operand } if op == "-" || op == "+" => match &operand.kind {
            K::Literal(kind) if !matches!(kind, LitKind::Null | LitKind::Boolean | LitKind::String) => {
                Some(Constant::Literal(format!("{op}{}", &text[operand.start..operand.end])))
            }
            _ => None,
        },
        K::Parens(inner) => constant(inner, class, text),
        K::Ident(name) => {
            (is_constant_name(name) && !is_variable_field(name, class)).then(|| Constant::Name(name.clone()))
        }
        K::MemberSelect { expr: qualifier, name } => {
            let qualifier = qualified_name(qualifier)?;
            is_constant_name(name).then(|| Constant::Name(format!("{qualifier}.{name}")))
        }
        _ => None,
    }
}

/// The name of a type, `a.b.C`, or `None` if the expression is something else, such as `this` or a call.
fn qualified_name(expr: &Tree) -> Option<String> {
    match &expr.kind {
        K::Ident(name) if name != "this" && name != "super" => Some(name.clone()),
        K::MemberSelect { expr, name } => Some(format!("{}.{name}", qualified_name(expr)?)),
        _ => None,
    }
}

/// Whether the name is in constant case, such as `MAX_VALUE` or `RED`.
fn is_constant_name(name: &str) -> bool {
    name.bytes().any(|b| b.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'$')
}

/// Whether the enclosing type declares a field with the name that is not `static final`, and so may change.
fn is_variable_field(name: &str, class: Option<&ClassDecl>) -> bool {
    let Some(class) = class else { return false };
    let constants = matches!(class.kind, ClassKind::Interface | ClassKind::Annotation);
    class.members.iter().any(|member| match &member.kind {
        K::Vars(vars) => vars
            .iter()
            .any(|v| v.name == name && !(constants || v.mods.has(Modifier::Static) && v.mods.has(Modifier::Final))),
        _ => false,
    })
}
