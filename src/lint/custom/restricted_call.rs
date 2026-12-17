//! X001: calls of configured methods and constructors outside the files allowed to make them, for conventions such as
//! "read the time only through one clock abstraction", "create ids through one factory" or "use one family of log
//! methods" (GitHub issue #22), which otherwise need ArchUnit or Error Prone's `@RestrictedApi`.
//!
//! The option `calls` lists entries `{ name, allowed-in, message }`. The first entry whose name matches a call decides:
//! the call is reported unless that entry allows it in the checked file, so a specific entry with `allowed-in` can
//! come before a general one (`java.util.UUID.randomUUID` allowed in the id factory, then `java.util.UUID.*`).
//! - `name`: a qualified method, `java.lang.System.currentTimeMillis`, or a constructor, `new java.util.Date`, where
//!   `*` matches any part of one segment between dots: `java.time.Clock.system*` matches `systemUTC` and
//!   `systemDefaultZone`, `io.quarkus.logging.Log.*f` matches `infof`, `new java.util.*` every constructor of a class
//!   of `java.util`. Nested types are written with dots (`java.util.Map.Entry.comparingByKey`). Anything else, such as
//!   a method without its class, is an error of the configuration.
//! - `allowed-in`: globs of the files that may make the call, with the syntax of `exclude` (`*` does not match `/`,
//!   `**` matches any directories), matched against each tail of the file's absolute path, unlike `exclude`, which
//!   is relative to `jtk.toml` (the rules do not know where it is): `**/time/TimeSource.java`, `**/id/**`, or
//!   `src/main/java/com/acme/Ids.java` wherever the project is. A `**/dir/**` glob also matches when a directory above
//!   the project is named `dir`. A file whose path is unknown (standard input) is never allowed. An invalid glob is an
//!   error of the configuration.
//! - `message`: why the call is restricted or what to call instead, as in `Call of 'java.time.Clock.systemUTC' is
//!   restricted: read the time through TimeSource`; without it, the message ends after `is restricted`.
//!
//! Resolved without a classpath, from the file alone:
//! - static calls and method references on a type written by its qualified name (`java.util.UUID.randomUUID()`) or a
//!   simple name: a member or top-level type declared in the file, a single-type import, a type of the file's
//!   package with a file next to the checked one, and otherwise each of `java.lang`, the file's package and the
//!   packages imported on demand. `Map.Entry.comparingByKey()` resolves `Map` so. A simple name that the file declares
//!   anywhere, as a nested type at any depth, a local class or a type parameter, counts as that type in the whole file,
//!   so that the rule rather misses a call than reports a call of another type.
//! - unqualified calls through static imports (`import static java.util.UUID.randomUUID;`), unless a class enclosing
//!   the call declares a method of that name. With an on-demand static import (`import static java.util.UUID.*;`),
//!   only entries that spell out the method name match (`java.util.UUID.randomUUID`, not `java.util.UUID.*`), as the
//!   class may not have a method of that name.
//! - constructors in `new` expressions, also of anonymous classes (`new TimerTask() {…}` calls `TimerTask`'s), and
//!   constructor references (`Date::new`).
//! - instance calls and method references on a local variable, parameter or field declared in the file with an
//!   explicit type (`Clock clock; clock.millis()` is `java.time.Clock.millis`), matched against the declared type
//!   only, not its supertypes.
//!
//! Not resolved: instance calls on other expressions (`this.clock.millis()`, `clock().millis()`, chained calls), on
//! variables declared with `var`, lambda parameters without a type and fields inherited from a supertype, methods
//! inherited from a supertype or reached through an instance of a subtype, qualified `outer.new Inner()`, and types
//! declared in other files of the package when another file next to the checked one is missing (as with stdin). An
//! unqualified call of a method inherited from a supertype is taken for the statically imported method of that name.
//! Arguments are not matched: `java.time.LocalDate.now` also matches `now(clock)`.
//!
//! Related: B148 reports `LocalDate.now()` and the other `now()` factories without a `Clock` or zone, with a fix that
//! can call a configured time source; X001 forbids calls of any method, such as `java.time.LocalDate.now`,
//! `java.time.Clock.system*` or `java.lang.System.currentTimeMillis`, outside the files of that time source. I002
//! forbids imports, not calls. Without `calls` entries, the rule reports nothing; it is not in the default set.

