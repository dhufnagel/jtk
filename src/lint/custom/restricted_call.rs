//! X001: calls of configured methods and constructors outside the files allowed to make them, for conventions such as
//! "read the time only through one clock abstraction", "create ids through one factory" or "use one family of log
//! methods" (GitHub issue #22), which otherwise need ArchUnit or Error Prone's `@RestrictedApi`.
//!
//! The option `calls` lists entries `{ name, allowed-in, message }`; the first entry that matches a call and does not
//! allow it in the checked file is reported at the call:
//! - `name`: a qualified method, `java.lang.System.currentTimeMillis`, or a constructor, `new java.util.Date`, where
//!   `*` matches any part of one segment between dots: `java.time.Clock.system*` matches `systemUTC` and
//!   `systemDefaultZone`, `io.quarkus.logging.Log.*f` matches `infof`, `new java.util.*` every constructor of a class
//!   of `java.util`. Nested types are written with dots (`java.util.Map.Entry.comparingByKey`). Anything else, such as
//!   a method without its class, is an error of the configuration.
//! - `allowed-in`: globs of the files that may make the call, as in `exclude` (`*` does not match `/`, `**` matches
//!   any directories), matched against the file's path and each of its tails: `**/time/TimeSource.java`,
//!   `**/id/**`, or `src/main/java/com/acme/Ids.java` wherever the project is. A file whose path is unknown (standard
//!   input) is never allowed. An invalid glob is an error of the configuration.
//! - `message`: why the call is restricted or what to call instead, as in `Call of 'java.time.Clock.systemUTC' is
//!   restricted: read the time through TimeSource`; without it, the message ends after `is restricted`.
//!
//! Resolved without a classpath, from the file alone:
//! - static calls and method references on a type written by its qualified name (`java.util.UUID.randomUUID()`) or a
//!   simple name: a type declared in the file (member and top-level types, which shadow all others), a single-type
//!   import, a type of the file's package with a file next to the checked one, and otherwise each of `java.lang`, the
//!   file's package and the packages imported on demand. `Map.Entry.comparingByKey()` resolves `Map` so.
//! - unqualified calls through static imports (`import static java.util.UUID.randomUUID;`, or on demand with
//!   `.*`), unless a class enclosing the call declares a method of that name.
//! - constructors in `new` expressions, also of anonymous classes (`new TimerTask() {…}` calls `TimerTask`'s), and
//!   constructor references (`Date::new`).
//! - instance calls and method references on a local variable, parameter or field declared in the file with an
//!   explicit type (`Clock clock; clock.millis()` is `java.time.Clock.millis`), matched against the declared type
//!   only, not its supertypes.
//!
//! Not resolved: instance calls on other expressions (`this.clock.millis()`, `clock().millis()`, chained calls), on
//! variables declared with `var`, lambda parameters without a type and fields inherited from a supertype, methods
//! inherited from a supertype or reached through an instance of a subtype, qualified `outer.new Inner()`, and types
//! declared in other files of the package when another file next to the checked one is missing (as with stdin).
//!
//! Related: B148 reports `LocalDate.now()` and the other `now()` factories without a `Clock` or zone, with a fix that
//! can call a configured time source; X001 forbids calls of any method, such as `java.time.LocalDate.now`,
//! `java.time.Clock.system*` or `java.lang.System.currentTimeMillis`, outside the files of that time source. I002
//! forbids imports, not calls. Without `calls` entries, the rule reports nothing; it is not in the default set.

use std::path::Path;

use crate::lint::names::{
    declared_types, declares_type, imports, package_name, qualified_name, simple_name, type_import,
};
use crate::lint::options::RestrictedCallEntry;
use crate::lint::testing::shared::declared_type;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let calls = &context.options.restricted_call.calls;
    if calls.is_empty() {
        return;
    }
    let candidates = called_names(tree, context);
    let restricted = calls.iter().find_map(|entry| {
        let name = candidates.iter().find(|name| entry.name.matches(name))?;
        (!is_allowed(entry, context.path)).then_some((entry, name))
    });
    if let Some((entry, name)) = restricted {
        let message = match &entry.message {
            Some(message) => format!("Call of '{name}' is restricted: {message}"),
            None => format!("Call of '{name}' is restricted"),
        };
        diagnostics.push(Diagnostic::new(Rule::RestrictedCall, tree.start, message));
    }
}

fn is_allowed(entry: &RestrictedCallEntry, path: Option<&Path>) -> bool {
    path.is_some_and(|path| entry.allowed_in.matches(path))
}

/// The names the call, constructor call or method reference may call, as qualified methods (`a.B.m`) or
/// constructors (`new a.B`): one if it is resolved, several if its type may be in one of several packages.
fn called_names(tree: &Tree, context: &Context) -> Vec<String> {
    let Some(unit) = context.ancestors.first() else { return Vec::new() };
    let resolver = Resolver { tree, unit, context };
    let (types, member) = match &tree.kind {
        K::MethodInvocation { select, .. } => match &select.kind {
            K::Ident(method) => return resolver.statically_imported(method),
            K::MemberSelect { expr, name } => (resolver.receiver_types(expr), name.as_str()),
            _ => return Vec::new(),
        },
        K::MemberRef { qual, name: Some(name), .. } => (resolver.receiver_types(qual), name.as_str()),
        K::MemberRef { qual: ty, name: None, .. } | K::NewClass { outer: None, ident: ty, .. } => {
            let types = qualified_name(ty).map(|name| resolver.types(&name)).unwrap_or_default();
            return types.into_iter().map(|ty| format!("new {ty}")).collect();
        }
        _ => return Vec::new(),
    };
    types.into_iter().map(|ty| format!("{ty}.{member}")).collect()
}

