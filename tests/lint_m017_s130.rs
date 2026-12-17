//! The rules M017 (anonymous class replaceable by a lambda) and S130 (lambda replaceable by a method reference) and
//! their fixes.

mod common;
use std::sync::Arc;

use common::{fixed, messages, violations, violations_in_java};
use jtk::lint::{ProjectIndex, Selection, Settings, lint_file};

/// The lines of the violations of M017 in `source`, linted with the project's other files `others`.
fn m017_lines_in_project(others: &[&str], source: &str) -> Vec<usize> {
    let indexes = others.iter().chain([&source]).map(|text| ProjectIndex::of_file(text));
    let project = Some(Arc::new(ProjectIndex::merge(indexes)));
    let selection = Selection::new(vec!["M017".to_string()], vec![]).unwrap();
    let settings = Settings { project, ..selection.into() };
    let diagnostics = lint_file(source, None, &settings).unwrap();
    diagnostics.iter().map(|d| source[..d.offset].lines().count()).collect()
}

#[test]
fn m017_replaces_an_anonymous_runnable_argument_by_a_lambda() {
    let source = "class C {
    void f(java.util.concurrent.ExecutorService executor) {
        executor.submit(new Runnable() {
            @Override
            public void run() {
                work();
            }
        });
    }
}
";
    assert_eq!(violations("M017", source), ["3:25 M017"]);
    assert_eq!(messages("M017", source), ["Anonymous class of Runnable: use a lambda"]);
    // As an argument a statement stays a block: `() -> work()` would also fit `submit(Callable)` if `work()`
    // returns a value.
    assert_eq!(
        fixed("M017", source),
        "class C {
    void f(java.util.concurrent.ExecutorService executor) {
        executor.submit(() -> {
            work();
        });
    }
}
"
    );
    assert!(violations_in_java("M017", 7, source).is_empty());
}

#[test]
fn m017_uses_an_expression_lambda_for_a_single_expression_or_return() {
    let source = "import java.util.Comparator;
import java.util.function.*;
class C {
    Runnable r = new Runnable() {
        public void run() {
            work();
        }
    };
    Comparator<String> byLength = new Comparator<String>() {
        @Override
        public int compare(String a, String b) {
            return a.length() - b.length();
        }
    };
    Function<String, Integer> length() {
        return new Function<String, Integer>() {
            @Override
            public Integer apply(String s) {
                return s.length();
            }
        };
    }
}
";
    assert_eq!(violations("M017", source), ["4:18 M017", "9:35 M017", "16:16 M017"]);
    assert_eq!(
        fixed("M017", source),
        "import java.util.Comparator;
import java.util.function.*;
class C {
    Runnable r = () -> work();
    Comparator<String> byLength = (a, b) -> a.length() - b.length();
    Function<String, Integer> length() {
        return s -> s.length();
    }
}
"
    );
}

#[test]
fn m017_keeps_a_block_body_and_its_comments() {
    let source = "class C {
    void f() {
        Runnable r;
        r = new Runnable() {
            @Override
            public void run() {
                // first
                a();
                b();
            }
        };
    }
}
";
    assert_eq!(
        fixed("M017", source),
        "class C {
    void f() {
        Runnable r;
        r = () -> {
            // first
            a();
            b();
        };
    }
}
"
    );
}

#[test]
fn m017_keeps_explicit_parameter_types_in_arguments() {
    let source = "import java.util.*;
class C {
    void f(List<String> list) {
        Collections.sort(list, new Comparator<String>() {
            public int compare(final String a, String b) {
                return a.compareTo(b);
            }
        });
    }
}
";
    assert_eq!(
        fixed("M017", source).lines().nth(3),
        Some("        Collections.sort(list, (final String a, String b) -> a.compareTo(b));")
    );
}

#[test]
fn m017_reports_functional_interfaces_of_the_file() {
    let source = "class C {
    @FunctionalInterface
    interface Task {
        int LIMIT = 3;
        void execute(int n);
        default void twice() {}
    }
    interface Plain {
        void go();
    }
    Task task = new Task() {
        public void execute(int n) {
            System.out.println(n);
        }
    };
    Task limited = new Task() {
        public void execute(int n) {
            System.out.println(LIMIT);
        }
    };
    Task doubled = new Task() {
        public void execute(int n) {
            twice();
        }
    };
    Plain plain = new Plain() {
        public void go() {
            System.out.println();
        }
    };
}
";
    // Members of the interface are not in scope in a lambda; an interface without `@FunctionalInterface` may get
    // more abstract methods.
    assert_eq!(violations("M017", source), ["11:17 M017"]);
    assert_eq!(fixed("M017", source).lines().nth(10), Some("    Task task = n -> System.out.println(n);"));
}

