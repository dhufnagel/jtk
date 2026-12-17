//! Type names as the file writes them, resolved without a classpath: qualified and simple names, the file's package
//! and imports, the types it declares, and whether a written type or annotation names a given class, either strictly
//! through the imports ([`names_type`]) or Checkstyle-style for the classes that rule options list
//! ([`has_annotation`]); `@Override` is matched by its written name alone ([`has_override`],
//! [`has_plain_or_java_lang_override`]).

use crate::lint::tree::{Context, for_each_descendant};
use jtk_parser::ast::{ClassDecl, ClassKind, K, Mods, Tree, VarDecl};

/// The qualified name of a type, package, annotation or name expression without type arguments and annotations
/// (`a.b.C<D>` is `a.b.C`, an import's `a.b.*` is `a.b.*`, `A.this` is `A.this`), or the name of a primitive type;
/// `None` for other trees, such as array types and qualifiers that are not names (`f().g`).
pub(in crate::lint) fn qualified_name(tree: &Tree) -> Option<String> {
    match &tree.kind {
        K::Ident(name) | K::Primitive(name) => Some(name.clone()),
        K::MemberSelect { expr, name } => Some(format!("{}.{name}", qualified_name(expr)?)),
        K::Parameterized { base, .. } | K::Annotated { base, .. } => qualified_name(base),
        _ => None,
    }
}

/// The simple names of the classes that the classes of the compilation unit, at any depth, extend.
pub(in crate::lint) fn extended_class_names(unit: &Tree) -> Vec<String> {
    let mut extended = Vec::new();
    for_each_descendant(unit, &mut |tree, _| {
        if let K::Class(class) = &tree.kind
            && let Some(name) = class.extends.as_deref().and_then(qualified_name)
        {
            extended.push(simple_name(&name).to_string());
        }
        true
    });
    extended
}