use std::path::Path;

use crate::lint::names::{
    declared_types, declares_type, has_sibling_type_file, imports, package_name, qualified_name, simple_name,
    type_import,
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
    let called = called_names(tree, context);
    let matching = calls.iter().find_map(|entry| {
        let exact = !called.on_demand_static || !entry.name.has_wildcard_member();
        let name = called.names.iter().find(|name| exact && entry.name.matches(name))?;
        Some((entry, name))
    });
    if let Some((entry, name)) = matching
        && !is_allowed(entry, context.path)
    {
        let message = match &entry.message {
            Some(message) => format!("Call of '{name}' is restricted: {message}"),
            None => format!("Call of '{name}' is restricted"),
        };
        diagnostics.push(Diagnostic::new(Rule::RestrictedCall, tree.start, message));
    }
}

/// Whether the entry allows the call in the file at `path`, matched as an absolute path so that it does not matter
/// how the path was given.
fn is_allowed(entry: &RestrictedCallEntry, path: Option<&Path>) -> bool {
    let absolute = path.map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    absolute.is_some_and(|path| entry.allowed_in.matches(&path))
}

/// The names a call, constructor call or method reference may call.
#[derive(Default)]
struct Called {
    /// Qualified methods (`a.B.m`) or constructors (`new a.B`): one if resolved, several if the type may be in one
    /// of several packages.
    names: Vec<String>,
    /// Whether the names come from on-demand static imports (`import static a.B.*;`), which may not have the method:
    /// they match only entries that spell out the method name.
    on_demand_static: bool,
}

impl Called {
    fn of(names: Vec<String>) -> Called {
        Called { names, on_demand_static: false }
    }
}

fn called_names(tree: &Tree, context: &Context) -> Called {
    let Some(unit) = context.ancestors.first() else { return Called::default() };
    let resolver = Resolver { tree, unit, context };
    let (types, member) = match &tree.kind {
        K::MethodInvocation { select, .. } => match &select.kind {
            K::Ident(method) => return resolver.statically_imported(method),
            K::MemberSelect { expr, name } => (resolver.receiver_types(expr), name.as_str()),
            _ => return Called::default(),
        },
        K::MemberRef { qual, name: Some(name), .. } => (resolver.receiver_types(qual), name.as_str()),
        K::MemberRef { qual: ty, name: None, .. } | K::NewClass { outer: None, ident: ty, .. } => {
            let types = qualified_name(ty).map(|name| resolver.types(&name)).unwrap_or_default();
            return Called::of(types.into_iter().map(|ty| format!("new {ty}")).collect());
        }
        _ => return Called::default(),
    };
    Called::of(types.into_iter().map(|ty| format!("{ty}.{member}")).collect())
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
    fn statically_imported(&self, method: &str) -> Called {
        if self.context.ancestors.iter().any(|tree| has_method_named(tree, method)) {
            return Called::default();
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
        if single.is_empty() { Called { names: on_demand, on_demand_static: true } } else { Called::of(single) }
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
        if has_sibling_type_file(self.context, head) {
            return vec![in_package(&package)];
        }
        let on_demand = type_imports.iter().filter(|(_, on_demand)| *on_demand).map(|(p, _)| in_package(p));
        let mut types = vec![name.to_string(), in_package("java.lang"), in_package(&package)];
        types.extend(on_demand);
        types
    }
}

/// Whether the tree is a class, or an anonymous class body, that declares a method named `name`.
fn has_method_named(tree: &Tree, name: &str) -> bool {
    let members = match &tree.kind {
        K::Class(class) => &class.members,
        K::NewClass { body: Some(body), .. } => body,
        _ => return false,
    };
    members.iter().any(|member| matches!(&member.kind, K::Method(method) if method.name == name))
}
