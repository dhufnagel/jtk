//! M062–M064: `final` on parameters, local variables and instance fields, the opposites of M011, M015 and M012.

mod common;
use common::{fixed, messages, unsafe_fixed, violations, violations_with_options};

#[test]
fn final_parameters_of_methods_constructors_lambdas_and_catch() {
    let source = "class A {
    A(final int a) {}
    void f(final String s, int t, final int... rest) {}
    abstract void g(final int u);
    Object l = (final String x, final String y) -> x + y;
    Object m = (String z) -> z;
    void h() {
        try { } catch (final Exception e) { }
    }
}
";
    assert_eq!(
        violations("M062", source),
        ["2:7 M062", "3:12 M062", "3:35 M062", "4:21 M062", "5:17 M062", "5:33 M062", "8:24 M062"]
    );
    assert_eq!(messages("M062", source)[1], "Parameter 's' should not be final");
}

#[test]
fn fix_final_parameters_keeps_annotations_and_comments() {
    let source = "class A {
    void f(@Nullable final String s, final @Valid Object o, final /* c */ int i, final\tlong l) {}
    void g(@A
           final
           int x,
           @B final
           int y) {}
    Object l = (final var x) -> x;
}
";
    let expected = "class A {
    void f(@Nullable String s, @Valid Object o, /* c */ int i, long l) {}
    void g(@A
           int x,
           @B
           int y) {}
    Object l = (var x) -> x;
}
";
    assert_eq!(fixed("M062", source), expected);
    assert_eq!(fixed("M062", expected), expected);
}

#[test]
fn final_local_variables_including_loops_resources_and_patterns() {
    let source = "class A {
    final int field = 1;
    void f(Object o, Iterable<String> l) throws Exception {
        final int a = 1;
        final var b = 2, c = 3;
        int d = 4;
        for (final int i = 0; ; ) { }
        for (final String s : l) { }
        try (final var in = open()) { }
        if (o instanceof final String t) { }
        Object x = new Object() { final int g = 1; };
        class Local { final int h = 1; }
    }
}
";
    assert_eq!(
        violations("M063", source),
        ["4:9 M063", "5:9 M063", "7:14 M063", "8:14 M063", "9:14 M063", "10:26 M063"]
    );
    assert_eq!(
        messages("M063", source)[..2],
        ["Variable 'a' should not be final", "Variables 'b', 'c' should not be final"]
    );
}

#[test]
fn fix_final_local_variables() {
    let source = "class A {
    void f(Iterable<String> l) {
        @SuppressWarnings(\"x\") final int a = 1;
        final @Nonnull var b = 2;
        // comment
        final
        String c = \"\";
        for (final String s : l) { }
    }
}
";
    let expected = "class A {
    void f(Iterable<String> l) {
        @SuppressWarnings(\"x\") int a = 1;
        @Nonnull var b = 2;
        // comment
        String c = \"\";
        for (String s : l) { }
    }
}
";
    assert_eq!(fixed("M063", source), expected);
}

#[test]
fn final_instance_fields_of_classes_and_enums() {
    let source = "class InvoiceService {
    private final Clock clock;
    static final int MAX = 1;
    final static int MIN = 0;
    private final int a = 1, b = 2;
    volatile int c;
    Object o = new Object() { final int d = 1; };
}
enum E {
    X { final int e = 1; };
    private final String f = null;
}
interface I { final int G = 1; }
record R(int h) { static final int I = 1; }
";
    assert_eq!(violations("M064", source), ["2:13 M064", "5:13 M064", "7:31 M064", "10:9 M064", "11:13 M064"]);
    assert_eq!(
        messages("M064", source)[..2],
        ["Field 'clock' should not be final", "Fields 'a', 'b' should not be final"]
    );
}

#[test]
fn fix_final_fields() {
    let source = "class A {
    @Inject final Clock clock;
    private final transient List<String> names = new ArrayList<>();
    @Deprecated
    final
    Object o = null;
}
";
    let expected = "class A {
    @Inject Clock clock;
    private transient List<String> names = new ArrayList<>();
    @Deprecated
    Object o = null;
}
";
    assert_eq!(fixed("M064", source), expected);
}

#[test]
fn final_constant_fields_have_an_unsafe_fix() {
    // Without `final`, LABEL would no longer be a constant variable, and `case LABEL` would not compile.
    let source = "class A {
    final String LABEL = \"a\" + 1;
    final int SIZE = -(2 * 3);
    final Integer BOXED = 1;
    final String computed = String.valueOf(1);
}
";
    let expected = "class A {
    final String LABEL = \"a\" + 1;
    final int SIZE = -(2 * 3);
    Integer BOXED = 1;
    String computed = String.valueOf(1);
}
";
    assert_eq!(violations("M064", source).len(), 4);
    assert_eq!(fixed("M064", source), expected);
    assert_eq!(
        unsafe_fixed("M064", source),
        expected.replace("final String LABEL", "String LABEL").replace("final int", "int")
    );
}

#[test]
fn final_fields_only_in_annotated_classes() {
    let options = "M064 = { only-annotated = [\"jakarta.enterprise.context.ApplicationScoped\"] }";
    let source = "import jakarta.enterprise.context.ApplicationScoped;
@ApplicationScoped
class Service {
    final Clock clock;
    class Nested { final int a = 1; }
}
class Other { final int b = 1; }
";
    assert_eq!(violations_with_options("M064", options, source), ["4:5 M064 Field 'clock' should not be final"]);
}

#[test]
fn final_local_constant_in_case_label_has_an_unsafe_fix() {
    let source = "class A {
    int f(int v) {
        final int one = 1;
        final int two = 2;
        switch (v) {
            case one: return 1;
        }
        return two;
    }
}
";
    let expected = source.replace("final int two", "int two");
    assert_eq!(fixed("M063", source), expected);
    assert_eq!(unsafe_fixed("M063", source), expected.replace("final int one", "int one"));
}

#[test]
fn final_local_constant_in_annotation_value_has_an_unsafe_fix() {
    let source = "class A {
    void f() {
        final String unchecked = \"unchecked\";
        @SuppressWarnings(unchecked) java.util.List<String> l = null;
    }
}
";
    assert_eq!(fixed("M063", source), source);
    assert_eq!(unsafe_fixed("M063", source), source.replace("final String", "String"));
}
