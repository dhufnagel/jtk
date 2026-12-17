//! B236: a raw use of a generic type (`javac -Xlint:rawtypes`, IntelliJ RawUseOfParameterizedType, GitHub issue
//! #42), such as `List list = new ArrayList();`: a type name without type arguments where the type has type
//! parameters. Reported at the type name, without a fix (the type arguments need types).
//!
//! Checked are the types of fields, local variables, parameters (also of lambdas and `catch`), binding patterns and
//! return types, type arguments (`List<Map>`), array types (`List[]`, `new List[3]`), casts, `new` (also of anonymous
//! classes), `extends` and `implements` clauses and type parameter bounds, as javac does. Not reported, also as
//! javac: class literals (`List.class`), imports, `permits` clauses, the target type of `instanceof` without a
//! pattern (`x instanceof List` is the idiomatic test and means the same as `List<?>`), the type of a record pattern
//! and the qualifier of a method reference (both inferred), annotations, and the qualifier of a member type (`Map` in
//! `Map.Entry`). The diamond (`new ArrayList<>()`) is not raw. Unlike javac, which does not warn about casts, raw
//! casts (`(List) x`) are reported, as the issue asks: their raw result defeats the type checks just as a raw
//! variable does.
//!
//! Generic types are known without a classpath: a curated list of the JDK's (collections, `Optional`, `Class`,
//! `Comparable`, `Iterable`, `Iterator`, `Map.Entry`, `java.util.function`, `Stream`, `ThreadLocal`, futures,
//! references, ...) and the types with type parameters that the file or, given the project-wide index, the project
//! declares. A written name is resolved through the file's declarations and imports (see
//! `names::type_name_candidates`): a type of the project of the same name shadows the JDK's, and so does a file of
//! that name next to the checked one. Names that a type parameter or local class of the file also has are skipped.
//!
//! `@SuppressWarnings("rawtypes")` suppresses it, as for javac.

use std::collections::{HashMap, HashSet};

use crate::lint::names::type_name_candidates;
use crate::lint::names::{declared_type_decls, has_sibling_type_file, package_name, qualified_name, simple_name};
use crate::lint::tree::{Context, for_each_descendant, is_type_child};
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

