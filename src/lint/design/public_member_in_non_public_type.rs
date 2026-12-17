//! A043: a `public` member of a non-public type (PMD PublicMemberInNonPublicType, IntelliJ
//! PublicConstructorInNonPublicClass, Error Prone EffectivelyPrivate): code outside the package cannot reach the type,
//! so `public` grants no more access than package-private and only suggests that other packages use the member.
//!
//! Reported is the `public` keyword of methods, constructors, fields and nested types of classes, enums and records
//! that are effectively non-public: they, or a type enclosing them, are private or package-private, or they are
//! local classes or nested in one or in an anonymous class. Types in interfaces count as public, `protected` types
//! too (subclasses in other packages reach them). Members of interfaces and annotations are implicitly public and
//! not checked.
//!
//! Not reported, because removing `public` would break compilation or a framework:
//! - methods of types with a supertype (`extends` or `implements`), which may override or implement an inherited
//!   method without `@Override`, the methods of `Object` (`toString()`, `equals(Object)`, …), record accessors and
//!   `main`; fields, constructors and nested types of such types are reported;
//! - members with an annotation other than `@Inject`, `@Autowired`, `@Deprecated`, `@SuppressWarnings` and nullness
//!   annotations (`@Override`, JAX-RS's `@GET`, JUnit 4's `@Test` and `@Rule`, ArchUnit's `@ArchTest`, …), and JUnit 5
//!   test methods, which T006 reports;
//! - methods, fields and nested types of abstract classes and of classes that a class of the file or, if the
//!   project's names are known, of the project extends: a public subclass makes them reachable from other packages,
//!   and a subclass implementing an interface may implement it with an inherited method;
//! - constructors of records declared `public` or `protected`, as the canonical one must be as accessible;
//! - nested types with a supertype, which frameworks may instantiate by reflection (Quarkus test profiles, service
//!   providers), and the members of `@TemplateData` and `@RegisterForReflection` types.
//!
//! Deviation: PMD checks only the type's own modifier; jtk also reports members of public types nested in a
//! non-public type.
//!
//! Fix (unsafe): removes `public`. Reflection sees the difference: JSON-B, Jackson and Qute bind only public getters,
//! setters and fields by default, JPA requires a public or protected no-argument constructor, and a superclass's
//! public method may implement an interface of a subclass. With the names of the whole project, B285's option
//! `report-weaker-access` also reports public and protected methods of public types used only in their own package.

use crate::lint::names::{extended_class_names, has_supertype, is_record_accessor, qualified_name};
use crate::lint::project::annotation_names;
use crate::lint::tree::{Context, modifier_removal};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, MethodDecl, Modifier, Tree};

/// The annotations (simple names) that do not need a member public. Other annotations, such as JAX-RS's `@GET`,
/// JUnit 4's `@Test` and `@Rule`, or ArchUnit's `@ArchTest`, may belong to a framework that calls or reads only public
/// members.
const PLAIN_ANNOTATIONS: &[&str] =
    &["Inject", "Autowired", "Deprecated", "SuppressWarnings", "Nullable", "Nonnull", "NonNull", "NotNull"];