#[test]
fn m017_skips_what_a_lambda_cannot_express() {
    let source = "import java.util.concurrent.Callable;
class C {
    int count;
    void f(int x) {
        Runnable withField = new Runnable() {
            int calls;
            public void run() { calls++; }
        };
        Runnable withThis = new Runnable() {
            public void run() { register(this); }
        };
        Runnable withObjectMethod = new Runnable() {
            public void run() { System.out.println(toString()); }
        };
        Runnable recursive = new Runnable() {
            public void run() { if (count-- > 0) run(); }
        };
        Runnable self = new Runnable() {
            public void run() { schedule(self); }
        };
        Runnable shadowing = new Runnable() {
            public void run() { int x = 1; use(x); }
        };
        Runnable synchronizedRun = new Runnable() {
            public synchronized void run() { use(1); }
        };
        Runnable annotated = new Runnable() {
            @Deprecated public void run() { use(1); }
        };
        Runnable twoMethods = new Runnable() {
            public void run() { helper(); }
            void helper() {}
        };
        Callable<String> withInitializer = new Callable<String>() {
            { count++; }
            public String call() { return \"\"; }
        };
        Object notFunctionalTarget = new Runnable() {
            public void run() { use(1); }
        };
        var inferred = new Runnable() {
            public void run() { use(1); }
        };
        new Runnable() {
            public void run() { use(1); }
        }.run();
        java.util.List.of(new Runnable() {
            public void run() { use(1); }
        });
        Thread thread = new Thread() {
            public void run() { use(1); }
        };
    }
}
";
    assert!(violations("M017", source).is_empty(), "{:?}", violations("M017", source));
}

#[test]
fn m017_resolves_jdk_interfaces_through_imports() {
    let source = "import com.acme.Supplier;
class C {
    Supplier<String> own = new Supplier<String>() {
        public String get() { return \"\"; }
    };
    java.util.function.Supplier<String> jdk = new java.util.function.Supplier<String>() {
        public String get() { return \"\"; }
    };
}
";
    assert_eq!(violations("M017", source), ["6:47 M017"]);
}

#[test]
fn m017_reports_without_fix_when_comments_would_be_lost() {
    let source = "class C {
    Runnable r = new Runnable() {
        /** Runs. */
        public void run() {
            work();
        }
    };
}
";
    assert_eq!(violations("M017", source), ["2:18 M017"]);
    assert_eq!(fixed("M017", source), source);
}

#[test]
fn m017_skips_arguments_of_overloaded_methods_of_the_file() {
    let source = "class C {
    void run(Runnable r) {}
    void run(java.util.concurrent.Callable<String> c) {}
    void f() {
        run(new Runnable() {
            public void run() { work(); }
        });
    }
}
";
    assert!(violations("M017", source).is_empty());
}

#[test]
fn m017_finds_functional_interfaces_in_the_project_index() {
    let task = "package a;
@FunctionalInterface
public interface Task {
    void execute();
}
";
    let plain = "package a;
public interface Plain {
    void execute();
}
";
    let extending = "package a;
@FunctionalInterface
public interface Extending extends Runnable {}
";
    let source = "package a;
class C {
    Task task = new Task() {
        public void execute() { work(); }
    };
    Plain plain = new Plain() {
        public void execute() { work(); }
    };
    Extending extending = new Extending() {
        public void run() { work(); }
    };
}
";
    assert_eq!(m017_lines_in_project(&[task, plain, extending], source), [3]);
    assert!(violations("M017", source).is_empty());
}

#[test]
fn s130_replaces_calls_that_pass_the_parameters_through() {
    let source = "import java.util.*;
class C {
    void f(List<String> list, Map<String, Integer> map, List<String> other) {
        list.forEach(x -> System.out.println(x));
        map.merge(\"a\", 1, (a, b) -> Math.max(a, b));
        Optional.<List<String>>empty().orElseGet(() -> new ArrayList<>());
        list.stream().map((String s) -> s.trim());
        list.forEach(s -> other.add(s));
        list.stream().filter(s -> {
            return this.accepts(s);
        });
        list.removeIf(s -> isBlank(s));
    }
    boolean accepts(String s) { return true; }
    static boolean isBlank(String s) { return s.isBlank(); }
}
";
    assert_eq!(
        violations("S130", source),
        ["4:22 S130", "5:27 S130", "6:50 S130", "7:27 S130", "8:22 S130", "9:30 S130", "12:23 S130"]
    );
    assert_eq!(
        messages("S130", "class C { Runnable r = () -> System.gc(); }"),
        ["Use the method reference System::gc"]
    );
    assert_eq!(
        fixed("S130", source),
        "import java.util.*;
class C {
    void f(List<String> list, Map<String, Integer> map, List<String> other) {
        list.forEach(System.out::println);
        map.merge(\"a\", 1, Math::max);
        Optional.<List<String>>empty().orElseGet(ArrayList::new);
        list.stream().map(String::trim);
        list.forEach(other::add);
        list.stream().filter(this::accepts);
        list.removeIf(C::isBlank);
    }
    boolean accepts(String s) { return true; }
    static boolean isBlank(String s) { return s.isBlank(); }
}
"
    );
    assert!(violations_in_java("S130", 7, source).is_empty());
}

#[test]
fn s130_skips_lambdas_a_method_reference_would_change() {
    let source = "import java.util.*;
class C {
    List<String> field;
    final List<String> constant = new ArrayList<>();
    void f(List<String> list) {
        list.forEach(x -> field.add(x));
        list.forEach(x -> constant.add(x));
        list.forEach(x -> supplier().add(x));
        list.forEach(x -> x.trim());
        list.forEach((Integer i) -> i.toString());
        list.forEach(x -> System.out.println(x, x));
        list.forEach((a, b) -> Math.max(b, a));
        list.forEach(x -> inherited(x));
        list.forEach(x -> System.out.println(x.trim()));
        list.forEach(x -> new ArrayList<>(x) {});
        list.forEach(x -> x.equals(x));
        list.forEach(x -> /* print */ System.out.println(x));
        list.forEach(x -> System.out.<String>println(x));
        list.stream().map(x -> Integer.toString(x));
        list.forEach(s -> Holder.current.accept(s));
        list.forEach(s -> {
            instance(s);
        });
    }
    static void g(List<String> list) {
        list.forEach(x -> instance(x));
    }
    void instance(String s) {}
    List<String> supplier() { return null; }
}
";
    // `constant` is a final field: reported. A comment keeps the lambda unfixed. A block with an expression statement
    // is void-compatible only, `this::instance` would not be.
    assert_eq!(violations("S130", source), ["7:22 S130", "17:22 S130"]);
    assert_eq!(
        fixed("S130", source).lines().nth(16),
        Some("        list.forEach(x -> /* print */ System.out.println(x));")
    );
}

#[test]
fn s130_applies_to_the_lambdas_that_m017_creates() {
    let source = "import java.util.function.Consumer;
class C {
    Consumer<String> printer = new Consumer<String>() {
        @Override
        public void accept(String s) {
            System.out.println(s);
        }
    };
}
";
    assert_eq!(fixed("M017,S130", source).lines().nth(2), Some("    Consumer<String> printer = System.out::println;"));
}

#[test]
fn m017_skips_targets_written_differently() {
    // The lambda's parameters would get the target's type arguments: `Object` for the raw type.
    let source = "import java.util.*;
import java.util.function.Function;
class C {
    Comparator raw = new Comparator<String>() {
        public int compare(String a, String b) {
            return a.length() - b.length();
        }
    };
    Function<?, ?> wildcard = new Function<String, Integer>() {
        public Integer apply(String s) { return s.length(); }
    };
    Comparator<String> diamond = new Comparator<>() {
        public int compare(String a, String b) { return 0; }
    };
}
";
    assert_eq!(violations("M017", source), ["12:34 M017"]);
}

#[test]
fn m017_skips_overloaded_constructors_and_collections_of_objects() {
    let source = "import java.util.*;
import java.util.function.Supplier;
class C {
    C(Supplier<String> s) {}
    C(java.util.concurrent.Callable<String> c) {}
    C(int i) {
        this(new Supplier<String>() {
            public String get() { return \"x\"; }
        });
    }
    void f(List<Object> objects) {
        new C(new Supplier<String>() {
            public String get() { return \"x\"; }
        });
        objects.add(new Runnable() {
            public void run() { work(); }
        });
    }
}
";
    assert!(violations("M017", source).is_empty(), "{:?}", violations("M017", source));
}
