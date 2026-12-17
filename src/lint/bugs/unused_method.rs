//! B285: public, protected or package-private method that is used nowhere in the project (IntelliJ unused).
//!
//! Needs the names used in the whole project, which only `jtk lint`, `jtk check` and `jtk` collect: from the checked
//! files, all Java files below the directories of their `jtk.toml` (only the checked files if there is none) and the
//! files of the option `used-in` there (templates and resources). The language server and the library's `lint` do
//! not report it. Like B027 by name only: a call, a method reference or a word of a string literal or template with
//! the name anywhere in the project counts as a use of every method of that name, and the property `name` as a use
//! of `getName` and `isName`, so a method only called from tests counts as used too.
//!
//! Not reported, as frameworks call them without naming them in the project, like IntelliJ's entry points:
//! - annotated methods (`@Override`, `@GET`, `@Scheduled`, `@PostConstruct`, …), `main`, serialization methods and
//!   the methods of `Object`;
//! - methods of classes annotated with, or with a parameter annotated with, one of `entry-point-annotations`
//!   (by default those of Jakarta EE and Quarkus: `@Observes`, `@Provider`, `@Converter`, `@RegisterForReflection`,
//!   `@TemplateData`, …), and methods matching `entry-point-patterns`;
//! - in a class with a supertype, methods named like those of JDK, Jakarta EE and Quarkus interfaces, which may be
//!   implemented without `@Override` (`run`, `toResponse`, `isValid`, `convertToDatabaseColumn`, …), and like an
//!   annotated method without a body in the project, such as the `@GET` method of a `@Path` interface that a
//!   generated API declares;
//! - getters and setters of the types that JSON-B or Jackson bind: in the return type or request body of a JAX-RS
//!   resource method, or given as `X.class` to `fromJson`, `readValue` and the like (not types nested in them);
//! - methods of anonymous classes and enum constant bodies, which override.
//!
//! Methods that implement an interface outside the project without `@Override` under another name, and public API
//! used by other projects, are reported (see the option `visibilities`). No fix: removing a method other code may
//! call is up to the developer.
//!
//! The option `report-weaker-access` (default off; GitHub issue #52, IntelliJ WeakerAccess) also reports the public
//! and protected methods of public types (and their public, protected and interface member types) that only the
//! own package uses: no Java file of another package calls or references a method of that name, or declares one in a
//! class with a supertype or an anonymous class (which may override it), and no string literal, resource or JSON
//! binding names it (their package is unknown). The entry points above are not reported either, nor methods of
//! interfaces, of classes with a supertype, which may implement an interface's without `@Override`, and of classes
//! that a class of another package extends, which may implement an interface with an inherited method. The unsafe fix removes `public`
//! or `protected`: reflection and code outside the project (other modules, other projects) may need it. It is an
//! option of B285 rather than of A043 or an own rule, because it needs the same project index, entry points and
//! options (`entry-point-annotations`, `entry-point-patterns`, `used-in`) and reports only methods B285 does not
//! report as unused; A043 checks a single file.

use std::collections::HashSet;

use crate::lint::names::{has_supertype, package_name};
use crate::lint::options::Visibility;
use crate::lint::project::annotation_names;
use crate::lint::tree::{Context, for_each_descendant, modifier_removal};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, MethodDecl, Modifier, Mods, Tree};

/// Methods that the JVM or serialization call, and the methods of `Object`.
const ALWAYS_USED: &[&str] = &[
    "main",
    "writeObject",
    "readObject",
    "readObjectNoData",
    "writeReplace",
    "readResolve",
    "equals",
    "hashCode",
    "toString",
    "clone",
    "finalize",
];