/// The last segment of a qualified name.
pub(in crate::lint) fn simple_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The package a compilation unit declares, or `""`.
pub(in crate::lint) fn package_name(unit: &Tree) -> String {
    match &unit.kind {
        K::CompilationUnit { package: Some((_, name)), .. } => qualified_name(name).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The imports of the compilation unit.
pub(in crate::lint) fn imports(unit: &Tree) -> &[Tree] {
    match &unit.kind {
        K::CompilationUnit { imports, .. } => imports,
        _ => &[],
    }
}

/// The name a non-static import imports, and whether it is on demand: `import a.b.*;` imports `a.b` on demand.
pub(in crate::lint) fn type_import(import: &Tree) -> Option<(String, bool)> {
    let K::Import { is_static: false, name } = &import.kind else { return None };
    match &name.kind {
        K::MemberSelect { expr, name } if name == "*" => Some((qualified_name(expr)?, true)),
        _ => Some((qualified_name(name)?, false)),
    }
}

/// Whether the file declares a class or type parameter named `simple` anywhere.
pub(in crate::lint) fn declares_type(unit: &Tree, simple: &str) -> bool {
    let mut found = false;
    for_each_descendant(unit, &mut |tree, _| {
        found |= match &tree.kind {
            K::Class(class) => class.name == simple,
            K::TypeParameter { name, .. } => name == simple,
            _ => false,
        };
        !found
    });
    found
}

/// Whether the simple name `simple` refers to the type `qualified` through the file's imports: it is imported by a
/// single-type import, or by an on-demand import of its package while no other type of that name is imported or
/// declared in the file.
pub(in crate::lint) fn imports_type(unit: &Tree, simple: &str, qualified: &str) -> bool {
    let Some((package, last)) = qualified.rsplit_once('.') else { return false };
    if last != simple {
        return false;
    }
    let mut single = None;
    let mut on_demand = false;
    for (name, is_on_demand) in imports(unit).iter().filter_map(type_import) {
        if is_on_demand {
            on_demand |= name == package;
        } else if simple_name(&name) == simple {
            single = Some(name);
        }
    }
    match single {
        Some(name) => name == qualified,
        None => on_demand && !declares_type(unit, simple),
    }
}

/// Whether the type or qualifier `tree` names the type `qualified`, by its qualified name or by an imported simple
/// name. A type of `java.lang` or of the file's package counts by its simple name only when imported.
pub(in crate::lint) fn names_type(tree: &Tree, qualified: &str, unit: &Tree) -> bool {
    match &tree.kind {
        K::Ident(simple) => imports_type(unit, simple, qualified),
        K::MemberSelect { .. } => qualified_name(tree).is_some_and(|name| name == qualified),
        K::Parameterized { base, .. } | K::Annotated { base, .. } => names_type(base, qualified, unit),
        _ => false,
    }
}

/// Whether the qualifier is `String` or `java.lang.String`, and `String` is not declared or imported in the file.
pub(in crate::lint) fn is_java_lang_string(tree: &Tree, unit: &Tree) -> bool {
    is_java_lang_type(tree, "java.lang.String", unit)
}

/// Whether the type or qualifier names the `java.lang` type `qualified`: by its qualified name, or by its simple name
/// when the file neither declares nor imports another type of that name.
pub(in crate::lint) fn is_java_lang_type(tree: &Tree, qualified: &str, unit: &Tree) -> bool {
    match &tree.kind {
        K::Ident(name) => {
            simple_name(qualified) == name && !declares_type(unit, name) && !imports_simple_name(unit, name)
        }
        K::MemberSelect { .. } => names_type(tree, qualified, unit),
        K::Parameterized { base, .. } | K::Annotated { base, .. } => is_java_lang_type(base, qualified, unit),
        _ => false,
    }
}

/// Whether the modifiers have an annotation naming the type `qualified`, resolved like [`names_type`]: a simple name
/// counts only when imported. Unlike [`has_annotation`], which takes a simple name for the listed type unless a
/// single-type import names another one.
pub(in crate::lint) fn has_annotation_of_type(mods: &Mods, qualified: &str, unit: &Tree) -> bool {
    mods.annotations.iter().any(|a| matches!(&a.kind, K::Annotation { ty, .. } if names_type(ty, qualified, unit)))
}

/// Whether a single-type import imports a type named `simple`.
pub(in crate::lint) fn imports_simple_name(unit: &Tree, simple: &str) -> bool {
    imports(unit).iter().filter_map(type_import).any(|(name, on_demand)| !on_demand && simple_name(&name) == simple)
}

/// The qualified names of the single-type imports (not `a.*`), static ones included.
pub(in crate::lint) fn single_type_imports(unit: &Tree) -> impl Iterator<Item = String> + '_ {
    imports(unit).iter().filter_map(|import| match &import.kind {
        K::Import { name, .. } if !matches!(&name.kind, K::MemberSelect { name, .. } if name == "*") => {
            qualified_name(name)
        }
        _ => None,
    })
}

/// Whether one of the annotations is one of the names, qualified (`jakarta.persistence.Entity`). As in Checkstyle, an
/// annotation matches by its qualified name, or by its simple name unless a single-type import of the compilation
/// unit names another type so.
///
/// This is looser than the PMD-style matching of A010's test annotations, which needs the qualified name or a
/// single-type import, and stricter than the rules that match well-known annotations by simple name alone (such as
/// `@Override`): it serves the options that list annotations by qualified name, whose simple names may clash.
pub(in crate::lint) fn has_annotation<S: AsRef<str>>(annotations: &[Tree], names: &[S], unit: &Tree) -> bool {
    annotations.iter().any(|annotation| match &annotation.kind {
        K::Annotation { ty, .. } => refers_to_one_of(ty, names, unit),
        _ => false,
    })
}

/// Whether one of the annotations is the configured annotation `configured`, given by simple or qualified name: a
/// simple name (`VisibleForTesting`) matches every annotation of that simple name, written simply or qualified; a
/// qualified name (`com.google.common.annotations.VisibleForTesting`) matches as in [`has_annotation`].
pub(in crate::lint) fn has_configured_annotation(annotations: &[Tree], configured: &str, unit: &Tree) -> bool {
    annotations.iter().any(|annotation| match &annotation.kind {
        K::Annotation { ty, .. } if configured.contains('.') => refers_to_one_of(ty, &[configured], unit),
        K::Annotation { ty, .. } => qualified_name(ty).is_some_and(|name| simple_name(&name) == configured),
        _ => false,
    })
}

/// Whether the type, as written, refers to one of the names (qualified): by its qualified name, or by its simple name
/// unless a single-type import of the compilation unit names another type so.
pub(in crate::lint) fn refers_to_one_of<S: AsRef<str>>(ty: &Tree, names: &[S], unit: &Tree) -> bool {
    let name = qualified_name(ty).unwrap_or_default();
    is_one_of(&name, names)
        || (names.iter().any(|n| simple_name(n.as_ref()) == name) && !imports_other_type(&name, names, unit))
}

/// Whether the annotation type, as written, is the annotation that a rule option names by simple or qualified name.
/// A simple name (`Scheduled`) matches any annotation of that simple name, qualified or not; a qualified name
/// (`io.quarkus.scheduler.Scheduled`) matches as in [`refers_to_one_of`]: by the qualified name, or by the simple name
/// unless a single-type import names another type so.
pub(in crate::lint) fn is_configured_annotation(ty: &Tree, configured: &str, unit: &Tree) -> bool {
    if configured.contains('.') {
        refers_to_one_of(ty, &[configured], unit)
    } else {
        qualified_name(ty).is_some_and(|name| simple_name(&name) == configured)
    }
}

/// The argument of the annotation named `name`, or for `value` also its single unnamed argument (`@A(x)`). `None`
/// without one.
pub(in crate::lint) fn annotation_argument<'t>(annotation: &'t Tree, name: &str) -> Option<&'t Tree> {
    let K::Annotation { args, .. } = &annotation.kind else { return None };
    args.iter().find_map(|arg| match &arg.kind {
        K::Assign { lhs, rhs, .. } => matches!(&lhs.kind, K::Ident(n) if n == name).then_some(&**rhs),
        _ => (name == "value").then_some(arg),
    })
}

