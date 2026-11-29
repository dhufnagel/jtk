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

use crate::lint::options::Visibility;
use crate::lint::project::annotation_names;
use crate::lint::tree::{Context, for_each_descendant};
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
            let is_candidate = options.visibilities.contains(&visibility)
                && method.ret.is_some()
                && method.mods.annotations.is_empty()
                && !has_entry_point_parameter
                && !is_implicitly_used(class, method)
                && !(has_supertype(class) && project.is_annotated_abstract_method(name))
                && !options.entry_point_patterns.iter().any(|p| matches_wildcard(p, &format!("{}.{name}", class.name)));
            if is_candidate && !project.uses_method(&class.name, name) {
                let message = format!("Unused {} method '{name}'", visibility_name(visibility));
                diagnostics.push(Diagnostic::new(Rule::UnusedMethod, method.name_pos, message));
            }
        }
        true
    });
}

/// Whether the JVM or a framework may call the method without its name in the project.
fn is_implicitly_used(class: &ClassDecl, method: &MethodDecl) -> bool {
    let name = method.name.as_str();
    ALWAYS_USED.contains(&name) || has_supertype(class) && INTERFACE_METHODS.contains(&name)
}

fn has_supertype(class: &ClassDecl) -> bool {
    class.extends.is_some() || !class.implements.is_empty()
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
