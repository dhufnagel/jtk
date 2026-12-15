//! A065: a method without parameters whose every `return` yields the same constant (IntelliJ SameReturnValue), such as
//! `private String defaultCurrency() { return "EUR"; }`: a constant field says the same more plainly, and a value that
//! is always the same tells the caller nothing.
//!
//! No fix. A constant is a literal other than `null` (`1` and `1L` differ, as their text does), a number or character
//! literal with a sign (`-1.0`, `+1`), or a name in constant case (`DEFAULT`, `Color.RED`, `Integer.MAX_VALUE`). A
//! simple name is no constant if it is a local variable or a field of an enclosing type that is not `static final`;
//! qualified names, such as fields of other types, are taken by their case alone. Without type information, a simple
//! name that is no field of an enclosing type, such as an inherited `protected static int STATE`, is taken by its case
//! alone too. Two returns yield the same constant if they are written alike: `RED` and `Color.RED` count as different.
//! Returning `null` is left to other rules (such as B174). Returns in lambdas and in local and anonymous classes belong
//! to those, not to the method. Statements before the return do not matter: like IntelliJ, `{ log(); return true; }`
//! is reported, as its result is still useless to the caller. The message names the value, or "the same text block"
//! for a text block.
//!
//! IntelliJ looks at all methods, each together with its overriding methods. Without the class hierarchy, a method is
//! only checked if it can not be overridden: `private` methods, and methods that are `static`, or that are `final` or
//! belong to a `final` class, a record or an enum without constant bodies and whose type extends no class (a method
//! may override one of a superclass without `@Override`). Of those, only the access modifiers of option `visibilities`
//! are checked, by default `package-private` and `private`: the catalog names `private`, `final` and `static` methods,
//! and on realistic code public and protected ones were mostly deliberate API, such as static factories returning a
//! shared instance (`Collections.emptySet()`, `Base64.getEncoder()`) and accessors that keep callers from inlining a
//! constant whose value may change later. Methods with `@Override`, parameters, no body (`abstract`, `native`) or
//! return type `void`, and constructors are never checked; in anonymous classes and enum constant bodies only
//! `private` methods can be.
//!
//! A named constant is reported in `private` methods. In others, it is only reported as a simple name of a `static
//! final` field of an enclosing type whose declared type is primitive or `String` (`return DEFAULT_TIMEOUT;`): other
//! named constants there were mostly accessors of a shared instance (`static A getInstance() { return INSTANCE; }`),
//! and the type of a qualified name or an inherited field is unknown to the rule.
//!
//! Also left out are idioms that need a method: `readResolve()` and `writeReplace()` of serialization, methods with an
//! `assert` statement (checks for `assert isValid();` that return `true`), and the holder idiom, which returns the
//! field of a class the file declares (`Holder.INSTANCE`) so that the instance is only created on the first call.
//!
//! Option `ignore-annotated` (empty by default): the annotations, by qualified name, of methods to skip, such as those
//! a framework calls for a fixed value. Methods a framework calls are mostly public or override one, which the rule
//! leaves out anyway, so the list starts empty. Option `visibilities` (`["package-private", "private"]` by default):
//! the access modifiers of the methods checked, of `public`, `protected`, `package-private` and `private`.

use crate::lint::names::qualified_name;
use crate::lint::names::{has_annotation, has_override};
use crate::lint::naming::access_modifier;
use crate::lint::tree::{Context, for_each_descendant};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, LitKind, MethodDecl, Modifier, Mods, Tree, VarDecl};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Method(method) = &tree.kind else { return };
    let Some(body) = &method.body else { return };
    if !is_checked(tree, method, context) {
        return;
    }
    let parts = BodyParts::of(body);
    if parts.has_assert {
        return;
    }
    let Some(value) = parts.same_constant(context.text) else { return };
    if is_reported(&value, method, &parts, context) {
        let message = format!("method always returns {}", value.description());
        diagnostics.push(Diagnostic::new(Rule::SameReturnValue, method.name_pos, message));
    }
}

/// Whether the rule looks at the returns of the method.
fn is_checked(tree: &Tree, method: &MethodDecl, context: &Context) -> bool {
    returns_value_without_parameters(method) && !is_skipped(method, context) && is_closed(tree, method, context)
}

/// Whether the method returns a value and takes no parameters; constructors return none.
fn returns_value_without_parameters(method: &MethodDecl) -> bool {
    let returns_value =
        method.ret.as_ref().is_some_and(|ret| !matches!(&ret.kind, K::Primitive(name) if name == "void"));
    returns_value && method.params.is_empty()
}