/// Resolves the names in a call through the declarations and imports of its file.
struct Resolver<'a, 't> {
    tree: &'t Tree,
    unit: &'t Tree,
    context: &'a Context<'t>,
}

impl Resolver<'_, '_> {
    /// The qualified methods that the unqualified call of `method` may call through static imports: none if a class
    /// enclosing the call declares a method of that name.
    fn statically_imported(&self, method: &str) -> Vec<String> {
        if self.context.ancestors.iter().any(|tree| declares_method(tree, method)) {
            return Vec::new();
        }
        let mut single = Vec::new();
        let mut on_demand = Vec::new();
        for import in imports(self.unit) {
            let K::Import { is_static: true, name } = &import.kind else { continue };
            let Some(imported) = qualified_name(name) else { continue };
            match imported.rsplit_once('.') {
                Some((class, "*")) => on_demand.push(format!("{class}.{method}")),
                Some((_, last)) if last == method => single.push(imported.clone()),
                _ => {}
            }
        }
        if single.is_empty() { on_demand } else { single }
    }

    /// The types a call's receiver may be: those of a variable, or the type named by the receiver.
    fn receiver_types(&self, receiver: &Tree) -> Vec<String> {
        let name = match &receiver.kind {
            K::Ident(name) if name == "this" || name == "super" => return Vec::new(),
            K::Ident(name) => name,
            K::MemberSelect { .. } | K::Parameterized { .. } | K::Annotated { .. } => {
                let Some(name) = qualified_name(receiver) else { return Vec::new() };
                // A qualifier starting with a variable is a field access, not a type.
                let head = name.split('.').next().unwrap_or_default();
                return if self.variable_type(head).is_some() { Vec::new() } else { self.types(&name) };
            }
            _ => return Vec::new(),
        };
        match self.variable_type(name) {
            Some(ty) => self.types(&ty),
            None => self.types(name),
        }
    }

    /// The declared type of the variable `name` visible at the call, without type arguments and annotations; `None`
    /// if no variable of that name is found, or it has no explicit type, or is an array.
    fn variable_type(&self, name: &str) -> Option<String> {
        let mut path = self.context.ancestors.clone();
        path.push(self.tree);
        let ty = declared_type(&path, name, self.context.text)?;
        let ty = ty.split('<').next().unwrap_or(ty);
        let ty = ty.split_whitespace().last()?;
        (!ty.contains('[')).then(|| ty.to_string())
    }

    /// The qualified names the type written as `name` may have: the type it names if the file declares or imports
    /// it, otherwise the name as written (qualified) and the type of that name in `java.lang`, the file's package and
    /// each package imported on demand. None for local classes and type parameters, which no qualified name names.
    fn types(&self, name: &str) -> Vec<String> {
        let (head, rest) = match name.split_once('.') {
            Some((head, rest)) => (head, format!(".{rest}")),
            None => (name, String::new()),
        };
        if let Some((declared, _)) = declared_types(self.unit).into_iter().find(|(d, _)| simple_name(d) == head) {
            return vec![format!("{declared}{rest}")];
        }
        if declares_type(self.unit, head) {
            return Vec::new();
        }
        let type_imports: Vec<(String, bool)> = imports(self.unit).iter().filter_map(type_import).collect();
        let single = type_imports.iter().find(|(imported, on_demand)| !on_demand && simple_name(imported) == head);
        if let Some((imported, _)) = single {
            return vec![format!("{imported}{rest}")];
        }
        let package = package_name(self.unit);
        let in_package = |package: &str| match package {
            "" => format!("{head}{rest}"),
            _ => format!("{package}.{head}{rest}"),
        };
        if self.has_sibling_file(head) {
            return vec![in_package(&package)];
        }
        let on_demand = type_imports.iter().filter(|(_, on_demand)| *on_demand).map(|(p, _)| in_package(p));
        let mut types = vec![name.to_string(), in_package("java.lang"), in_package(&package)];
        types.extend(on_demand);
        types
    }

    /// Whether a file named after the simple type name is next to the checked file, declaring a type of its package.
    fn has_sibling_file(&self, simple: &str) -> bool {
        let sibling = self.context.path.and_then(Path::parent).map(|dir| dir.join(format!("{simple}.java")));
        sibling.is_some_and(|file| file.exists())
    }
}

/// Whether the tree is a class, or an anonymous class body, that declares a method named `name`.
fn declares_method(tree: &Tree, name: &str) -> bool {
    let members = match &tree.kind {
        K::Class(class) => &class.members,
        K::NewClass { body: Some(body), .. } => body,
        _ => return false,
    };
    members.iter().any(|member| matches!(&member.kind, K::Method(method) if method.name == name))
}
