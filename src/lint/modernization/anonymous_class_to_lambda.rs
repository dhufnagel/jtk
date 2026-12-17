//! M017: an anonymous class of a functional interface that a lambda can replace (IntelliJ Convert2Lambda, javac's
//! `potential.lambda.found`): `new Runnable() { public void run() { work(); } }` is `() -> work()`.
//!
//! Reported are anonymous classes, without constructor arguments, of
//! - a functional interface of the JDK from a curated list ([`JDK_INTERFACES`]: `Runnable`, `Callable`, `Comparator`,
//!   the interfaces of `java.util.function`, ...), named by its qualified name or a simple name that refers to it
//!   through the imports (`java.lang` types unless the file declares or imports another type of that name);
//! - an interface annotated `@FunctionalInterface` that extends no other interface (whose members could not be seen),
//!   declared in the file or, with the project index, in the project (resolved like X009's supertypes, see
//!   `names::type_name_candidates`). Without the annotation an interface may get more abstract methods.
//!
//! The class body must be a single method without type parameters, annotations other than `@Override` and
//! `synchronized`; no fields, initializers, other methods or member classes. Its body must not use `this` or `super`
//! (also `X.super`) and no simple name of a member of the interface (`default` methods, constants; for JDK interfaces
//! their default methods such as `andThen`), of `Object` (`toString()`, `hashCode()`, ...), of the method itself
//! (recursion) or of the variable that the class initializes or is assigned to: in a lambda these mean something
//! else or do not compile. Nor may the method declare a parameter or local variable with the name of a local
//! variable or parameter of the enclosing method (lambdas cannot shadow them; every variable declared anywhere in the
//! enclosing member counts).
//!
//! The lambda needs a functional interface as target type, which is not known without types, so the class is only
//! reported where its interface is the target: as the initializer of a variable declared with that interface, written
//! the same way with the same type arguments (a diamond class fits any), assigned to such a variable, returned from a
//! method returning it, or as an argument of a method or
//! constructor call. Arguments are not reported to methods that commonly take `Object` or a type variable, where a
//! lambda does not compile ([`GENERIC_PARAMETER_METHODS`]: `List.of`, `requireNonNull`, `assertEquals`, `add` and
//! `put` of collections that may hold `Object`, ...), nor to a method or to the constructors of a class that the file
//! declares more than once with that number of parameters, where a lambda can make the call ambiguous, nor to
//! `this(...)` and `super(...)`. Overloads outside the file are not seen: a lambda passed to a method overloaded for
//! two functional interfaces of the same shape may not compile.
//!
//! Safe fix: the lambda. Its body is the expression of a single `return e;`, or of a single expression statement in a
//! `void` method, otherwise the method's block. As an argument, the lambda keeps the parameter declarations
//! (`(String a, String b) -> ...`) and a single expression statement stays a block (`() -> { work(); }`), so that it
//! fits the same overloads as the class: `() -> work()` would also fit `submit(Callable)` if `work()` returns a
//! value; S021 and S130 do not change such blocks. No fix if a comment outside the method's body would be lost; a
//! block body with comments stays a block.

use std::collections::HashSet;

use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{
    functional_interface_members, has_annotation, is_java_lang_type, names_type, package_name, qualified_name,
    simple_name, type_name_candidates,
};
use crate::lint::tree::{Context, for_each_descendant, line_indentation};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, MethodDecl, Modifier, Tree, VarDecl};

/// The functional interfaces of the JDK whose anonymous classes are reported.
const JDK_INTERFACES: &[&str] = &[
    "java.lang.Runnable",
    "java.util.concurrent.Callable",
    "java.util.Comparator",
    "java.util.concurrent.ThreadFactory",
    "java.io.FileFilter",
    "java.io.FilenameFilter",
    "java.nio.file.PathMatcher",
    "java.security.PrivilegedAction",
    "java.security.PrivilegedExceptionAction",
    "java.lang.reflect.InvocationHandler",
    "java.util.function.BiConsumer",
    "java.util.function.BiFunction",
    "java.util.function.BinaryOperator",
    "java.util.function.BiPredicate",
    "java.util.function.BooleanSupplier",
    "java.util.function.Consumer",
    "java.util.function.DoubleBinaryOperator",
    "java.util.function.DoubleConsumer",
    "java.util.function.DoubleFunction",
    "java.util.function.DoublePredicate",
    "java.util.function.DoubleSupplier",
    "java.util.function.DoubleToIntFunction",
    "java.util.function.DoubleToLongFunction",
    "java.util.function.DoubleUnaryOperator",
    "java.util.function.Function",
    "java.util.function.IntBinaryOperator",
    "java.util.function.IntConsumer",
    "java.util.function.IntFunction",
    "java.util.function.IntPredicate",
    "java.util.function.IntSupplier",
    "java.util.function.IntToDoubleFunction",
    "java.util.function.IntToLongFunction",
    "java.util.function.IntUnaryOperator",
    "java.util.function.LongBinaryOperator",
    "java.util.function.LongConsumer",
    "java.util.function.LongFunction",
    "java.util.function.LongPredicate",
    "java.util.function.LongSupplier",
    "java.util.function.LongToDoubleFunction",
    "java.util.function.LongToIntFunction",
    "java.util.function.LongUnaryOperator",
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
];

