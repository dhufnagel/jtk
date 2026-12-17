//! A051: a static field initialised with a mutable collection (IntelliJ StaticCollection; asked for in GitHub issue
//! #41), whether final or not: `final` keeps the reference, but anyone with access can change the contents, which all
//! instances and threads share, and a static collection that only grows leaks memory.
//!
//! The value counts when it creates a collection of `java.util` or `java.util.concurrent` (`new ArrayList<>()`, also
//! with arguments or a body such as double-brace initialisation), calls a `new…` factory of Guava's `Lists`, `Sets`
//! or `Maps`, a factory of `EnumSet`, or one of the `Collections.synchronized…` wrappers, also through a static import
//! (methods of the file that hide it are not looked at). The field's declared type does not matter, as the value
//! fixes it to a collection. Fields of interfaces (implicitly static) and static fields of compact source files count,
//! instance fields and arrays do not (see A059 for public arrays). `Arrays.asList` is left out: its list has a fixed
//! size and mostly serves as a constant, even though its elements can be set. Unlike IntelliJ, fields whose value is
//! not created in the declaration (assigned later, or returned by an arbitrary method) are not reported, nor are
//! weak maps excluded.
//!
//! No fix: an unmodifiable collection (`List.of`, `Collections.unmodifiableList`) throws where the code changes it,
//! and keeping the state in an instance changes the design. The message names the unmodifiable alternatives.

use crate::lint::names::{imports_member_statically, refers_to_one_of};
use crate::lint::naming::{is_field, is_interface_member};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Modifier, Tree};

#[derive(Clone, Copy, Debug)]
enum CollectionKind {
    List,
    Set,
    Map,
    Queue,
    Collection,
}

/// The mutable collection classes of the JDK, by qualified name, with their kinds.
const MUTABLE_COLLECTIONS: &[(&str, CollectionKind)] = &[
    ("java.util.ArrayList", CollectionKind::List),
    ("java.util.LinkedList", CollectionKind::List),
    ("java.util.Vector", CollectionKind::List),
    ("java.util.Stack", CollectionKind::List),
    ("java.util.concurrent.CopyOnWriteArrayList", CollectionKind::List),
    ("java.util.HashSet", CollectionKind::Set),
    ("java.util.LinkedHashSet", CollectionKind::Set),
    ("java.util.TreeSet", CollectionKind::Set),
    ("java.util.concurrent.ConcurrentSkipListSet", CollectionKind::Set),
    ("java.util.concurrent.CopyOnWriteArraySet", CollectionKind::Set),
    ("java.util.HashMap", CollectionKind::Map),
    ("java.util.LinkedHashMap", CollectionKind::Map),
    ("java.util.TreeMap", CollectionKind::Map),
    ("java.util.Hashtable", CollectionKind::Map),
    ("java.util.WeakHashMap", CollectionKind::Map),
    ("java.util.IdentityHashMap", CollectionKind::Map),
    ("java.util.EnumMap", CollectionKind::Map),
    ("java.util.concurrent.ConcurrentHashMap", CollectionKind::Map),
    ("java.util.concurrent.ConcurrentSkipListMap", CollectionKind::Map),
    ("java.util.ArrayDeque", CollectionKind::Queue),
    ("java.util.PriorityQueue", CollectionKind::Queue),
    ("java.util.concurrent.ConcurrentLinkedQueue", CollectionKind::Queue),
    ("java.util.concurrent.ConcurrentLinkedDeque", CollectionKind::Queue),
    ("java.util.concurrent.LinkedBlockingQueue", CollectionKind::Queue),
    ("java.util.concurrent.LinkedBlockingDeque", CollectionKind::Queue),
    ("java.util.concurrent.ArrayBlockingQueue", CollectionKind::Queue),
    ("java.util.concurrent.PriorityBlockingQueue", CollectionKind::Queue),
];

/// The classes whose static methods return mutable collections, with the prefix of those methods' names (all of
/// `EnumSet`'s factories create mutable sets).
const MUTABLE_FACTORIES: &[(&str, &str, CollectionKind)] = &[
    ("com.google.common.collect.Lists", "new", CollectionKind::List),
    ("com.google.common.collect.Sets", "new", CollectionKind::Set),
    ("com.google.common.collect.Maps", "new", CollectionKind::Map),
    ("java.util.EnumSet", "", CollectionKind::Set),
];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Vars(vars) = &tree.kind else { return };
    let in_compact_file = matches!(context.parent().map(|p| &p.kind), Some(K::CompilationUnit { .. }));
    let is_static =
        is_interface_member(context) || (is_field(context) || in_compact_file) && vars[0].mods.has(Modifier::Static);
    if !is_static {
        return;
    }
    let unit = context.ancestors[0];
    for var in vars {
        let Some(kind) = var.init.as_deref().and_then(|init| mutable_collection(init, unit)) else { continue };
        let advice = match kind {
            CollectionKind::List => unmodifiable("List", true),
            CollectionKind::Set => unmodifiable("Set", true),
            CollectionKind::Map => unmodifiable("Map", true),
            CollectionKind::Collection => unmodifiable("Collection", false),
            CollectionKind::Queue => String::new(),
        };
        let noun = format!("{kind:?}").to_lowercase();
        let message =
            format!("Static field '{}' holds a mutable {noun}: {advice}keep the state in an instance", var.name);
        diagnostics.push(Diagnostic::new(Rule::StaticCollection, var.name_pos, message));
    }
}

/// The advice to make a collection of the interface unmodifiable, with its Java 9 factory if it has one.
fn unmodifiable(interface: &str, has_factory: bool) -> String {
    let factory = if has_factory { format!(", or {interface}.of from Java 9") } else { String::new() };
    format!("make it unmodifiable (Collections.unmodifiable{interface}{factory}) or ")
}

/// The kind of the mutable collection that the expression creates, if it creates one.
fn mutable_collection(expression: &Tree, unit: &Tree) -> Option<CollectionKind> {
    match &expression.kind {
        K::NewClass { ident, .. } => {
            MUTABLE_COLLECTIONS.iter().find(|(class, _)| refers_to_one_of(ident, &[class], unit)).map(|(_, kind)| *kind)
        }
        K::MethodInvocation { select, .. } => {
            // `Collections.synchronizedList(...)`, or `synchronizedList(...)` through a static import.
            let name = match &select.kind {
                K::MemberSelect { name, .. } | K::Ident(name) => name,
                _ => return None,
            };
            let is_member_of = |class: &str| match &select.kind {
                K::MemberSelect { expr, .. } => refers_to_one_of(expr, &[class], unit),
                _ => imports_member_statically(unit, class, name),
            };
            if is_member_of("java.util.Collections") {
                return name.strip_prefix("synchronized").and_then(collection_kind);
            }
            MUTABLE_FACTORIES
                .iter()
                .find(|(class, prefix, _)| name.starts_with(prefix) && is_member_of(class))
                .map(|(_, _, kind)| *kind)
        }
        _ => None,
    }
}

/// The kind of a collection interface by its simple name, such as `SortedMap`.
fn collection_kind(interface: &str) -> Option<CollectionKind> {
    match interface {
        "List" => Some(CollectionKind::List),
        "Set" | "SortedSet" | "NavigableSet" => Some(CollectionKind::Set),
        "Map" | "SortedMap" | "NavigableMap" => Some(CollectionKind::Map),
        "Collection" => Some(CollectionKind::Collection),
        _ => None,
    }
}
