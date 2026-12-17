//! What rules that look beyond the checked file know about the project: the method names used in all its files and
//! the packages using them, the types they declare, and the types used outside the files declaring them.

use std::collections::{HashMap, HashSet};

use super::bugs::UsedNames;
use super::names::{
    declared_type_decls, declared_types, extended_class_names, functional_interface_members, has_supertype,
    package_name, qualified_name,
    simple_name, supertype_candidates,
};
use super::tree::for_each_descendant;
use jtk_parser::ast::{ClassKind, K, LitKind, Tree};

/// The JAX-RS annotations of resource methods, whose return type is serialized and whose request body (the
/// parameter without a parameter annotation) is deserialized.
const RESOURCE_METHOD_ANNOTATIONS: &[&str] = &["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

/// The annotations of resource method parameters that are not the request body: those of JAX-RS and of Quarkus REST.
const PARAMETER_ANNOTATIONS: &[&str] = &[
    "PathParam",
    "QueryParam",
    "HeaderParam",
    "CookieParam",
    "FormParam",
    "MatrixParam",
    "BeanParam",
    "Context",
    "Suspended",
    "RestPath",
    "RestQuery",
    "RestHeader",
    "RestCookie",
    "RestForm",
    "RestMatrix",
];

/// Methods of JSON-B and Jackson that bind JSON to the class given as `X.class`.
const BINDING_METHODS: &[&str] = &["fromJson", "readValue", "convertValue", "treeToValue", "readerFor"];

/// The names used anywhere in the project, by name only as in B027: a use counts for every method of that name.
#[derive(Debug, Default)]
pub struct ProjectIndex {
    /// Called or referenced methods, and string literals that are a method name.
    used_methods: HashSet<String>,
    /// The words of string literals, which may name a method, as in a Qute template in an annotation. Not as
    /// properties of getters: those in JPQL queries name the fields of entities.
    string_words: HashSet<String>,
    /// The words of the files besides Java files (templates, resources), which name a method or, as in templates,
    /// the property of a getter.
    resource_words: HashSet<String>,
    /// The names of annotated methods without a body, such as the `@GET` methods of a `@Path` interface: their
    /// implementations are entry points too, also without `@Override`.
    annotated_abstract_methods: HashSet<String>,
    /// The simple names of the types that JSON-B or Jackson bind, whose getters and setters they call: the types in
    /// the return types and request bodies of JAX-RS resource methods, and the classes given to `fromJson` and the
    /// like.
    json_types: HashSet<String>,
    /// The top-level and member types declared in the project, by qualified name, and whether each is an enum.
    types: HashMap<String, bool>,
    /// The top-level and member types declared in the project with type parameters, by qualified name.
    generic_types: HashSet<String>,
    /// The simple names of the types that a JPA attribute converter with `@Converter(autoApply = true)` converts.
    auto_converted: HashSet<String>,
    /// The words starting with an uppercase letter in each Java file that are not a type the file declares, and the
    /// classes its classes extend: the types that may be used outside the file declaring them, such as a test class
    /// that another one extends.
    foreign_types: HashSet<String>,
    /// The direct supertypes of the top-level and member types declared in the project, by qualified name, each as
    /// the qualified names it may refer to, the most likely first (see `names::type_name_candidates`).
    supertypes: HashMap<String, Vec<Vec<String>>>,
    /// The interfaces annotated `@FunctionalInterface` that extend no other interface, by qualified name, with the
    /// simple names of their members (see `names::functional_interface_members`).
    functional_interfaces: HashMap<String, Vec<String>>,
    /// The packages of the Java files that call or reference each method name (as `used_methods`).
    method_packages: HashMap<String, HashSet<String>>,
    /// The packages of the Java files that declare a method of each name that may override one: in a class with a
    /// supertype or an anonymous class.
    overriding_packages: HashMap<String, HashSet<String>>,
    /// The packages of the Java files whose classes extend a class of each simple name.
    extending_packages: HashMap<String, HashSet<String>>,
}

impl ProjectIndex {
    /// The names used in a Java file; none if the file has syntax errors.
    pub fn of_file(text: &str) -> ProjectIndex {
        crate::formatter::with_large_stack(|| {
            let Ok(unit) = jtk_parser::parser::parse(text) else { return ProjectIndex::default() };
            let used_methods: HashSet<String> =
                UsedNames::find(&unit, text).methods.into_iter().map(str::to_string).collect();
            let types = declared_types(&unit).into_iter().map(|(name, kind)| (name, kind == ClassKind::Enum)).collect();
            let package = package_name(&unit);
            let in_package = |names: &HashSet<String>| {
                names.iter().map(|name| (name.clone(), HashSet::from([package.clone()]))).collect()
            };
            let method_packages = in_package(&used_methods);
            let overriding_packages = in_package(&overriding_methods(&unit));
            let extending_packages = in_package(&extended_class_names(&unit).into_iter().collect());
            let mut index = ProjectIndex {
                used_methods,
                types,
                method_packages,
                overriding_packages,
                extending_packages,
                ..ProjectIndex::default()
            };
            index.visit(&unit, text);
            index.foreign_types = foreign_types(&unit, text);
            let type_decls = declared_type_decls(&unit);
            index.generic_types = type_decls
                .iter()
                .filter(|(_, class)| !class.type_params.is_empty())
                .map(|(name, _)| name.clone())
                .collect();
            index.supertypes = type_decls
                .into_iter()
                .map(|(name, class)| {
                    let supertypes = supertype_candidates(&name, class, &unit);
                    (name, supertypes)
                })
                .collect();
            index.functional_interfaces = functional_interface_members(&unit).into_iter().collect();
            index
        })
    }

    /// The words of a file that is not a Java file, such as a template.
    pub fn of_resource(text: &str) -> ProjectIndex {
        ProjectIndex { resource_words: words(text).map(str::to_string).collect(), ..ProjectIndex::default() }
    }

    /// The names used in any of the files.
    pub fn merge(indexes: impl IntoIterator<Item = ProjectIndex>) -> ProjectIndex {
        let mut merged = ProjectIndex::default();
        for index in indexes {
            merged.used_methods.extend(index.used_methods);
            merged.string_words.extend(index.string_words);
            merged.resource_words.extend(index.resource_words);
            merged.json_types.extend(index.json_types);
            merged.annotated_abstract_methods.extend(index.annotated_abstract_methods);
            merged.types.extend(index.types);
            merged.generic_types.extend(index.generic_types);
            merged.auto_converted.extend(index.auto_converted);
            merged.foreign_types.extend(index.foreign_types);
            merged.supertypes.extend(index.supertypes);
            merged.functional_interfaces.extend(index.functional_interfaces);
            for (merged, packages) in [
                (&mut merged.method_packages, index.method_packages),
                (&mut merged.overriding_packages, index.overriding_packages),
                (&mut merged.extending_packages, index.extending_packages),
            ] {
                for (name, package) in packages {
                    merged.entry(name).or_default().extend(package);
                }
            }
        }
        merged
    }

    /// Whether the method of the class may be called: by name, as a property of a template, or as an accessor by
    /// JSON binding.
    pub(super) fn uses_method(&self, class: &str, name: &str) -> bool {
        self.used_methods.contains(name) || self.names_outside_java(class, name)
    }

    /// Whether a string literal, a resource or JSON binding may name the method of the class.
    fn names_outside_java(&self, class: &str, name: &str) -> bool {
        let property = accessor_property(name);
        self.string_words.contains(name)
            || self.resource_words.contains(name)
            || property.as_deref().is_some_and(|p| self.resource_words.contains(p))
            || self.json_types.contains(class) && (property.is_some() || is_setter(name))
    }

    /// Whether code outside the package may call or override the method of the class: a Java file of another package
    /// calls, references or may override a method of that name, or a string literal, a resource or JSON binding may
    /// name it (see [`ProjectIndex::uses_method`]), whose package is unknown.
    pub(super) fn uses_method_outside_package(&self, class: &str, name: &str, package: &str) -> bool {
        in_other_package(&self.method_packages, name, package)
            || in_other_package(&self.overriding_packages, name, package)
            || self.names_outside_java(class, name)
    }

    /// Whether a class of the project extends a class of the simple name.
    pub(super) fn is_extended(&self, simple: &str) -> bool {
        self.extending_packages.contains_key(simple)
    }

    /// Whether a class of a Java file outside the package extends a class of the simple name.
    pub(super) fn is_extended_outside_package(&self, simple: &str, package: &str) -> bool {
        in_other_package(&self.extending_packages, simple, package)
    }

    /// Whether an annotated method without a body has the name, which a method of a class with a supertype may
    /// implement.
    pub(super) fn is_annotated_abstract_method(&self, name: &str) -> bool {
        self.annotated_abstract_methods.contains(name)
    }

    /// Whether the type of the qualified name (`a.b.Outer.Inner`) is an enum; `None` if the project declares no type of
    /// that name.
    pub(super) fn is_enum(&self, qualified: &str) -> Option<bool> {
        self.types.get(qualified).copied()
    }

    /// Whether an attribute converter with `@Converter(autoApply = true)` converts a type of the simple name.
    pub(super) fn is_auto_converted(&self, simple: &str) -> bool {
        self.auto_converted.contains(simple)
    }

    /// Whether a file that does not declare a type of that simple name mentions it, in code, a string or a comment, or
    /// a class of any file extends a class of that simple name.
    pub(super) fn is_type_used_elsewhere(&self, name: &str) -> bool {
        self.foreign_types.contains(name)
    }

    /// Whether the project declares a top-level or member type of the qualified name (`a.b.Outer.Inner`).
    pub(super) fn declares_qualified_type(&self, qualified: &str) -> bool {
        self.types.contains_key(qualified)
    }

    /// Whether the type of the qualified name (`a.b.Outer.Inner`) has type parameters; `None` if the project declares
    /// no type of that name.
    pub(super) fn is_generic(&self, qualified: &str) -> Option<bool> {
        self.types.contains_key(qualified).then(|| self.generic_types.contains(qualified))
    }

    /// The qualified names of the types the project declares with type parameters.
    pub(super) fn generic_types(&self) -> impl Iterator<Item = &str> {
        self.generic_types.iter().map(String::as_str)
    }

    /// The direct supertypes of the type of the qualified name that the project declares, each as the qualified
    /// names it may refer to, the most likely first; none if the project does not declare the type.
    pub(super) fn supertypes(&self, qualified: &str) -> &[Vec<String>] {
        self.supertypes.get(qualified).map_or(&[], Vec::as_slice)
    }

    /// The simple names of the members of the functional interface of the qualified name that the project declares;
    /// `None` if the project declares no such interface (see `names::functional_interface_members`).
    pub(super) fn functional_interface_members(&self, qualified: &str) -> Option<&[String]> {
        self.functional_interfaces.get(qualified).map(Vec::as_slice)
    }

    fn visit(&mut self, unit: &Tree, text: &str) {
        for_each_descendant(unit, &mut |tree, _| {
            if let K::Class(class) = &tree.kind
                && is_auto_applied_converter(&class.mods.annotations, text)
            {
                self.auto_converted.extend(class.implements.iter().filter_map(converted_type));
            }
            if let K::Method(method) = &tree.kind
                && method.body.is_none()
                && !method.mods.annotations.is_empty()
            {
                self.annotated_abstract_methods.insert(method.name.clone());
            }
            match &tree.kind {
                K::Literal(LitKind::String) => {
                    self.string_words.extend(words(&text[tree.start..tree.end]).map(str::to_string))
                }
                K::Method(method)
                    if annotation_names(&method.mods.annotations, text)
                        .any(|a| RESOURCE_METHOD_ANNOTATIONS.contains(&a)) =>
                {
                    let body_types = method.params.iter().filter(|p| {
                        !annotation_names(&p.mods.annotations, text).any(|a| PARAMETER_ANNOTATIONS.contains(&a))
                    });
                    for ty in method.ret.iter().map(|r| &**r).chain(body_types.filter_map(|p| p.ty.as_deref())) {
                        self.json_types.extend(type_names(&text[ty.start..ty.end]));
                    }
                }
                K::MethodInvocation { select, args, .. } if is_binding_method(select) => {
                    for arg in args {
                        if let K::MemberSelect { expr, name } = &arg.kind
                            && name == "class"
                        {
                            self.json_types.extend(type_names(&text[expr.start..expr.end]).last());
                        }
                    }
                }
                _ => {}
            }
            true
        });
    }
}

/// Whether a file of another package than `package` is recorded for the name.
fn in_other_package(packages: &HashMap<String, HashSet<String>>, name: &str, package: &str) -> bool {
    packages.get(name).is_some_and(|packages| packages.iter().any(|p| p != package))
}

/// The names of the methods of the file that may override one: those of classes with a supertype and of anonymous
/// classes.
fn overriding_methods(unit: &Tree) -> HashSet<String> {
    let mut names = HashSet::new();
    for_each_descendant(unit, &mut |tree, _| {
        let members = match &tree.kind {
            K::Class(class) if has_supertype(class) => &class.members,
            K::NewClass { body: Some(body), .. } => body,
            _ => return true,
        };
        names.extend(members.iter().filter_map(|member| match &member.kind {
            K::Method(method) if method.ret.is_some() => Some(method.name.clone()),
            _ => None,
        }));
        true
    });
    names
}

/// Whether one of the annotations is `@Converter(autoApply = true)`, by simple name.
fn is_auto_applied_converter(annotations: &[Tree], text: &str) -> bool {
    annotations.iter().any(|annotation| match &annotation.kind {
        K::Annotation { ty, args } => {
            qualified_name(ty).is_some_and(|name| simple_name(&name) == "Converter")
                && args.iter().any(|arg| {
                    matches!(&arg.kind, K::Assign { lhs, rhs, .. }
                        if matches!(&lhs.kind, K::Ident(name) if name == "autoApply")
                            && &text[rhs.start..rhs.end] == "true")
                })
        }
        _ => false,
    })
}

/// The simple name of the type that an implemented `AttributeConverter<X, Y>` converts: `X`.
fn converted_type(implemented: &Tree) -> Option<String> {
    let K::Parameterized { base, args } = &implemented.kind else { return None };
    if simple_name(&qualified_name(base)?) != "AttributeConverter" {
        return None;
    }
    Some(simple_name(&qualified_name(args.first()?)?).to_string())
}

/// The words of the file that may name a type, except the types it declares, and the classes its classes extend.
fn foreign_types(unit: &Tree, text: &str) -> HashSet<String> {
    let mut declared = HashSet::new();
    for_each_descendant(unit, &mut |tree, _| {
        if let K::Class(class) = &tree.kind {
            declared.insert(class.name.as_str());
        }
        true
    });
    let mut foreign: HashSet<String> = type_names(text).filter(|name| !declared.contains(name.as_str())).collect();
    // A class extending one of the same simple name extends a class of another package.
    foreign.extend(extended_class_names(unit));
    foreign
}

/// The property of a getter as templates name it: `name` for `getName` and `isName`.
fn accessor_property(name: &str) -> Option<String> {
    let rest = name.strip_prefix("get").or_else(|| name.strip_prefix("is"))?;
    let mut chars = rest.chars();
    let first = chars.next().filter(char::is_ascii_uppercase)?;
    Some(first.to_ascii_lowercase().to_string() + chars.as_str())
}

fn is_setter(name: &str) -> bool {
    name.strip_prefix("set").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

fn is_binding_method(select: &Tree) -> bool {
    match &select.kind {
        K::Ident(name) | K::MemberSelect { name, .. } => BINDING_METHODS.contains(&name.as_str()),
        _ => false,
    }
}

/// The simple names of annotations.
pub(super) fn annotation_names<'a>(annotations: &'a [Tree], text: &'a str) -> impl Iterator<Item = &'a str> {
    annotations.iter().filter_map(move |a| match &a.kind {
        K::Annotation { ty, .. } => {
            let name = &text[ty.start..ty.end];
            Some(simple_name(name))
        }
        _ => None,
    })
}

/// The names in a type that may be classes, such as `List` and `Dto` in `Uni<List<Dto>>`.
fn type_names(ty: &str) -> impl Iterator<Item = String> + '_ {
    words(ty).filter(|w| w.starts_with(|c: char| c.is_ascii_uppercase())).map(str::to_string)
}

/// The Java identifiers in a text.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$'))
}