/// The default methods of the interfaces of [`JDK_INTERFACES`], which their anonymous classes inherit.
const JDK_DEFAULT_METHODS: &[&str] = &[
    "andThen",
    "compose",
    "and",
    "or",
    "negate",
    "reversed",
    "thenComparing",
    "thenComparingInt",
    "thenComparingLong",
    "thenComparingDouble",
];

/// The methods of `Object`, which an anonymous class inherits.
const OBJECT_METHODS: &[&str] =
    &["toString", "hashCode", "equals", "getClass", "clone", "finalize", "notify", "notifyAll", "wait"];

/// Methods that commonly take `Object` or a type variable, which is no target type for a lambda.
const GENERIC_PARAMETER_METHODS: &[&str] = &[
    "of",
    "ofNullable",
    "asList",
    "singleton",
    "singletonList",
    "requireNonNull",
    "requireNonNullElse",
    "print",
    "println",
    "valueOf",
    "equals",
    "assertThat",
    "assertEquals",
    "assertNotEquals",
    "assertSame",
    "assertNotSame",
    "assertNotNull",
    "add",
    "put",
    "putIfAbsent",
    "set",
    "offer",
    "push",
];

/// Where the anonymous class is, with its interface as the target type.
enum Target<'t> {
    /// The initializer of the variable or the value assigned to it.
    Variable(&'t str),
    Return,
    Argument,
}

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::NewClass { outer: None, type_args, ident, args, body: Some(body) } = &tree.kind else { return };
    let [member] = &body[..] else { return };
    let K::Method(method) = &member.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    if !args.is_empty() || !type_args.is_empty() || !is_plain_method(method, unit) {
        return;
    }
    let Some(written) = qualified_name(ident) else { return };
    let Some(interface_members) = interface_members(ident, &written, context) else { return };
    let Some(target) = target(tree, ident, context) else { return };
    let Some(block) = method.body.as_deref() else { return };
    let mut forbidden: HashSet<&str> = interface_members.iter().map(String::as_str).collect();
    forbidden.extend(OBJECT_METHODS);
    forbidden.insert(&method.name);
    if let Target::Variable(name) = target {
        forbidden.insert(name);
    }
    if refers_to_instance_or_names(block, &forbidden) || shadows_enclosing_variables(tree, method, context) {
        return;
    }
    let message = format!("Anonymous class of {}: use a lambda", simple_name(&written));
    let diagnostic = Diagnostic::new(Rule::AnonymousClassToLambda, tree.start, message);
    let lambda = lambda_text(tree, member, method, matches!(target, Target::Argument), context);
    diagnostics.push(match lambda {
        Some(lambda) => diagnostic.with_fix(vec![Edit::new(tree.start..tree.end, lambda)]),
        None => diagnostic,
    });
}

/// Whether the method is one a lambda can stand for: with a body, without type parameters, `synchronized` and
/// annotations other than `@Override`.
fn is_plain_method(method: &MethodDecl, unit: &Tree) -> bool {
    let is_override = |a: &Tree| has_annotation(std::slice::from_ref(a), &["java.lang.Override"], unit);
    method.ret.is_some()
        && method.body.is_some()
        && method.type_params.is_empty()
        && method.receiver.is_none()
        && !method.mods.has(Modifier::Synchronized)
        && method.mods.annotations.iter().all(is_override)
}

/// The simple names of the members of the functional interface the type names, which the anonymous class inherits;
/// `None` if it names no known functional interface.
fn interface_members(ident: &Tree, written: &str, context: &Context) -> Option<Vec<String>> {
    let unit = context.ancestors.first()?;
    let is_jdk = JDK_INTERFACES.iter().any(|qualified| {
        if qualified.starts_with("java.lang.") {
            is_java_lang_type(ident, qualified, unit)
        } else {
            names_type(ident, qualified, unit)
        }
    });
    if is_jdk {
        return Some(JDK_DEFAULT_METHODS.iter().map(|m| m.to_string()).collect());
    }
    let candidates = type_name_candidates(written, &scope(context), unit);
    let in_file = functional_interface_members(unit);
    if let Some((_, members)) = in_file.into_iter().find(|(name, _)| candidates.first() == Some(name)) {
        return Some(members);
    }
    let project = context.project?;
    let declared = candidates.iter().find(|c| project.declares_qualified_type(c))?;
    project.functional_interface_members(declared).map(<[String]>::to_vec)
}