/// Whether the type, as written, refers to one of the names, each simple or qualified: a simple name (`Path`) matches
/// every type of that simple name, however written (`Path`, `jakarta.ws.rs.Path`), a qualified one as in
/// [`refers_to_one_of`]. Type arguments do not matter.
pub(in crate::lint) fn refers_to_simple_or_qualified<S: AsRef<str>>(ty: &Tree, names: &[S], unit: &Tree) -> bool {
    let written = qualified_name(ty).unwrap_or_default();
    names.iter().any(|name| match name.as_ref() {
        simple if !simple.contains('.') => simple_name(&written) == simple,
        qualified => refers_to_one_of(ty, &[qualified], unit),
    })
}

/// Whether the compilation unit imports a type with the simple name other than the names.
fn imports_other_type<S: AsRef<str>>(simple: &str, names: &[S], unit: &Tree) -> bool {
    single_type_imports(unit).any(|name| simple_name(&name) == simple && !is_one_of(&name, names))
}

fn is_one_of<S: AsRef<str>>(name: &str, names: &[S]) -> bool {
    names.iter().any(|n| n.as_ref() == name)
}

/// Whether one of the parameters has one of the types, qualified (`jakarta.interceptor.InvocationContext`), matched
/// as `has_annotation` matches annotations. Type arguments do not matter; arrays and varargs do not match.
pub(in crate::lint) fn has_parameter_type(params: &[VarDecl], names: &[String], unit: &Tree) -> bool {
    params.iter().filter_map(|param| param.ty.as_deref()).any(|ty| match &ty.kind {
        K::ArrayType { .. } => false,
        _ => refers_to_one_of(ty, names, unit),
    })
}

/// Whether the modifiers have `@Override`, matched by simple name: `@com.acme.Override` counts too.
pub(in crate::lint) fn has_override(mods: &Mods) -> bool {
    mods.annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => match &ty.kind {
            K::Ident(name) | K::MemberSelect { name, .. } => name == "Override",
            _ => false,
        },
        _ => false,
    })
}

/// Whether the modifiers have `@Override` written as `Override` or `java.lang.Override`: unlike [`has_override`],
/// `@com.acme.Override` does not count, while a simple `Override` is taken for `java.lang`'s without looking at the
/// imports.
pub(in crate::lint) fn has_plain_or_java_lang_override(mods: &Mods) -> bool {
    mods.annotations.iter().any(|a| match &a.kind {
        K::Annotation { ty, .. } => matches!(qualified_name(ty).as_deref(), Some("Override" | "java.lang.Override")),
        _ => false,
    })
}

/// The top-level and member types the compilation unit declares, by qualified name (`a.b.Outer.Inner`), with their
/// kinds. Local and anonymous classes are left out.
pub(in crate::lint) fn declared_types(unit: &Tree) -> Vec<(String, ClassKind)> {
    declared_type_decls(unit).into_iter().map(|(name, class)| (name, class.kind)).collect()
}

/// The top-level and member types the compilation unit declares, by qualified name (`a.b.Outer.Inner`), with their
/// declarations. Local and anonymous classes are left out.
pub(in crate::lint) fn declared_type_decls(unit: &Tree) -> Vec<(String, &ClassDecl)> {
    fn visit<'u>(types: &'u [Tree], prefix: &str, found: &mut Vec<(String, &'u ClassDecl)>) {
        for tree in types {
            if let K::Class(class) = &tree.kind {
                let name = if prefix.is_empty() { class.name.clone() } else { format!("{prefix}.{}", class.name) };
                visit(&class.members, &name, found);
                found.push((name, class));
            }
        }
    }
    let mut found = Vec::new();
    if let K::CompilationUnit { types, .. } = &unit.kind {
        visit(types, &package_name(unit), &mut found);
    }
    found
}

