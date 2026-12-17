//! J001: an enum attribute persisted by its ordinal (GitHub issue #31). Reordering the constants, or adding one in
//! between, silently changes what the stored numbers mean, so enum attributes should be stored by name:
//!
//! ```java
//! @Entity
//! class Payment {
//!     PaymentType type;                          // reported: stored as ordinal
//!     @Enumerated(EnumType.ORDINAL) Status s;    // reported
//!     @Enumerated(EnumType.STRING) Status ok;
//!     @Convert(converter = X.class) Status c;
//! }
//! ```
//!
//! Checked are the fields of classes annotated with `@Entity`, `@Embeddable` or `@MappedSuperclass` (Jakarta
//! Persistence or `javax.persistence`), and the components of records annotated with `@Embeddable`. Reported is
//! `@Enumerated` without argument or with `ORDINAL` (`EnumType.ORDINAL`, a static import, or as `value = …`), whatever
//! the attribute's type. An attribute without `@Enumerated` is reported if its type is known to be an enum, and so is
//! an `@ElementCollection` of a collection with an enum type argument (`Set<Role>`, not a `Map`). A type is known to
//! be an enum if it is declared as one in the file, in the project (the type names of all files, as B285 reads them:
//! only `jtk lint`, `jtk check` and `jtk` know them, not the language server), or is one of the common JDK enums
//! (`DayOfWeek`, `Month`, `ChronoUnit`, `TimeUnit`, `RoundingMode`, ...). The written type is resolved as javac does:
//! the member types of the class and of the classes around it (innermost first, inherited ones not), the top-level
//! types of the file, single-type imports, the file's package, on-demand imports and `java.lang`, in this order. A
//! type that cannot be resolved is not reported.
//!
//! Not reported: static and `transient` fields, attributes annotated with `@Transient`, `@Convert` or Hibernate's
//! `@Type`, `@JdbcType` and `@JdbcTypeCode`, which map the value themselves; attributes without `@Enumerated` whose type an attribute converter
//! with `@Converter(autoApply = true)` in the project converts (matched by the type's simple name); and classes with
//! property access, whose mapping annotations are on the getters: annotated with `@Access(AccessType.PROPERTY)`, or
//! declaring `@Id` or `@EmbeddedId` on a method. Getters are not checked.
//!
//! Unsafe fix, as it changes the stored format and the existing rows need migrating: add `@Enumerated(EnumType.STRING)`
//! (with the imports, in the package of Jakarta Persistence that the file uses), or make the `@Enumerated` argument
//! `STRING`.

use super::shared::{constant_name, has_persistence_annotation, namespace, persistence_annotation, persistent_type};
use crate::lint::class_reference::class_name;
use crate::lint::names::{
    annotation_argument, declared_types, has_annotation, imports, package_name, qualified_name, simple_name,
    type_import,
};
use crate::lint::project::ProjectIndex;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassDecl, ClassKind, K, Modifier, Tree, VarDecl};

/// The annotations of attributes that are not persisted, or whose values are mapped otherwise than as enums.
const SKIPPED: &[&str] = &[
    "jakarta.persistence.Transient",
    "javax.persistence.Transient",
    "jakarta.persistence.Convert",
    "javax.persistence.Convert",
    "org.hibernate.annotations.Type",
    "org.hibernate.annotations.JdbcType",
    "org.hibernate.annotations.JdbcTypeCode",
];

/// The enums of the JDK that entities may use as attribute types, by qualified name.
const JDK_ENUMS: &[&str] = &[
    "java.time.DayOfWeek",
    "java.time.Month",
    "java.time.temporal.ChronoUnit",
    "java.time.temporal.ChronoField",
    "java.time.format.TextStyle",
    "java.time.format.FormatStyle",
    "java.util.concurrent.TimeUnit",
    "java.math.RoundingMode",
    "java.sql.JDBCType",
    "java.text.Normalizer.Form",
    "java.util.Locale.Category",
];

const MESSAGE: &str =
    "is persisted by its ordinal, which reordering the constants changes: use @Enumerated(EnumType.STRING)";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    let annotations = &class.mods.annotations;
    if persistent_type(annotations, unit).is_none()
        || !matches!(class.kind, ClassKind::Class | ClassKind::Record)
        || has_property_access(class, unit)
    {
        return;
    }
    let types = Types::new(unit, scopes(class, context), context.project);
    let checker = Checker { unit, context, types, namespace: namespace(annotations, unit) };
    for member in &class.members {
        let K::Vars(vars) = &member.kind else { continue };
        for (i, var) in vars.iter().enumerate() {
            if !var.mods.has(Modifier::Static) && !var.mods.has(Modifier::Transient) {
                // The fix annotates the whole declaration, so only its first variable gets it.
                diagnostics.extend(checker.check(var, member.start, i == 0));
            }
        }
    }
    if class.kind == ClassKind::Record {
        for component in &class.record_components {
            diagnostics.extend(checker.check(component, component.start, true));
        }
    }
}

