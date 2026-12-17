//! M019: a class that can be a record (IntelliJ ClassCanBeRecord, GitHub issue #46), from Java 16. Reported at the
//! class name, without a fix: a record renames `getX()` accessors to `x()` and makes them public, which changes the
//! API.
//!
//! Reported are top-level and static member classes (member classes of interfaces are static) that are `final`, or
//! `private` member classes that no class of the file extends, and that
//! - extend no class (implementing interfaces is fine) and are neither abstract nor generic in a way records are not
//!   (type parameters are fine);
//! - declare at least one instance field, all of them `private final` (not `transient`) without initializer;
//! - have one constructor whose parameter types are those of the fields, in any order (it may validate or normalize
//!   them, as a record's canonical constructor may) and that has no `throws` clause, which a record's canonical
//!   constructor may not have; further constructors must start with `this(...)`, as in a record. The constructor is
//!   at least as accessible as the class (member classes of interfaces are public): a private constructor behind a
//!   factory method would become accessible;
//! - have, besides static members, member types and constructors, only accessors (`x()`, `getX()` or `isX()` without
//!   parameters, returning the field `x` of the same type as `return x;` or `return this.x;`), one for every field,
//!   because a record exposes every component, and `equals(Object)`, `hashCode()` and `toString()`;
//! - have no instance initializer, no `serialVersionUID` (a record ignores it, so the serialized form would change),
//!   and no annotation of the option `ignore-annotated` (by qualified name, matched as in A002; default the JPA
//!   annotations `Entity`, `Embeddable` and `MappedSuperclass` of `jakarta.persistence` and `javax.persistence`;
//!   a configured list replaces it), whose classes frameworks need as classes.
//!
//! Narrower than IntelliJ, which also reports non-final classes without subclasses in the project and classes with
//! other instance methods: the issue limits it to the methods a record generates. Non-static member classes are
//! skipped (a record is static, so their uses of the enclosing instance would break), as are local and anonymous
//! classes.

use crate::lint::names::{extended_class_names, has_annotation};
use crate::lint::naming::access_modifier;
use crate::lint::options::AccessModifier;
use crate::lint::tree::{Context, strip_parens};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, MethodDecl, Modifier, Mods, Tree, VarDecl};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    if class.kind != ClassKind::Class
        || class.extends.is_some()
        || class.mods.has(Modifier::Abstract)
        || !is_static_context(&class.mods, context)
        || !is_effectively_final(class, unit)
        || has_annotation(&class.mods.annotations, &context.options.class_can_be_record.ignore_annotated, unit)
    {
        return;
    }
    if can_be_record(class, context) {
        let message = format!("Class `{}` can be a record", class.name);
        diagnostics.push(Diagnostic::new(Rule::ClassCanBeRecord, class.name_pos, message));
    }
}

/// Whether the class is top-level or a static member class: records are static.
fn is_static_context(mods: &Mods, context: &Context) -> bool {
    match context.parent().map(|parent| &parent.kind) {
        Some(K::CompilationUnit { .. }) => true,
        Some(K::Class(outer)) => {
            mods.has(Modifier::Static) || matches!(outer.kind, ClassKind::Interface | ClassKind::Annotation)
        }
        _ => false,
    }
}

/// Whether the class is `final`, or `private` and no class of the file extends it: records are final.
fn is_effectively_final(class: &ClassDecl, unit: &Tree) -> bool {
    class.mods.has(Modifier::Final)
        || class.mods.has(Modifier::Private) && !extended_class_names(unit).contains(&class.name)
}

fn can_be_record(class: &ClassDecl, context: &Context) -> bool {
    let mut fields = Vec::new();
    let mut constructors = Vec::new();
    let mut methods = Vec::new();
    for member in &class.members {
        match &member.kind {
            K::Vars(vars) if vars.iter().any(|v| v.name == "serialVersionUID") => return false,
            K::Vars(vars) if vars.first().is_some_and(|v| v.mods.has(Modifier::Static)) => {}
            K::Vars(vars) => fields.extend(vars),
            K::Block { is_static: false, .. } => return false,
            K::Method(method) if method.mods.has(Modifier::Static) => {}
            K::Method(method) if method.ret.is_none() => constructors.push(method.as_ref()),
            K::Method(method) => methods.push(method.as_ref()),
            _ => {}
        }
    }
    !fields.is_empty()
        && fields.iter().all(|field| is_component_field(field))
        && has_canonical_constructor(access_modifier(&class.mods, context), &constructors, &fields, context)
        && methods.iter().all(|method| is_record_method(method, &fields, context))
        && fields.iter().all(|field| methods.iter().any(|method| is_accessor_of(method, field, context)))
}

/// Whether the instance field can be a record component: `private final`, not `transient`, without initializer.
fn is_component_field(field: &VarDecl) -> bool {
    field.mods.has(Modifier::Private)
        && field.mods.has(Modifier::Final)
        && !field.mods.has(Modifier::Transient)
        && field.init.is_none()
}