/// Whether the method is a serialization hook, an override, annotated with one of `ignore-annotated`, or of an access
/// modifier not in `visibilities`.
fn is_skipped(method: &MethodDecl, context: &Context) -> bool {
    let options = &context.options.same_return_value;
    let unit = context.ancestors[0];
    is_serialization_hook(method)
        || has_override(&method.mods)
        || has_annotation(&method.mods.annotations, &options.ignore_annotated, unit)
        || !options.visibilities.contains(&access_modifier(&method.mods, context))
}

/// Whether the method replaces the object in serialization, where returning a shared instance is the idiom.
fn is_serialization_hook(method: &MethodDecl) -> bool {
    matches!(method.name.as_str(), "readResolve" | "writeReplace")
}

/// Whether the method can not be overridden, as far as the source of the file tells.
fn is_closed(tree: &Tree, method: &MethodDecl, context: &Context) -> bool {
    if method.mods.has(Modifier::Private) {
        return true;
    }
    let Some(K::Class(class)) = context.parent().map(|parent| &parent.kind) else { return false };
    let is_member = class.members.iter().any(|member| std::ptr::eq(member, tree));
    is_member && can_not_be_overridden(&method.mods, class)
}

/// Whether a member method of the class with the modifiers can not be overridden: it is `static`, or it is `final` or
/// of a final type and overrides no method of a superclass, which only a class that extends another can.
fn can_not_be_overridden(mods: &Mods, class: &ClassDecl) -> bool {
    let is_final = mods.has(Modifier::Final) || is_final_type(class);
    let overrides_nothing = class.extends.is_none();
    mods.has(Modifier::Static) || (is_final && overrides_nothing)
}

/// Whether no type can extend the type: a `final` class, a record, or an enum without constant bodies.
fn is_final_type(class: &ClassDecl) -> bool {
    match class.kind {
        ClassKind::Class => class.mods.has(Modifier::Final),
        ClassKind::Record => true,
        ClassKind::Enum => class.enum_constants.iter().all(|constant| constant.body.is_none()),
        ClassKind::Interface | ClassKind::Annotation => false,
    }
}

/// What the check needs of a method body, without lambdas and nested classes.
#[derive(Default)]
struct BodyParts<'t> {
    /// The `return` statements.
    returns: Vec<&'t Option<Box<Tree>>>,
    /// The names of the local variables.
    locals: Vec<&'t str>,
    /// Whether there is an `assert` statement.
    has_assert: bool,
}

impl<'t> BodyParts<'t> {
    fn of(body: &'t Tree) -> Self {
        let mut parts = BodyParts::default();
        parts.collect(body);
        parts
    }

    fn collect(&mut self, tree: &'t Tree) {
        match &tree.kind {
            K::Return(expr) => self.returns.push(expr),
            K::Assert { .. } => self.has_assert = true,
            K::Vars(vars) => self.locals.extend(vars.iter().map(|v| v.name.as_str())),
            K::Var(var) | K::ForEach { var, .. } => self.locals.push(&var.name),
            K::Lambda { .. } | K::Class(_) | K::NewClass { .. } => return,
            _ => {}
        }
        tree.for_each_child(&mut |child| self.collect(child));
    }

    /// The constant every `return` yields, or `None` if they yield different values or one yields none.
    fn same_constant(&self, text: &str) -> Option<Constant> {
        let mut values = self.returns.iter().map(|r| r.as_deref().and_then(|e| constant(e, text)));
        let first = values.next()??;
        values.all(|value| value.as_ref() == Some(&first)).then_some(first)
    }
}

/// Whether returning the constant is reported, as it is no variable and no idiom that needs a method.
fn is_reported(value: &Constant, method: &MethodDecl, parts: &BodyParts, context: &Context) -> bool {
    let is_private = method.mods.has(Modifier::Private);
    match value {
        Constant::Literal(_) => true,
        Constant::Name { qualifier: Some(qualifier), .. } => is_private && !is_holder(qualifier, context.ancestors[0]),
        Constant::Name { qualifier: None, name } if parts.locals.contains(&name.as_str()) => false,
        Constant::Name { qualifier: None, name } => match enclosing_field(name, context) {
            Some(field) => field.is_constant() && (is_private || field.has_literal_type()),
            None => is_private,
        },
    }
}

/// A field of an enclosing type.
struct Field<'t> {
    declaration: &'t VarDecl,
    /// Whether the field is a member of an interface or annotation type, and so `static final` without modifiers.
    implicitly_static_final: bool,
}