/// The anonymous class's name as if it were a member type of the innermost named class enclosing it
/// (`a.b.Outer.Inner.<anonymous>`), for resolving the interface's name with `type_name_candidates`.
fn scope(context: &Context) -> String {
    let unit = context.ancestors[0];
    let classes = context.ancestors.iter().filter_map(|a| match &a.kind {
        K::Class(class) => Some(class.name.as_str()),
        _ => None,
    });
    let package = package_name(unit);
    let names = std::iter::once(package.as_str()).filter(|p| !p.is_empty()).chain(classes);
    names.chain(["<anonymous>"]).collect::<Vec<_>>().join(".")
}

/// Where the anonymous class is, if its interface is the target type there.
fn target<'t>(tree: &'t Tree, ident: &Tree, context: &Context<'t>) -> Option<Target<'t>> {
    let compact = |tree: &Tree| context.source(tree).split_whitespace().collect::<String>();
    let is_diamond = matches!(&ident.kind, K::Parameterized { args, .. } if args.is_empty());
    let is_interface = |ty: &Tree| {
        compact(ty) == compact(ident)
            || is_diamond && qualified_name(ty).is_some_and(|t| Some(t) == qualified_name(ident))
    };
    let initializes = |var: &'t VarDecl| var.init.as_deref().is_some_and(|i| std::ptr::eq(i, tree));
    let is_arg = |args: &[Tree]| args.iter().any(|a| std::ptr::eq(a, tree));
    match &context.parent()?.kind {
        K::Vars(vars) => {
            let var = vars.iter().find(|v| initializes(v))?;
            var.ty.as_deref().is_some_and(is_interface).then_some(Target::Variable(&var.name))
        }
        K::Var(var) if initializes(var) => {
            var.ty.as_deref().is_some_and(is_interface).then_some(Target::Variable(&var.name))
        }
        K::Assign { op, lhs, rhs } if op == "=" && std::ptr::eq(&**rhs, tree) => {
            let K::Ident(name) = &lhs.kind else { return None };
            let parent = context.parent()?;
            let ancestors = &context.ancestors[..context.ancestors.len() - 1];
            let Some(Declared::Var(var)) = declaration(parent, ancestors, name, context) else { return None };
            var.ty.as_deref().is_some_and(is_interface).then_some(Target::Variable(name))
        }
        K::Return(Some(_)) => {
            let enclosing = context.ancestors.iter().rev().find(|a| matches!(a.kind, K::Method(_) | K::Lambda { .. }));
            let K::Method(method) = &enclosing?.kind else { return None };
            method.ret.as_deref().is_some_and(is_interface).then_some(Target::Return)
        }
        K::MethodInvocation { select, args, .. } if is_arg(args) => {
            let name = match &select.kind {
                // The overloads of `this(...)` and `super(...)` are not looked up.
                K::Ident(name) if name == "this" || name == "super" => return None,
                K::Ident(name) | K::MemberSelect { name, .. } => name,
                _ => return None,
            };
            let overloaded = || declared_method_count(context.ancestors[0], name, args.len()) > 1;
            (!GENERIC_PARAMETER_METHODS.contains(&name.as_str()) && !overloaded()).then_some(Target::Argument)
        }
        K::NewClass { ident: class, args, .. } if is_arg(args) => {
            let class = qualified_name(class)?;
            let constructors = declared_constructor_count(context.ancestors[0], simple_name(&class), args.len());
            (constructors <= 1).then_some(Target::Argument)
        }
        _ => None,
    }
}

/// The number of methods of the name and number of parameters that the file declares.
fn declared_method_count(unit: &Tree, name: &str, params: usize) -> usize {
    let mut count = 0;
    for_each_descendant(unit, &mut |tree, _| {
        count += matches!(&tree.kind, K::Method(m) if m.ret.is_some() && m.name == name && m.params.len() == params)
            as usize;
        true
    });
    count
}

/// The number of constructors with the number of parameters that the classes of the simple name in the file declare.
fn declared_constructor_count(unit: &Tree, class: &str, params: usize) -> usize {
    let mut count = 0;
    for_each_descendant(unit, &mut |tree, _| {
        if let K::Class(decl) = &tree.kind
            && decl.name == class
        {
            let is_constructor =
                |m: &&Tree| matches!(&m.kind, K::Method(m) if m.ret.is_none() && m.params.len() == params);
            count += decl.members.iter().filter(is_constructor).count();
        }
        true
    });
    count
}

/// Whether the method body uses `this`, `super` or one of the simple names.
fn refers_to_instance_or_names(block: &Tree, names: &HashSet<&str>) -> bool {
    let mut found = false;
    for_each_descendant(block, &mut |tree, _| {
        found |= match &tree.kind {
            K::Ident(name) => name == "this" || name == "super" || names.contains(name.as_str()),
            K::MemberSelect { name, .. } => name == "super",
            _ => false,
        };
        !found
    });
    found
}