/// The JDK's commonly used generic types, by qualified name.
const JDK_GENERIC_TYPES: &[&str] = &[
    "java.lang.Class",
    "java.lang.ClassValue",
    "java.lang.Comparable",
    "java.lang.Enum",
    "java.lang.InheritableThreadLocal",
    "java.lang.Iterable",
    "java.lang.ThreadLocal",
    "java.lang.ref.PhantomReference",
    "java.lang.ref.Reference",
    "java.lang.ref.ReferenceQueue",
    "java.lang.ref.SoftReference",
    "java.lang.ref.WeakReference",
    "java.lang.reflect.Constructor",
    "java.util.AbstractCollection",
    "java.util.AbstractList",
    "java.util.AbstractMap",
    "java.util.AbstractSet",
    "java.util.ArrayDeque",
    "java.util.ArrayList",
    "java.util.Collection",
    "java.util.Comparator",
    "java.util.Deque",
    "java.util.EnumMap",
    "java.util.EnumSet",
    "java.util.Enumeration",
    "java.util.HashMap",
    "java.util.HashSet",
    "java.util.Hashtable",
    "java.util.IdentityHashMap",
    "java.util.Iterator",
    "java.util.LinkedHashMap",
    "java.util.LinkedHashSet",
    "java.util.LinkedList",
    "java.util.List",
    "java.util.ListIterator",
    "java.util.Map",
    "java.util.Map.Entry",
    "java.util.NavigableMap",
    "java.util.NavigableSet",
    "java.util.Optional",
    "java.util.PriorityQueue",
    "java.util.Queue",
    "java.util.SequencedCollection",
    "java.util.SequencedMap",
    "java.util.SequencedSet",
    "java.util.Set",
    "java.util.SortedMap",
    "java.util.SortedSet",
    "java.util.Spliterator",
    "java.util.Stack",
    "java.util.TreeMap",
    "java.util.TreeSet",
    "java.util.Vector",
    "java.util.WeakHashMap",
    "java.util.concurrent.ArrayBlockingQueue",
    "java.util.concurrent.BlockingDeque",
    "java.util.concurrent.BlockingQueue",
    "java.util.concurrent.Callable",
    "java.util.concurrent.CompletableFuture",
    "java.util.concurrent.CompletionStage",
    "java.util.concurrent.ConcurrentHashMap",
    "java.util.concurrent.ConcurrentLinkedDeque",
    "java.util.concurrent.ConcurrentLinkedQueue",
    "java.util.concurrent.ConcurrentMap",
    "java.util.concurrent.ConcurrentSkipListMap",
    "java.util.concurrent.ConcurrentSkipListSet",
    "java.util.concurrent.CopyOnWriteArrayList",
    "java.util.concurrent.CopyOnWriteArraySet",
    "java.util.concurrent.Future",
    "java.util.concurrent.FutureTask",
    "java.util.concurrent.LinkedBlockingDeque",
    "java.util.concurrent.LinkedBlockingQueue",
    "java.util.concurrent.PriorityBlockingQueue",
    "java.util.concurrent.ScheduledFuture",
    "java.util.concurrent.atomic.AtomicReference",
    "java.util.function.BiConsumer",
    "java.util.function.BiFunction",
    "java.util.function.BiPredicate",
    "java.util.function.BinaryOperator",
    "java.util.function.Consumer",
    "java.util.function.DoubleFunction",
    "java.util.function.Function",
    "java.util.function.IntFunction",
    "java.util.function.LongFunction",
    "java.util.function.ObjDoubleConsumer",
    "java.util.function.ObjIntConsumer",
    "java.util.function.ObjLongConsumer",
    "java.util.function.Predicate",
    "java.util.function.Supplier",
    "java.util.function.ToDoubleBiFunction",
    "java.util.function.ToDoubleFunction",
    "java.util.function.ToIntBiFunction",
    "java.util.function.ToIntFunction",
    "java.util.function.ToLongBiFunction",
    "java.util.function.ToLongFunction",
    "java.util.function.UnaryOperator",
    "java.util.stream.Collector",
    "java.util.stream.Stream",
];

pub fn check(unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let checker = Checker::new(unit, context);
    let package = package_name(unit);
    checker.visit(unit, false, &package, diagnostics);
}

struct Checker<'t> {
    unit: &'t Tree,
    context: &'t Context<'t>,
    /// The top-level and member types of the file, by qualified name, and whether each has type parameters.
    declared: HashMap<String, bool>,
    /// The simple names of the generic types the file may refer to: the JDK's, the file's and the project's.
    generic_names: HashSet<&'t str>,
    /// The names of the file's type parameters and local classes, which may shadow a generic type.
    shadowing: HashSet<&'t str>,
}