/// The methods of interfaces of the JDK, Jakarta EE, MicroProfile and Quarkus that frameworks call, which a class
/// with a supertype may implement without `@Override`.
const INTERFACE_METHODS: &[&str] = &[
    // JDK
    "compareTo",
    "compare",
    "run",
    "call",
    "close",
    "iterator",
    "get",
    "accept",
    "apply",
    "test",
    // JAX-RS: exception mappers, filters, interceptors, message body readers and writers, parameter converters,
    // context resolvers, features
    "toResponse",
    "filter",
    "aroundReadFrom",
    "aroundWriteTo",
    "isReadable",
    "readFrom",
    "isWriteable",
    "writeTo",
    "getSize",
    "getConverter",
    "fromString",
    "getContext",
    "configure",
    // Bean Validation, JPA attribute converters
    "initialize",
    "isValid",
    "convertToDatabaseColumn",
    "convertToEntityAttribute",
    // Servlets, filters, listeners, JMS
    "init",
    "destroy",
    "service",
    "doGet",
    "doPost",
    "doPut",
    "doDelete",
    "doHead",
    "doOptions",
    "doFilter",
    "contextInitialized",
    "contextDestroyed",
    "sessionCreated",
    "sessionDestroyed",
    "requestInitialized",
    "requestDestroyed",
    "onMessage",
    // JSON-B adapters, serializers and deserializers (also Jackson's)
    "adaptToJson",
    "adaptFromJson",
    "serialize",
    "deserialize",
    // Quarkus and MicroProfile: customizers, security, tenant resolvers, configuration sources and converters
    "customize",
    "augment",
    "authenticate",
    "getChallenge",
    "getCredentialTypes",
    "getRequestType",
    "resolve",
    "resolveTenantId",
    "getDefaultTenantId",
    "getProperties",
    "getPropertyNames",
    "getValue",
    "getName",
    "getOrdinal",
    "convert",
    "getConfigSources",
];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let Some(project) = context.project else { return };
    let options = &context.options.unused_method;
    let has_entry_point_annotation = |annotations: &[Tree]| {
        annotation_names(annotations, context.text)
            .any(|name| options.entry_point_annotations.iter().any(|a| a == name))
    };
    let package = package_name(tree);
    let public_types = effectively_public_types(tree);
    for_each_descendant(tree, &mut |class, _| {
        let K::Class(class) = &class.kind else { return true };
        if class.kind == ClassKind::Annotation || has_entry_point_annotation(&class.mods.annotations) {
            return true;
        }
        for member in &class.members {
            let K::Method(method) = &member.kind else { continue };
            let name = method.name.as_str();
            let Some(visibility) = visibility(&method.mods, class.kind) else { continue };
            let has_entry_point_parameter =
                method.params.iter().any(|p| has_entry_point_annotation(&p.mods.annotations));
            let may_be_unused = method.ret.is_some()
                && method.mods.annotations.is_empty()
                && !has_entry_point_parameter
                && !is_implicitly_used(class, method)
                && !(has_supertype(class) && project.is_annotated_abstract_method(name))
                && !options.entry_point_patterns.iter().any(|p| matches_wildcard(p, &format!("{}.{name}", class.name)));
            if !may_be_unused {
                continue;
            }
            if !project.uses_method(&class.name, name) {
                if options.visibilities.contains(&visibility) {
                    let message = format!("Unused {} method '{name}'", visibility_name(visibility));
                    diagnostics.push(Diagnostic::new(Rule::UnusedMethod, method.name_pos, message));
                }
            } else if options.report_weaker_access
                && let Some((_, keyword)) =
                    method.mods.keywords.iter().find(|(m, _)| matches!(m, Modifier::Public | Modifier::Protected))
                && public_types.contains(&std::ptr::from_ref(&**class))
                && !matches!(class.kind, ClassKind::Interface | ClassKind::Annotation)
                && !has_supertype(class)
                && !project.is_extended_outside_package(&class.name, &package)
                && !project.uses_method_outside_package(&class.name, name, &package)
            {
                let visibility = if method.mods.has(Modifier::Public) { "Public" } else { "Protected" };
                let message = format!("{visibility} method '{name}' is only used in its own package");
                let fix = vec![modifier_removal(keyword.clone(), context.text)];
                diagnostics.push(Diagnostic::new(Rule::UnusedMethod, method.name_pos, message).with_unsafe_fix(fix));
            }
        }
        true
    });
}

/// The types of the compilation unit that code of other packages may access: public top-level
/// types, and their public, protected and interface members, recursively.
fn effectively_public_types(unit: &Tree) -> HashSet<*const ClassDecl> {
    fn visit(types: &[Tree], in_interface: bool, public: &mut HashSet<*const ClassDecl>) {
        for tree in types {
            let K::Class(class) = &tree.kind else { continue };
            if class.mods.has(Modifier::Public) || class.mods.has(Modifier::Protected) || in_interface {
                public.insert(std::ptr::from_ref(&**class));
                let is_interface = matches!(class.kind, ClassKind::Interface | ClassKind::Annotation);
                visit(&class.members, is_interface, public);
            }
        }
    }
    let mut public = HashSet::new();
    if let K::CompilationUnit { types, .. } = &unit.kind {
        visit(types, false, &mut public);
    }
    public
}

/// Whether the JVM or a framework may call the method without its name in the project.
fn is_implicitly_used(class: &ClassDecl, method: &MethodDecl) -> bool {
    let name = method.name.as_str();
    ALWAYS_USED.contains(&name) || has_supertype(class) && INTERFACE_METHODS.contains(&name)
}

/// The visibility of a method declared in a type of the kind; `None` if it is private.
fn visibility(mods: &Mods, kind: ClassKind) -> Option<Visibility> {
    if mods.has(Modifier::Private) {
        None
    } else if mods.has(Modifier::Public) || kind == ClassKind::Interface {
        Some(Visibility::Public)
    } else if mods.has(Modifier::Protected) {
        Some(Visibility::Protected)
    } else {
        Some(Visibility::PackagePrivate)
    }
}

fn visibility_name(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Public => "public",
        Visibility::Protected => "protected",
        Visibility::PackagePrivate => "package-private",
    }
}

/// Whether the text matches the pattern, in which `*` stands for any characters.
fn matches_wildcard(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((prefix, rest)) => {
            let Some(text) = text.strip_prefix(prefix) else { return false };
            (0..=text.len()).filter(|&i| text.is_char_boundary(i)).any(|i| matches_wildcard(rest, &text[i..]))
        }
    }
}