/// The qualified names of the class and of the classes around it, innermost first: the scopes whose member types the
/// class's attribute types may name.
fn scopes(class: &ClassDecl, context: &Context) -> Vec<String> {
    let mut scope = package_name(context.ancestors[0]);
    let names = context.ancestors.iter().filter_map(|t| match &t.kind {
        K::Class(outer) => Some(outer.name.as_str()),
        _ => None,
    });
    let mut scopes: Vec<String> = names
        .chain([class.name.as_str()])
        .map(|name| {
            scope = if scope.is_empty() { name.to_string() } else { format!("{scope}.{name}") };
            scope.clone()
        })
        .collect();
    scopes.reverse();
    scopes
}

/// Whether the class maps its attributes through getters: it is annotated with `@Access(AccessType.PROPERTY)`, or a
/// method has `@Id` or `@EmbeddedId`.
fn has_property_access(class: &ClassDecl, unit: &Tree) -> bool {
    let access = persistence_annotation(&class.mods.annotations, "Access", unit)
        .and_then(|a| annotation_argument(a, "value"))
        .and_then(constant_name);
    access == Some("PROPERTY")
        || class.members.iter().any(|member| match &member.kind {
            K::Method(method) => {
                ["Id", "EmbeddedId"].iter().any(|name| has_persistence_annotation(&method.mods.annotations, name, unit))
            }
            _ => false,
        })
}

struct Checker<'a, 't> {
    unit: &'t Tree,
    context: &'a Context<'t>,
    types: Types<'t>,
    /// The package of Jakarta Persistence of the annotations the fix adds.
    namespace: &'static str,
}

impl Checker<'_, '_> {
    /// The violation of the attribute declared by `var`, whose declaration starts at `start`, if any; with a fix if
    /// `with_fix`.
    fn check(&self, var: &VarDecl, start: usize, with_fix: bool) -> Option<Diagnostic> {
        let annotations = &var.mods.annotations;
        if has_annotation(annotations, SKIPPED, self.unit) {
            return None;
        }
        let fix = match persistence_annotation(annotations, "Enumerated", self.unit) {
            Some(enumerated) => self.ordinal_fix(enumerated)?,
            None if self.has_enum_type(var) => self.annotation_fix(start),
            None => return None,
        };
        let message = format!("Enum attribute '{}' {MESSAGE}", var.name);
        let diagnostic = Diagnostic::new(Rule::OrdinalEnumAttribute, var.name_pos, message);
        Some(if with_fix { diagnostic.with_unsafe_fix(fix) } else { diagnostic })
    }

    /// Whether the attribute is an enum, or an element collection of enums, and no converter applies to it.
    fn has_enum_type(&self, var: &VarDecl) -> bool {
        let Some(mut ty) = var.ty.as_deref() else { return false };
        if has_persistence_annotation(&var.mods.annotations, "ElementCollection", self.unit) {
            match &ty.kind {
                K::Parameterized { args, .. } if args.len() == 1 => ty = &args[0],
                _ => return false,
            }
        }
        let Some(name) = qualified_name(ty) else { return false };
        let auto_converted = self.context.project.is_some_and(|p| p.is_auto_converted(simple_name(&name)));
        !matches!(ty.kind, K::Primitive(_)) && !auto_converted && self.types.is_enum(&name)
    }

    /// The fix of an `@Enumerated` annotation that persists the ordinal: without argument it gets `EnumType.STRING`,
    /// and its argument `ORDINAL` becomes `STRING`. `None` if the annotation persists the name or its argument is not
    /// a constant of `EnumType`.
    fn ordinal_fix(&self, enumerated: &Tree) -> Option<Vec<Edit>> {
        let K::Annotation { ty, .. } = &enumerated.kind else { return None };
        let mut edits = Vec::new();
        match annotation_argument(enumerated, "value") {
            None => {
                let enum_type = self.class_name("EnumType", &mut edits);
                edits.push(Edit::new(ty.end..enumerated.end, format!("({enum_type}.STRING)")));
            }
            Some(value) if constant_name(value) != Some("ORDINAL") => return None,
            Some(value) if matches!(value.kind, K::MemberSelect { .. }) => {
                edits.push(Edit::new(value.end - "ORDINAL".len()..value.end, "STRING"));
            }
            Some(value) => {
                let enum_type = self.class_name("EnumType", &mut edits);
                edits.push(Edit::new(value.start..value.end, format!("{enum_type}.STRING")));
            }
        }
        Some(edits)
    }