/// Whether one constructor takes the fields' types and the others delegate with `this(...)`, as in a record.
fn has_canonical_constructor(
    class_access: AccessModifier,
    constructors: &[&MethodDecl],
    fields: &[&VarDecl],
    context: &Context,
) -> bool {
    let mut field_types: Vec<String> = fields.iter().map(|f| type_text(f, context)).collect();
    field_types.sort();
    let is_canonical = |constructor: &MethodDecl| {
        let mut types: Vec<String> = constructor.params.iter().map(|p| type_text(p, context)).collect();
        types.sort();
        types == field_types
            && constructor.throws.is_empty()
            && rank(constructor_access(&constructor.mods)) >= rank(class_access)
    };
    let (canonical, others): (Vec<&MethodDecl>, Vec<&MethodDecl>) =
        constructors.iter().copied().partition(|constructor| is_canonical(constructor));
    canonical.len() == 1 && canonical[0].receiver.is_none() && others.iter().all(|c| delegates_to_this(c))
}

/// The declared type of a variable without whitespace; empty for `var` and inferred types.
fn type_text(var: &VarDecl, context: &Context) -> String {
    var.ty.as_deref().map_or(String::new(), |ty| without_whitespace(context.source(ty)))
}

fn without_whitespace(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The access of a constructor, which a class (not an interface) declares.
fn constructor_access(mods: &Mods) -> AccessModifier {
    let keywords = [
        (Modifier::Public, AccessModifier::Public),
        (Modifier::Protected, AccessModifier::Protected),
        (Modifier::Private, AccessModifier::Private),
    ];
    keywords
        .into_iter()
        .find_map(|(modifier, access)| mods.has(modifier).then_some(access))
        .unwrap_or(AccessModifier::PackagePrivate)
}

/// How far an access reaches: private is the least, public the most.
fn rank(access: AccessModifier) -> u8 {
    match access {
        AccessModifier::Private => 0,
        AccessModifier::PackagePrivate => 1,
        AccessModifier::Protected => 2,
        AccessModifier::Public => 3,
    }
}

/// Whether the constructor's first statement is `this(...)`.
fn delegates_to_this(constructor: &MethodDecl) -> bool {
    let Some(K::Block { stmts, .. }) = constructor.body.as_deref().map(|b| &b.kind) else { return false };
    let Some(K::ExprStmt(call)) = stmts.first().map(|s| &s.kind) else { return false };
    matches!(&call.kind, K::MethodInvocation { select, .. } if matches!(&select.kind, K::Ident(name) if name == "this"))
}

/// Whether the instance method is one a record has: an accessor of a field, `equals(Object)`, `hashCode()` or
/// `toString()`.
fn is_record_method(method: &MethodDecl, fields: &[&VarDecl], context: &Context) -> bool {
    let plain = method.type_params.is_empty() && method.receiver.is_none();
    let object_method = match method.name.as_str() {
        "equals" => matches!(method.params.as_slice(), [param] if is_object(param, context)),
        "hashCode" | "toString" => method.params.is_empty(),
        _ => false,
    };
    plain && object_method || fields.iter().any(|field| is_accessor_of(method, field, context))
}

/// Whether the parameter is of type `Object`, as that of `equals(Object)`.
fn is_object(param: &VarDecl, context: &Context) -> bool {
    matches!(type_text(param, context).as_str(), "Object" | "java.lang.Object")
}

/// Whether the method is an accessor of the field: named `x`, `getX` or `isX`, without parameters, returning the
/// field's type as `return x;` or `return this.x;`.
fn is_accessor_of(method: &MethodDecl, field: &VarDecl, context: &Context) -> bool {
    let name = &field.name;
    let capitalized = name.chars().next().map(|c| c.to_uppercase().collect::<String>() + &name[c.len_utf8()..]);
    let named = method.name == *name
        || capitalized.is_some_and(|c| method.name == format!("get{c}") || method.name == format!("is{c}"));
    let returns_type =
        method.ret.as_deref().is_some_and(|ret| without_whitespace(context.source(ret)) == type_text(field, context));
    named
        && returns_type
        && method.params.is_empty()
        && method.type_params.is_empty()
        && method.receiver.is_none()
        && returns_field(method, name)
}

/// Whether the method's body is only `return x;` or `return this.x;` for the field `x`.
fn returns_field(method: &MethodDecl, field: &str) -> bool {
    let Some(K::Block { stmts, .. }) = method.body.as_deref().map(|b| &b.kind) else { return false };
    let [statement] = stmts.as_slice() else { return false };
    let K::Return(Some(value)) = &statement.kind else { return false };
    match &strip_parens(value).kind {
        K::Ident(name) => name == field,
        K::MemberSelect { expr, name } => name == field && matches!(&expr.kind, K::Ident(this) if this == "this"),
        _ => false,
    }
}