impl<'t> Checker<'t> {
    fn new(unit: &'t Tree, context: &'t Context<'t>) -> Checker<'t> {
        let declared: HashMap<String, bool> =
            declared_type_decls(unit).into_iter().map(|(name, class)| (name, !class.type_params.is_empty())).collect();
        let mut generic_names: HashSet<&str> = JDK_GENERIC_TYPES.iter().map(|name| simple_name(name)).collect();
        if let Some(project) = context.project {
            generic_names.extend(project.generic_types().map(simple_name));
        }
        let mut shadowing = HashSet::new();
        for_each_descendant(unit, &mut |tree, parent| {
            match &tree.kind {
                K::TypeParameter { name, .. } => {
                    shadowing.insert(name.as_str());
                }
                K::Class(class) if !matches!(parent.kind, K::CompilationUnit { .. } | K::Class(_)) => {
                    shadowing.insert(class.name.as_str());
                }
                K::Class(class) if !class.type_params.is_empty() => {
                    generic_names.insert(class.name.as_str());
                }
                _ => {}
            }
            true
        });
        Checker { unit, context, declared, generic_names, shadowing }
    }

    /// Checks the type names below `tree`, where `in_type` tells whether `tree` is (in) a type and `scope` is the
    /// qualified name of the innermost top-level or member type enclosing it.
    fn visit(&self, tree: &'t Tree, in_type: bool, scope: &str, diagnostics: &mut Vec<Diagnostic>) {
        let scope = match &tree.kind {
            K::Class(class) if self.declared.contains_key(&qualified(scope, &class.name)) => {
                qualified(scope, &class.name)
            }
            _ => scope.to_string(),
        };
        tree.for_each_child(&mut |child| {
            if is_exempt(tree, child) {
                return;
            }
            let child_in_type = !matches!(child.kind, K::Annotation { .. }) && (in_type || is_type_child(tree, child));
            match &child.kind {
                K::Ident(_) | K::MemberSelect { .. } if child_in_type => self.check_name(child, &scope, diagnostics),
                K::Parameterized { args, .. } if child_in_type => {
                    for arg in args {
                        self.visit_type(arg, &scope, diagnostics);
                    }
                }
                _ => self.visit(child, child_in_type, &scope, diagnostics),
            }
        });
    }

    /// Checks a type argument: a type itself, or a tree containing types.
    fn visit_type(&self, ty: &'t Tree, scope: &str, diagnostics: &mut Vec<Diagnostic>) {
        match &ty.kind {
            K::Ident(_) | K::MemberSelect { .. } => self.check_name(ty, scope, diagnostics),
            K::Parameterized { args, .. } => args.iter().for_each(|arg| self.visit_type(arg, scope, diagnostics)),
            _ => self.visit(ty, true, scope, diagnostics),
        }
    }

    /// Reports the type name if it refers to a generic type.
    fn check_name(&self, name: &Tree, scope: &str, diagnostics: &mut Vec<Diagnostic>) {
        let Some(written) = qualified_name(name) else { return };
        if self.is_generic(&written, scope) {
            let message = format!("Raw use of generic type `{written}`: give it type arguments, such as `<?>`");
            diagnostics.push(Diagnostic::new(Rule::RawType, name.start, message));
        }
    }

    /// Whether the written type name refers to a type with type parameters.
    fn is_generic(&self, written: &str, scope: &str) -> bool {
        let first = written.split('.').next().unwrap_or(written);
        if !self.generic_names.contains(simple_name(written)) || self.shadowing.contains(first) {
            return false;
        }
        let package = package_name(self.unit);
        let same_package = qualified(&package, written);
        // The candidates of a name written in a member of `scope`, whose own member types are in scope too.
        let member_scope = qualified(scope, "<member>");
        for candidate in type_name_candidates(written, &member_scope, self.unit) {
            if let Some(generic) = self.declared.get(&candidate) {
                return *generic;
            }
            if let Some(generic) = self.context.project.and_then(|project| project.is_generic(&candidate)) {
                return generic;
            }
            if candidate == same_package && has_sibling_type_file(self.context, first) {
                return false;
            }
            if JDK_GENERIC_TYPES.contains(&candidate.as_str()) {
                return true;
            }
        }
        false
    }
}

/// `outer.name`, or `name` without `outer`.
fn qualified(outer: &str, name: &str) -> String {
    if outer.is_empty() { name.to_string() } else { format!("{outer}.{name}") }
}

/// Whether the child of the tree is no place for a raw type: imports, the package, modules, `permits` clauses (which
/// name classes, not types), class literals, the target type of `instanceof` without a pattern, record pattern types,
/// method reference qualifiers and annotation names.
fn is_exempt(tree: &Tree, child: &Tree) -> bool {
    let is = |t: &Tree| std::ptr::eq(t, child);
    match &tree.kind {
        K::CompilationUnit { package, module, .. } => {
            package.as_ref().is_some_and(|(_, name)| is(name)) || module.as_deref().is_some_and(is)
        }
        K::Import { .. } => true,
        K::Class(class) => class.permits.iter().any(is),
        K::MemberSelect { name, .. } => name == "class",
        K::InstanceOf { target, .. } => is(target) && !matches!(target.kind, K::BindingPattern { .. }),
        K::RecordPattern { ty, .. } => is(ty),
        K::MemberRef { qual, .. } => is(qual),
        K::Annotation { ty, .. } => is(ty),
        _ => false,
    }
}