/// Whether the method declares a parameter or variable with the name of a variable declared in the member of the
/// enclosing class that contains the anonymous class.
fn shadows_enclosing_variables(tree: &Tree, method: &MethodDecl, context: &Context) -> bool {
    let is_class_body = |t: &Tree| matches!(t.kind, K::Class(_) | K::NewClass { body: Some(_), .. });
    let ancestors = &context.ancestors;
    let member = match ancestors.iter().rposition(|a| is_class_body(a)) {
        Some(i) if i + 1 < ancestors.len() => ancestors[i + 1],
        _ => return false,
    };
    let mut declared = method.params.iter().map(|p| p.name.clone()).collect::<HashSet<_>>();
    declared.extend(method.body.as_deref().map(|body| declared_names(body, None)).unwrap_or_default());
    let enclosing = declared_names(member, Some(tree));
    !declared.is_disjoint(&enclosing)
}

/// The names of the variables and parameters declared in `root`, also of `root` itself if it is a method, outside
/// class bodies and `skip`.
fn declared_names(root: &Tree, skip: Option<&Tree>) -> HashSet<String> {
    let mut names = HashSet::new();
    let add = |tree: &Tree, names: &mut HashSet<String>| match &tree.kind {
        K::Method(method) => names.extend(method.params.iter().map(|p| p.name.clone())),
        K::Vars(vars) => names.extend(vars.iter().map(|v| v.name.clone())),
        K::Var(var) | K::ForEach { var, .. } | K::BindingPattern { var } => {
            names.insert(var.name.clone());
        }
        K::Lambda { params, .. } => names.extend(params.iter().map(|p| p.name.clone())),
        K::Try { catches, .. } => names.extend(catches.iter().map(|c| c.param.name.clone())),
        _ => {}
    };
    add(root, &mut names);
    for_each_descendant(root, &mut |tree, _| {
        if skip.is_some_and(|s| std::ptr::eq(s, tree))
            || matches!(tree.kind, K::Class(_) | K::NewClass { body: Some(_), .. })
        {
            return false;
        }
        add(tree, &mut names);
        true
    });
    names
}

/// The lambda for the anonymous class `tree` with the method `member`, with typed parameters and a single expression
/// statement kept as a block in an argument; `None` if a comment outside the method's body would be lost.
fn lambda_text(
    tree: &Tree,
    member: &Tree,
    method: &MethodDecl,
    is_argument: bool,
    context: &Context,
) -> Option<String> {
    let block = method.body.as_deref()?;
    let outside_body =
        context.tokens().comments_in(tree.start..tree.end).any(|c| c.start < block.start || c.end > block.end);
    if outside_body {
        return None;
    }
    let params = match &method.params[..] {
        [] => "()".to_string(),
        params if is_argument => {
            format!("({})", params.iter().map(|p| &context.text[p.start..p.end]).collect::<Vec<_>>().join(", "))
        }
        [param] => param.name.clone(),
        params => format!("({})", params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")),
    };
    let is_void = method.ret.as_deref().is_some_and(|r| matches!(&r.kind, K::Primitive(p) if p == "void"));
    let K::Block { stmts, .. } = &block.kind else { return None };
    let expression = match &stmts[..] {
        _ if context.tokens().has_comment(block.start..block.end) => None,
        [Tree { kind: K::Return(Some(expression)), .. }] => Some(expression),
        [Tree { kind: K::ExprStmt(expression), .. }] if is_void && !is_argument => Some(expression),
        _ => None,
    };
    let body = match expression {
        Some(expression) => context.source(expression).to_string(),
        None => dedented(
            context.source(block),
            line_indentation(member.start, context.text),
            line_indentation(tree.start, context.text),
        ),
    };
    Some(format!("{params} -> {body}"))
}

/// The block with the lines after the first moved from the member's indentation to the anonymous class's, unless a
/// non-blank line is indented less than the member.
fn dedented(block: &str, member_indentation: &str, class_indentation: &str) -> String {
    let Some(extra) = member_indentation.strip_prefix(class_indentation).map(str::len) else {
        return block.to_string();
    };
    let mut lines = block.split('\n');
    let first = lines.next().unwrap_or_default();
    let rest: Vec<&str> = lines.collect();
    let indented = |line: &&str| line.trim().is_empty() || line.len() >= extra && line[..extra].trim().is_empty();
    if !rest.iter().all(indented) {
        return block.to_string();
    }
    let moved = rest
        .iter()
        .map(|line| if line.trim().is_empty() { line.trim_start_matches([' ', '\t']) } else { &line[extra..] });
    std::iter::once(first).chain(moved).collect::<Vec<_>>().join("\n")
}