/// The annotations (simple names) of types whose public members code generated or run by reflection uses: Qute
/// template data and Quarkus classes registered for reflection.
const REFLECTED_TYPE_ANNOTATIONS: &[&str] = &["TemplateData", "RegisterForReflection"];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    if matches!(class.kind, ClassKind::Interface | ClassKind::Annotation)
        || annotation_names(&class.mods.annotations, context.text).any(|a| REFLECTED_TYPE_ANNOTATIONS.contains(&a))
        || !is_effectively_non_public(class, context)
    {
        return;
    }
    let inherited_elsewhere = may_be_inherited(class, context);
    // The canonical constructor must be as accessible as the record.
    let public_record = class.kind == ClassKind::Record && is_declared_public(class, None);
    for member in &class.members {
        let (mods, what, name) = match &member.kind {
            K::Method(method) if method.ret.is_none() && public_record => continue,
            K::Method(method) if method.ret.is_none() => (&method.mods, "constructor", method.name.as_str()),
            _ if inherited_elsewhere => continue,
            K::Method(method) if must_stay_public(method, class) => continue,
            K::Method(method) => (&method.mods, "method", method.name.as_str()),
            K::Vars(vars) => match vars.first() {
                Some(var) => (&var.mods, "field", var.name.as_str()),
                None => continue,
            },
            K::Class(nested) if has_supertype(nested) => continue,
            K::Class(nested) => (&nested.mods, "type", nested.name.as_str()),
            _ => continue,
        };
        if annotation_names(&mods.annotations, context.text).any(|a| !PLAIN_ANNOTATIONS.contains(&a)) {
            continue;
        }
        let Some((_, keyword)) = mods.keywords.iter().find(|(m, _)| *m == Modifier::Public) else { continue };
        let message = format!("public {what} `{name}` in non-public type `{}`", class.name);
        let fix = vec![modifier_removal(keyword.clone(), context.text)];
        diagnostics
            .push(Diagnostic::new(Rule::PublicMemberInNonPublicType, keyword.start, message).with_unsafe_fix(fix));
    }
}

/// Whether the method may override or implement an inherited one, which must not become less visible, or the JVM
/// calls it: in a type with a supertype (where a method without `@Override` may implement an interface's), a method of
/// `Object`, an accessor of a record component, or `main`.
fn must_stay_public(method: &MethodDecl, class: &ClassDecl) -> bool {
    let name = method.name.as_str();
    let arity = method.params.len();
    has_supertype(class)
        || matches!((name, arity), ("toString" | "hashCode" | "clone" | "finalize", 0) | ("equals", 1))
            && !is_equals_of_other_type(method)
        || is_record_accessor(method, class)
        || name == "main"
}

/// Whether a subclass may make the members of the class reachable outside the package, through a public subclass, or
/// make one of its methods implement an interface: the class is abstract, or a class of the file or, if the project's
/// names are known, of the project extends a class of its name.
fn may_be_inherited(class: &ClassDecl, context: &Context) -> bool {
    class.mods.has(Modifier::Abstract)
        || context.project.is_some_and(|project| project.is_extended(&class.name))
        || context.ancestors.first().is_some_and(|unit| extended_class_names(unit).contains(&class.name))
}

/// Whether the method is `equals` with a parameter of another type than `Object`, which overloads `Object.equals`.
fn is_equals_of_other_type(method: &MethodDecl) -> bool {
    method.name == "equals"
        && method
            .params
            .first()
            .and_then(|p| p.ty.as_deref())
            .is_some_and(|ty| !matches!(qualified_name(ty).as_deref(), Some("Object" | "java.lang.Object")))
}

/// Whether code outside the package cannot access the class: it, or a type enclosing it, is private or
/// package-private, or it is a local class or nested in one or in an anonymous class.
fn is_effectively_non_public(class: &ClassDecl, context: &Context) -> bool {
    let mut enclosing_kind = None;
    for ancestor in context.ancestors.iter().skip(1) {
        let K::Class(outer) = &ancestor.kind else { return true };
        if !is_declared_public(outer, enclosing_kind) {
            return true;
        }
        enclosing_kind = Some(outer.kind);
    }
    !is_declared_public(class, enclosing_kind)
}

/// Whether the type is accessible outside its package if its enclosing types are: `public` or `protected`, or a
/// member of an interface or annotation, which is implicitly public.
fn is_declared_public(class: &ClassDecl, enclosing_kind: Option<ClassKind>) -> bool {
    class.mods.has(Modifier::Public)
        || class.mods.has(Modifier::Protected)
        || matches!(enclosing_kind, Some(ClassKind::Interface | ClassKind::Annotation))
}