impl Field<'_> {
    /// Whether the field is `static final`, and so can not change.
    fn is_constant(&self) -> bool {
        let mods = &self.declaration.mods;
        self.implicitly_static_final || (mods.has(Modifier::Static) && mods.has(Modifier::Final))
    }

    /// Whether the declared type is primitive or `String`, whose values a literal could give.
    fn has_literal_type(&self) -> bool {
        let Some(ty) = self.declaration.ty.as_deref() else { return false };
        let is_string = matches!(qualified_name(ty).as_deref(), Some("String" | "java.lang.String"));
        matches!(ty.kind, K::Primitive(_)) || is_string
    }
}

/// The field of the name in the innermost enclosing type that declares one.
fn enclosing_field<'t>(name: &str, context: &Context<'t>) -> Option<Field<'t>> {
    context.ancestors.iter().rev().find_map(|ancestor| match &ancestor.kind {
        K::Class(class) => field_of(class, name),
        _ => None,
    })
}

/// The field of the name that the class declares.
fn field_of<'t>(class: &'t ClassDecl, name: &str) -> Option<Field<'t>> {
    let mut fields = class.members.iter().flat_map(|member| match &member.kind {
        K::Vars(vars) => vars.as_slice(),
        _ => &[],
    });
    let declaration = fields.find(|field| field.name == name)?;
    let implicitly_static_final = matches!(class.kind, ClassKind::Interface | ClassKind::Annotation);
    Some(Field { declaration, implicitly_static_final })
}

/// Whether the qualifier of a constant names a class (not an enum) that the compilation unit declares, as in the holder
/// idiom, where calling the method loads the class `Holder` of `Holder.INSTANCE` and so creates the instance lazily.
/// Unlike `declares_type` of the logging rules, an enum or interface is no holder.
fn is_holder(qualifier: &str, unit: &Tree) -> bool {
    let simple = qualifier.rsplit_once('.').map_or(qualifier, |(_, last)| last);
    let mut found = false;
    for_each_descendant(unit, &mut |tree, _| {
        found |= matches!(&tree.kind, K::Class(class) if class.kind == ClassKind::Class && class.name == simple);
        !found
    });
    found
}

/// A constant a method returns, as written.
#[derive(PartialEq)]
enum Constant {
    /// A literal, possibly with a sign: `"EUR"`, `-1.5`, `+1`.
    Literal(String),
    /// The name of a constant: `DEFAULT`, `Color.RED`.
    Name { qualifier: Option<String>, name: String },
}

impl Constant {
    /// The constant as the message names it.
    fn description(&self) -> String {
        match self {
            Constant::Literal(text) if text.starts_with("\"\"\"") => "the same text block".to_string(),
            Constant::Literal(text) => text.clone(),
            Constant::Name { qualifier: Some(qualifier), name } => format!("{qualifier}.{name}"),
            Constant::Name { qualifier: None, name } => name.clone(),
        }
    }
}

/// The constant the expression is, or `None` if it is none.
fn constant(expr: &Tree, text: &str) -> Option<Constant> {
    match &expr.kind {
        K::Literal(kind) => (*kind != LitKind::Null).then(|| Constant::Literal(text[expr.start..expr.end].to_string())),
        K::Unary { op, postfix: false, expr: operand } if op == "-" || op == "+" => match &operand.kind {
            K::Literal(kind) if !matches!(kind, LitKind::Null | LitKind::Boolean | LitKind::String) => {
                Some(Constant::Literal(format!("{op}{}", &text[operand.start..operand.end])))
            }
            _ => None,
        },
        K::Parens(inner) => constant(inner, text),
        K::Ident(name) if is_constant_name(name) => Some(Constant::Name { qualifier: None, name: name.clone() }),
        K::MemberSelect { expr: qualifier, name } if is_constant_name(name) => {
            let qualifier = qualified_name(qualifier).filter(|q| !is_instance(q))?;
            Some(Constant::Name { qualifier: Some(qualifier), name: name.clone() })
        }
        _ => None,
    }
}

/// Whether a qualified name selects an instance, as `this`, `super` and `A.this` do, rather than a type.
fn is_instance(qualified: &str) -> bool {
    qualified.split('.').any(|segment| segment == "this" || segment == "super")
}

/// Whether the name is in constant case, such as `MAX_VALUE` or `RED`.
fn is_constant_name(name: &str) -> bool {
    name.bytes().any(|b| b.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'$')
}