    /// The fix that annotates the attribute starting at `start` with `@Enumerated(EnumType.STRING)`, on a line of its
    /// own if the attribute starts its line.
    fn annotation_fix(&self, start: usize) -> Vec<Edit> {
        let mut edits = Vec::new();
        let enum_type = self.class_name("EnumType", &mut edits);
        let enumerated = self.class_name("Enumerated", &mut edits);
        let text = self.context.text;
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let indentation = &text[line_start..start];
        let separator = if indentation.trim().is_empty() { format!("\n{indentation}") } else { " ".to_string() };
        let mut fix = merge_imports(edits, text);
        fix.push(Edit::new(start..start, format!("@{enumerated}({enum_type}.STRING){separator}")));
        fix
    }

    /// How the fix refers to the class of Jakarta Persistence, with the edit that imports it pushed to `edits` if
    /// needed.
    fn class_name(&self, simple: &str, edits: &mut Vec<Edit>) -> String {
        let qualified = format!("{}.{simple}", self.namespace);
        class_name(self.unit, &qualified, self.context, edits).to_string()
    }
}

/// The import edits, in the order of the imported names, with those that rewrite the same import merged into one, so
/// that both imports are added in the same round. Each edit puts its import before or after the import's text.
fn merge_imports(edits: Vec<Edit>, text: &str) -> Vec<Edit> {
    let mut merged: Vec<Edit> = Vec::new();
    for edit in edits {
        let Some(earlier) = merged.iter_mut().find(|m| m.range == edit.range) else {
            merged.push(edit);
            continue;
        };
        let import = &text[edit.range.clone()];
        earlier.replacement = match edit.replacement.strip_prefix(import) {
            Some(after) => format!("{}{after}", earlier.replacement),
            None => format!("{}{}", &earlier.replacement[..earlier.replacement.len() - import.len()], edit.replacement),
        };
    }
    merged
}

/// Resolves type names written in a file to tell whether they are enums.
struct Types<'t> {
    unit: &'t Tree,
    package: String,
    /// The qualified names of the checked class and of the classes around it, innermost first.
    scopes: Vec<String>,
    /// The types the file declares, by qualified name, and whether each is an enum.
    declared: Vec<(String, bool)>,
    project: Option<&'t ProjectIndex>,
}

impl<'t> Types<'t> {
    fn new(unit: &'t Tree, scopes: Vec<String>, project: Option<&'t ProjectIndex>) -> Types<'t> {
        let declared = declared_types(unit).into_iter().map(|(name, kind)| (name, kind == ClassKind::Enum)).collect();
        Types { unit, package: package_name(unit), scopes, declared, project }
    }

    /// Whether the type written as `name` (`Status`, `Outer.Inner` or `a.b.Status`) is known to be an enum.
    fn is_enum(&self, name: &str) -> bool {
        if name.contains('.')
            && let Some(is_enum) = self.known_enum(name)
        {
            return is_enum;
        }
        let (first, rest) = match name.split_once('.') {
            Some((first, rest)) => (first, Some(rest)),
            None => (name, None),
        };
        let Some(outer) = self.resolve(first) else { return false };
        let qualified = rest.map_or_else(|| outer.clone(), |rest| format!("{outer}.{rest}"));
        self.known_enum(&qualified) == Some(true)
    }

    /// Whether the type of the qualified name is an enum; `None` if it is not known.
    fn known_enum(&self, qualified: &str) -> Option<bool> {
        let declared = self.declared.iter().find(|(name, _)| name == qualified).map(|(_, is_enum)| *is_enum);
        declared
            .or_else(|| self.project.and_then(|p| p.is_enum(qualified)))
            .or_else(|| JDK_ENUMS.contains(&qualified).then_some(true))
    }

    /// The qualified name of the type that the simple name refers to: a member type of the checked class or of a
    /// class around it, a top-level type of the file, a single-type import, or else the first known type of the file's
    /// package, of an on-demand import, or of `java.lang`.
    fn resolve(&self, simple: &str) -> Option<String> {
        let qualify =
            |package: &str| if package.is_empty() { simple.to_string() } else { format!("{package}.{simple}") };
        let in_file = self.scopes.iter().map(String::as_str).chain([self.package.as_str()]).map(qualify);
        if let Some(declared) = in_file.into_iter().find(|name| self.declared.iter().any(|(d, _)| d == name)) {
            return Some(declared);
        }
        let type_imports: Vec<(String, bool)> = imports(self.unit).iter().filter_map(type_import).collect();
        if let Some((name, _)) = type_imports.iter().find(|(name, on_demand)| !on_demand && simple_name(name) == simple)
        {
            return Some(name.clone());
        }
        let on_demand = type_imports.iter().filter(|(_, on_demand)| *on_demand).map(|(name, _)| name.as_str());
        std::iter::once(self.package.as_str())
            .chain(on_demand)
            .chain(["java.lang"])
            .map(qualify)
            .find(|candidate| self.known_enum(candidate).is_some())
    }
}
