//! The rule S165 (`opt.get()` in a lambda of the same `Optional`) and its fix.

mod common;
use common::{fixed, messages, unsafe_fixed, violations};

#[test]
fn reports_get_of_the_receiver_in_its_lambda() {
    let source = "import java.util.Optional;
class C {
    Optional<String> field;
    void f(Optional<String> opt) {
        opt.map(x -> opt.get().length());
        opt.filter(x -> !opt.orElseThrow().isEmpty());
        opt.ifPresent(x -> {
            System.out.println(opt.get());
        });
        field.flatMap(s -> Optional.of(field.get().trim()));
    }
}
";
    assert_eq!(violations("S165", source), ["5:22 S165", "6:26 S165", "8:32 S165", "10:40 S165"]);
    assert_eq!(
        messages("S165", "class C { void f(java.util.Optional<String> o) { o.map(s -> o.get()); } }"),
        ["o.get() in a lambda of o.map(): use the lambda parameter s"]
    );
    assert_eq!(
        fixed("S165", source),
        "import java.util.Optional;
class C {
    Optional<String> field;
    void f(Optional<String> opt) {
        opt.map(x -> x.length());
        opt.filter(x -> !x.isEmpty());
        opt.ifPresent(x -> {
            System.out.println(x);
        });
        field.flatMap(s -> Optional.of(field.get().trim()));
    }
}
"
    );
    // A method called in the lambda may change the field before the get.
    assert_eq!(unsafe_fixed("S165", source).lines().nth(9), Some("        field.flatMap(s -> Optional.of(s.trim()));"));
    let local = "class C {
    void f() {
        java.util.Optional<String> v = find();
        v.map(x -> v.get());
    }
}
";
    assert_eq!(fixed("S165", local).lines().nth(3), Some("        v.map(x -> x);"));
}

#[test]
fn reports_primitive_optionals_and_the_first_lambda_of_if_present_or_else() {
    let source = "import java.util.*;
class C {
    void f(OptionalInt i, Optional<String> o) {
        i.ifPresent(v -> use(i.getAsInt()));
        i.ifPresentOrElse(v -> use(i.orElseThrow()), () -> use(i.getAsInt()));
        o.ifPresentOrElse(v -> use(o.get()), () -> use(o.get()));
        i.map(v -> i.getAsInt());
        i.ifPresent(v -> use(i.get()));
    }
}
";
    assert_eq!(violations("S165", source), ["4:30 S165", "5:36 S165", "6:36 S165"]);
    assert_eq!(
        fixed("S165", source).lines().skip(3).take(3).collect::<Vec<_>>(),
        [
            "        i.ifPresent(v -> use(v));",
            "        i.ifPresentOrElse(v -> use(v), () -> use(i.getAsInt()));",
            "        o.ifPresentOrElse(v -> use(v), () -> use(o.get()));",
        ]
    );
}

#[test]
fn needs_a_variable_declared_as_java_util_optional() {
    let source = "import java.util.Optional;
class C {
    Optional<String> field;
    void f(Optional<String> opt, Holder h, java.util.Optional<String> q) {
        var v = Optional.of(\"x\");
        v.map(x -> v.get());
        Holder o = h;
        o.map(x -> o.get());
        this.field.map(x -> this.field.get());
        opt.map(x -> other().get());
        opt.orElseGet(() -> opt.get());
        opt.get();
        q.map(x -> q.get());
    }
}
";
    assert_eq!(violations("S165", source), ["13:20 S165"]);
    let guava = "import com.google.common.base.Optional;
class C { void f(Optional<String> o) { o.transform(x -> o.get()); o.map(x -> o.get()); } }";
    assert!(violations("S165", guava).is_empty());
}

#[test]
fn skips_reassigned_shadowed_and_inner_names() {
    let source = "import java.util.Optional;
class C {
    Optional<String> opt;
    void f(Optional<String> p) {
        p.map(x -> { x = \"y\"; return p.get(); });
        opt.map(x -> { opt = Optional.empty(); return opt.get(); });
        opt.map(opt -> opt.get());
        opt.map(x -> { Optional<String> opt = Optional.of(\"y\"); return opt.get(); });
        p.map(x -> new Object() { String g() { return p.get(); } });
    }
}
";
    assert!(violations("S165", source).is_empty());
}

#[test]
fn skips_fields_assigned_through_a_member_select() {
    let source = "import java.util.Optional;
class C {
    Optional<String> opt;
    static Optional<String> s;
    void f() {
        opt.map(x -> { this.opt = Optional.empty(); return opt.get(); });
        opt.map(x -> { C.this.opt = Optional.empty(); return opt.get(); });
        s.map(x -> { C.s = Optional.empty(); return s.get(); });
    }
}
";
    assert!(violations("S165", source).is_empty());
}

#[test]
fn reports_a_nested_lambda_on_the_same_optional_once() {
    let source = "class C {
    void f(java.util.Optional<String> o) {
        o.map(x -> o.filter(y -> o.get().isEmpty()).map(y -> o.get() + x));
    }
}
";
    // The receiver of the second lambda is `o.filter(...)`, not `o`: its get belongs to the lambda of `o.map`.
    assert_eq!(violations("S165", source), ["3:34 S165", "3:62 S165"]);
    assert_eq!(
        fixed("S165", source),
        "class C {
    void f(java.util.Optional<String> o) {
        o.map(x -> o.filter(y -> y.isEmpty()).map(y -> x + x));
    }
}
"
    );
}

#[test]
fn has_no_fix_for_unnamed_or_typed_parameters_or_comments() {
    let source = "class C {
    void f(java.util.Optional<String> o) {
        o.ifPresent(_ -> use(o.get()));
        o.map((Object x) -> o.get());
        o.map(x -> o /* the value */ .get());
        o.map(x -> /* keep */ o.get() /* me */);
    }
}
";
    assert_eq!(violations("S165", source), ["3:30 S165", "4:29 S165", "5:20 S165", "6:31 S165"]);
    assert_eq!(
        messages("S165", source)[0],
        "o.get() in a lambda of o.ifPresent(): name the lambda parameter and use it"
    );
    assert_eq!(
        fixed("S165", source),
        "class C {
    void f(java.util.Optional<String> o) {
        o.ifPresent(_ -> use(o.get()));
        o.map((Object x) -> o.get());
        o.map(x -> o /* the value */ .get());
        o.map(x -> /* keep */ x /* me */);
    }
}
"
    );
}
