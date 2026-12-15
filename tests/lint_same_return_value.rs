//! Tests of A065: methods that always return the same constant.

mod common;

use common::*;

#[test]
fn reports_a_private_method_returning_a_literal() {
    let source = r#"
class A {
    private String defaultCurrency() { return "EUR"; }
}
"#;
    assert_eq!(violations("A065", source), ["3:20 A065"]);
    assert_eq!(messages("A065", source), [r#"method always returns "EUR""#]);
}

#[test]
fn reports_constants_returned_on_every_path() {
    let source = r#"
import java.util.function.Supplier;
class A {
    static final int DEFAULT = 5;
    enum Color { RED, GREEN }
    private int branches(boolean a) { return 0; }
    private int f() { if (a) return 1; return 1; }
    private long g() { if (a) { return -1L; } else { return -1L; } }
    private static int h() { return DEFAULT; }
    private Color i() { if (a) return Color.RED; log(); return Color.RED; }
    private boolean j() { switch (k) { case 1: return true; default: return (true); } }
    private int k() { Supplier<Integer> s = () -> { return 2; }; return 3; }
    private Object l() { return new Object() { int m() { return 4; } }; }
    private double m() { return -1.5; }
    private int n() { return Integer.MAX_VALUE; }
    private char o() { return 'x'; }
}
"#;
    assert_eq!(lines_of("A065", source), [7, 8, 9, 10, 11, 12, 14, 15, 16]);
    assert_eq!(
        messages("A065", source),
        [
            "method always returns 1",
            "method always returns -1L",
            "method always returns DEFAULT",
            "method always returns Color.RED",
            "method always returns true",
            "method always returns 3",
            "method always returns -1.5",
            "method always returns Integer.MAX_VALUE",
            "method always returns 'x'",
        ]
    );
}

#[test]
fn skips_different_or_variable_values() {
    let source = r#"
class A {
    final int LIMIT = 3;
    static final int ONE = 1;
    private int literals() { if (a) return 1; return 2; }
    private long types() { if (a) return 1; return 1L; }
    private int spelling() { if (a) return ONE; return A.ONE; }
    private int mixed() { if (a) return 1; return count(); }
    private Object nothing() { return null; }
    private int limit() { return LIMIT; }
    private int local() { int x = 1; return x; }
    private int field() { return this.ONE; }
    private int sum() { return 1 + 1; }
    private String call() { return name().toUpperCase(); }
    private int noReturn() { throw new IllegalStateException(); }
}
"#;
    assert_eq!(violations("A065", source), Vec::<String>::new());
}

#[test]
fn skips_names_of_variables() {
    let source = r#"
class A {
    static int MODE;
    int FOO;
    class Inner {
        private int outer() { return MODE; }
        private int outerThis() { return A.this.FOO; }
    }
    private int local() { int N = read(); return N; }
    private int blank() { final int LIMIT; LIMIT = read(); return LIMIT; }
}
"#;
    assert_eq!(violations("A065", source), Vec::<String>::new());
}

#[test]
fn names_a_text_block_without_its_lines() {
    let source = "class A {\n    private String f() {\n        return \"\"\"\n            hello\n            \"\"\";\n    }\n}\n";
    assert_eq!(messages("A065", source), ["method always returns the same text block"]);
}

#[test]
fn skips_idioms_that_need_a_method() {
    let source = r#"
class A implements java.io.Serializable {
    static final A INSTANCE = new A();
    enum Color { RED }
    private static class Holder { static final A INSTANCE = new A(); }
    private Object readResolve() { return INSTANCE; }
    private Object writeReplace() { return INSTANCE; }
    private static A lazy() { return Holder.INSTANCE; }
    private static Color color() { return Color.RED; }
    private boolean checkInvariants() { assert size() >= 0; return true; }
    static A getInstance() { return INSTANCE; }
    static Color defaultColor() { return Color.RED; }
    private A instance() { return INSTANCE; }
}
"#;
    assert_eq!(lines_of("A065", source), [9, 13]);
}

#[test]
fn checks_only_methods_that_can_neither_be_overridden_nor_be_api() {
    let source = r#"
class A {
    int open() { return 1; }
    public final int api() { return 1; }
    protected static int api2() { return 1; }
    final int closed() { return 1; }
    static int closed2() { return 1; }
    @Override public int hashCode() { return 1; }
    private int withParameter(int x) { return 1; }
    private void nothing() { return; }
    native int nat();
    A() { return; }
}
final class B {
    int closed() { return 2; }
    public String api() { return "B"; }
}
final class C extends A {
    final int open() { return 3; }
    private int closed() { return 3; }
}
record R(int x) {
    int closed() { return 4; }
}
enum E {
    X;
    int closed() { return 5; }
}
enum F {
    X { int open() { return 6; } };
    int open() { return 6; }
    final int closed() { return 6; }
    private int closed2() { return 6; }
}
interface I {
    default int open() { return 7; }
    int abstr();
    static int api() { return 7; }
    private int closed() { return 7; }
}
class G {
    Runnable r = new Runnable() {
        int open() { return 8; }
        private int closed() { return 8; }
    };
}
"#;
    assert_eq!(lines_of("A065", source), [6, 7, 15, 20, 23, 27, 32, 33, 39, 44]);
}

#[test]
fn reports_named_constants_of_primitive_or_string_type_in_package_private_methods() {
    let source = r#"
class A {
    static final int DEFAULT_TIMEOUT = 30;
    static final String NAME = "a";
    static final A INSTANCE = new A();
    static final Integer BOXED = 1;
    static int timeout() { return DEFAULT_TIMEOUT; }
    static String name() { return NAME; }
    static A getInstance() { return INSTANCE; }
    static Integer boxed() { return BOXED; }
    static int max() { return Integer.MAX_VALUE; }
    interface I { int SIZE = 4; }
    static class B implements I {
        static int size() { return SIZE; }
    }
}
"#;
    assert_eq!(lines_of("A065", source), [7, 8]);
    assert_eq!(messages("A065", source), ["method always returns DEFAULT_TIMEOUT", "method always returns NAME"]);
}

#[test]
fn checks_the_configured_visibilities() {
    let source = r#"
class A {
    public static int api() { return 1; }
    protected final int api2() { return 2; }
    public int open() { return 3; }
    static int closed() { return 4; }
    private int hidden() { return 5; }
    public static final int MAX = 9;
    public static int max() { return MAX; }
}
interface I {
    static int api() { return 6; }
    default int open() { return 7; }
}
"#;
    let options = r#"A065 = { visibilities = ["public", "protected"] }"#;
    assert_eq!(
        violations_with_options("A065", options, source),
        [
            "3:23 A065 method always returns 1",
            "4:25 A065 method always returns 2",
            "9:23 A065 method always returns MAX",
            "12:16 A065 method always returns 6",
        ]
    );
}