/// Whether a file named after the simple type name is next to the checked file, so that the name may refer to a type
/// of the file's package, which takes precedence over on-demand imports and `java.lang`.
pub(in crate::lint) fn has_sibling_type_file(context: &Context, simple: &str) -> bool {
    let sibling = context.path.and_then(|p| p.parent()).map(|dir| dir.join(format!("{simple}.java")));
    sibling.is_some_and(|file| file.exists())
}

/// Whether the annotation, as written, is the annotation `configured` of a rule option, given by simple or qualified
/// name. A simple name matches every annotation of that simple name, whatever its package (`Entity` matches
/// `@Entity` and `@jakarta.persistence.Entity`). A qualified name matches as in [`names_type`] (written qualified, or
/// with an imported simple name), and also with a simple name of the file's own package that no single-type import
/// hides, or with a nested name such as `@Outer.Inner` whose first segment resolves so. A written name with a
/// lowercase first segment is taken for a qualified one (`@b.Foo` is package `b`). Unlike [`has_annotation`], which
/// takes qualified names only and matches a simple name unless a single-type import names another type.
pub(in crate::lint) fn annotation_matches_configured_name(annotation: &Tree, configured: &str, unit: &Tree) -> bool {
    let K::Annotation { ty, .. } = &annotation.kind else { return false };
    let Some(written) = qualified_name(ty) else { return false };
    if !configured.contains('.') {
        return simple_name(&written) == configured;
    }
    if names_type(ty, configured, unit) {
        return true;
    }
    let Some(prefix) = configured.strip_suffix(written.as_str()).and_then(|p| p.strip_suffix('.')) else {
        return false;
    };
    let first = written.split('.').next().unwrap_or(&written);
    let names_type_first = first.starts_with(|c: char| c.is_uppercase());
    names_type_first
        && (imports_type(unit, first, &format!("{prefix}.{first}"))
            || (prefix == package_name(unit) && !imports_simple_name(unit, first)))
}

/// The qualified names that a type name written in the compilation unit (`C`, `Outer.Inner`, `a.b.C`) may refer to,
/// without a classpath, the most likely first, where `scope` is the qualified name of the type it is written in
/// (`a.b.Outer.Inner`). A name starting with a lowercase package is taken as written. A simple name, or the first
/// segment of a qualified one, names a member type of an enclosing type of `scope` (the innermost first), a
/// top-level type of the file, or a type imported by a single-type import, in this order; otherwise it may be a type
/// of the file's package, of a package imported on demand, or of `java.lang`, in this order, and also a type this
/// does not see: an inherited member type, a local class, or a type imported by a static import.
pub(in crate::lint) fn type_name_candidates(written: &str, scope: &str, unit: &Tree) -> Vec<String> {
    let (first, rest) = match written.split_once('.') {
        Some((first, rest)) => (first, format!(".{rest}")),
        None => (written, String::new()),
    };
    if !rest.is_empty() && first.starts_with(|c: char| c.is_lowercase()) {
        return vec![written.to_string()];
    }
    let package = package_name(unit);
    let declared: Vec<String> = declared_types(unit).into_iter().map(|(name, _)| name).collect();
    let enclosing = std::iter::successors(scope.rsplit_once('.').map(|(outer, _)| outer), |outer| {
        outer.rsplit_once('.').map(|(outer, _)| outer)
    })
    .take_while(|outer| declared.iter().any(|name| name == outer));
    let top_level = std::iter::once(package.as_str()).filter(|p| !p.is_empty());
    let in_scope = enclosing.chain(top_level).map(|outer| format!("{outer}.{first}"));
    let mut in_scope = in_scope.chain(package.is_empty().then(|| first.to_string()));
    if let Some(name) = in_scope.find(|name| declared.contains(name)) {
        return vec![format!("{name}{rest}")];
    }
    let single =
        imports(unit).iter().filter_map(type_import).find(|(name, on_demand)| !on_demand && simple_name(name) == first);
    if let Some((name, _)) = single {
        return vec![format!("{name}{rest}")];
    }
    let mut candidates = vec![if package.is_empty() { written.to_string() } else { format!("{package}.{written}") }];
    let on_demand = imports(unit).iter().filter_map(type_import).filter(|(_, on_demand)| *on_demand);
    candidates.extend(on_demand.map(|(package, _)| format!("{package}.{written}")));
    candidates.push(format!("java.lang.{written}"));
    candidates
}

/// The candidates of [`type_name_candidates`] for each direct supertype of the class of the qualified name `name`:
/// the class it extends, the interfaces it implements or, for an interface, those it extends.
pub(in crate::lint) fn supertype_candidates(name: &str, class: &ClassDecl, unit: &Tree) -> Vec<Vec<String>> {
    let supertypes = class.extends.as_deref().into_iter().chain(&class.implements);
    supertypes.filter_map(qualified_name).map(|written| type_name_candidates(&written, name, unit)).collect()
}
