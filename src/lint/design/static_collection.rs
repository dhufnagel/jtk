//! A051: a static field initialised with a mutable collection (IntelliJ StaticCollection; asked for in GitHub issue
//! #41), whether final or not: `final` keeps the reference, but anyone with access can change the contents, which all
//! instances and threads share, and a static collection that only grows leaks memory.
//!
//! The value counts when it creates a collection of `java.util` or `java.util.concurrent` (`new ArrayList<>()`, also
//! with arguments or a body such as double-brace initialisation), calls a `new…` factory of Guava's `Lists`, `Sets`
//! or `Maps`, a factory of `EnumSet`, or one of the `Collections.synchronized…` wrappers. The field's declared type
//! does not matter, as the value fixes it to a collection. Fields of interfaces count (they are implicitly static),
//! instance fields and arrays do not (see A059 for public arrays). `Arrays.asList` is left out: its list has a fixed
//! size and mostly serves as a constant, even though its elements can be set. Unlike IntelliJ, fields whose value is
//! not created in the declaration (assigned later, or returned by an arbitrary method) are not reported, nor are
//! weak maps excluded.
//!
//! No fix: an unmodifiable collection (`List.of`, `Collections.unmodifiableList`) throws where the code changes it,
//! and keeping the state in an instance changes the design. The message names the unmodifiable alternatives.

use crate::lint::names::refers_to_one_of;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{ClassKind, K, Modifier, Tree};

#[derive(Clone, Copy)]
enum Kind {
    List,
    Set,
    Map,
    Queue,
    Collection,
}

/// The mutable collection classes of the JDK, by qualified name, with their kinds.
const MUTABLE_COLLECTIONS: &[(&str, Kind)] = &[
    ("java.util.ArrayList", Kind::List),
    ("java.util.LinkedList", Kind::List),
    ("java.util.Vector", Kind::List),
    ("java.util.Stack", Kind::List),
    ("java.util.concurrent.CopyOnWriteArrayList", Kind::List),
    ("java.util.HashSet", Kind::Set),
    ("java.util.LinkedHashSet", Kind::Set),
    ("java.util.TreeSet", Kind::Set),
    ("java.util.concurrent.ConcurrentSkipListSet", Kind::Set),
    ("java.util.concurrent.CopyOnWriteArraySet", Kind::Set),
    ("java.util.HashMap", Kind::Map),
    ("java.util.LinkedHashMap", Kind::Map),
    ("java.util.TreeMap", Kind::Map),
    ("java.util.Hashtable", Kind::Map),
    ("java.util.WeakHashMap", Kind::Map),
    ("java.util.IdentityHashMap", Kind::Map),
    ("java.util.EnumMap", Kind::Map),
    ("java.util.concurrent.ConcurrentHashMap", Kind::Map),
    ("java.util.concurrent.ConcurrentSkipListMap", Kind::Map),
    ("java.util.ArrayDeque", Kind::Queue),
    ("java.util.PriorityQueue", Kind::Queue),
    ("java.util.concurrent.ConcurrentLinkedQueue", Kind::Queue),
    ("java.util.concurrent.ConcurrentLinkedDeque", Kind::Queue),
    ("java.util.concurrent.LinkedBlockingQueue", Kind::Queue),
    ("java.util.concurrent.LinkedBlockingDeque", Kind::Queue),
    ("java.util.concurrent.ArrayBlockingQueue", Kind::Queue),
    ("java.util.concurrent.PriorityBlockingQueue", Kind::Queue),
];

/// The classes whose static methods return mutable collections, with the prefix of those methods' names.
const MUTABLE_FACTORIES: &[(&str, &str, Kind)] = &[
    ("com.google.common.collect.Lists", "new", Kind::List),
    ("com.google.common.collect.Sets", "new", Kind::Set),
    ("com.google.common.collect.Maps", "new", Kind::Map),
    ("java.util.EnumSet", "", Kind::Set),
];

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Vars(vars) = &tree.kind else { return };
    let is_static = match context.parent().map(|p| &p.kind) {
        Some(K::Class(class)) if matches!(class.kind, ClassKind::Interface | ClassKind::Annotation) => true,
        Some(K::Class(_) | K::NewClass { .. }) => vars[0].mods.has(Modifier::Static),
        _ => false,
    };
    if !is_static {
        return;
    }
    let unit = context.ancestors[0];
    for var in vars {
        let Some(kind) = var.init.as_deref().and_then(|init| mutable_collection(init, unit)) else { continue };
        let (noun, advice) = match kind {
            Kind::List => ("list", "make it unmodifiable (Collections.unmodifiableList, or List.of from Java 9) or "),
            Kind::Set => ("set", "make it unmodifiable (Collections.unmodifiableSet, or Set.of from Java 9) or "),
            Kind::Map => ("map", "make it unmodifiable (Collections.unmodifiableMap, or Map.of from Java 9) or "),
            Kind::Collection => ("collection", "make it unmodifiable (Collections.unmodifiableCollection) or "),
            Kind::Queue => ("queue", ""),
        };
        let message =
            format!("Static field '{}' holds a mutable {noun}: {advice}keep the state in an instance", var.name);
        diagnostics.push(Diagnostic::new(Rule::StaticCollection, var.name_pos, message));
    }
}

/// The kind of the mutable collection that the expression creates, if it creates one.
fn mutable_collection(expression: &Tree, unit: &Tree) -> Option<Kind> {
    match &expression.kind {
        K::NewClass { ident, .. } => {
            MUTABLE_COLLECTIONS.iter().find(|(class, _)| refers_to_one_of(ident, &[class], unit)).map(|(_, kind)| *kind)
        }
        K::MethodInvocation { select, .. } => {
            let K::MemberSelect { expr, name } = &select.kind else { return None };
            if refers_to_one_of(expr, &["java.util.Collections"], unit) {
                return name.strip_prefix("synchronized").and_then(collection_kind);
            }
            MUTABLE_FACTORIES
                .iter()
                .find(|(class, prefix, _)| name.starts_with(prefix) && refers_to_one_of(expr, &[class], unit))
                .map(|(_, _, kind)| *kind)
        }
        _ => None,
    }
}

/// The kind of a collection interface by its simple name, such as `SortedMap`.
fn collection_kind(interface: &str) -> Option<Kind> {
    match interface {
        "List" => Some(Kind::List),
        "Set" | "SortedSet" | "NavigableSet" => Some(Kind::Set),
        "Map" | "SortedMap" | "NavigableMap" => Some(Kind::Map),
        "Collection" => Some(Kind::Collection),
        _ => None,
    }
}
