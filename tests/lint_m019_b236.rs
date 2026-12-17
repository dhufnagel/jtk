//! M019: classes that can be records (GitHub issue #46); B236: raw types (GitHub issue #42).

mod common;
use common::{violations, violations_in_java, violations_in_project, violations_with_options};

#[test]
fn final_class_with_canonical_constructor_and_accessor_can_be_a_record() {
    let source = "final class Point {
    private final int x;
    Point(int x) { this.x = x; }
    int x() { return x; }
}
";

    assert_eq!(violations("M019", source), ["1:13 M019"]);
}

#[test]
fn getters_validation_object_methods_static_members_and_interfaces_are_allowed() {
    let source = "import java.util.Objects;

public final class Money implements Comparable<Money> {
    private static final Money ZERO = new Money(0, \"EUR\");
    private final long cents;
    private final String currency;

    public Money(long cents, String currency) {
        Objects.requireNonNull(currency);
        this.cents = cents;
        this.currency = currency;
    }

    public Money() { this(0, \"EUR\"); }

    static Money zero() { return ZERO; }
    public long getCents() { return this.cents; }
    public String currency() { return currency; }
    @Override public boolean equals(Object o) { return o instanceof Money m && m.cents == cents; }
    @Override public int hashCode() { return Long.hashCode(cents); }
    @Override public String toString() { return cents + currency; }
}
";

    assert_eq!(violations("M019", source), ["3:20 M019"]);
}

#[test]
fn static_and_private_member_classes_count_but_not_inner_local_or_extended_ones() {
    let source = "class Outer {
    static final class Static {
        private final int x;
        Static(int x) { this.x = x; }
        int x() { return x; }
    }
    private static class Private {
        private final int x;
        Private(int x) { this.x = x; }
        int x() { return x; }
    }
    private static class Base {
        private final int x;
        Base(int x) { this.x = x; }
        int x() { return x; }
    }
    private static class Sub extends Base { Sub() { super(1); } }
    final class Inner {
        private final int x;
        Inner(int x) { this.x = x; }
        int x() { return x; }
    }
    static class NotFinal {
        private final int x;
        NotFinal(int x) { this.x = x; }
        int x() { return x; }
    }
    void m() {
        final class Local {
            private final int x;
            Local(int x) { this.x = x; }
            int x() { return x; }
        }
    }
}
interface Api {
    final class Nested {
        private final int x;
        public Nested(int x) { this.x = x; }
        public int x() { return x; }
    }
}
";

    assert_eq!(violations("M019", source), ["2:24 M019", "7:26 M019", "37:17 M019"]);
}

#[test]
fn fields_constructors_and_methods_that_records_lack_are_skipped() {
    let source = "final class NoFields { NoFields() {} }
final class Mutable { private int x; Mutable(int x) { this.x = x; } int x() { return x; } }
final class Visible { final int x; Visible(int x) { this.x = x; } int x() { return x; } }
final class Initialized { private final int x = 1; int x() { return x; } }
final class Transient { private final transient int x; Transient(int x) { this.x = x; } int x() { return x; } }
final class OtherMethod { private final int x; OtherMethod(int x) { this.x = x; } int x() { return x; } int twice() { return 2 * x; } }
final class NoAccessor { private final int x; private final int y; NoAccessor(int x, int y) { this.x = x; this.y = y; } int x() { return x; } }
final class Copying { private final int[] x; Copying(int[] x) { this.x = x; } int[] x() { return x.clone(); } }
final class WrongType { private final Integer x; WrongType(Integer x) { this.x = x; } Object x() { return x; } }
final class NoConstructor { private final int x; { x = 1; } int x() { return x; } }
final class OtherConstructor { private final int x; OtherConstructor(int x) { this.x = x; } OtherConstructor() { x = 0; } int x() { return x; } }
final class WrongParameters { private final int x; WrongParameters(long x) { this.x = (int) x; } int x() { return x; } }
public final class Factory { private final int x; private Factory(int x) { this.x = x; } public static Factory of(int x) { return new Factory(x); } public int x() { return x; } }
final class Serial implements java.io.Serializable { private static final long serialVersionUID = 1L; private final int x; Serial(int x) { this.x = x; } int x() { return x; } }
final class Extending extends Number { private final int x; Extending(int x) { this.x = x; } int x() { return x; } }
";

    assert_eq!(violations("M019", source), Vec::<String>::new());
}

#[test]
fn jpa_and_configured_annotations_are_skipped() {
    let source = "import jakarta.persistence.Embeddable;

@Embeddable
final class Address {
    private final String city;
    Address(String city) { this.city = city; }
    String city() { return city; }
}
@com.acme.Immutable
final class Tagged {
    private final String city;
    Tagged(String city) { this.city = city; }
    String city() { return city; }
}
";

    assert_eq!(violations("M019", source), ["10:13 M019"]);
    let options = "M019 = { ignore-annotated = [\"com.acme.Immutable\"] }";
    assert_eq!(violations_with_options("M019", options, source), ["4:13 M019 Class `Address` can be a record"]);
}

#[test]
fn records_need_java_16() {
    let source = "final class P { private final int x; P(int x) { this.x = x; } int x() { return x; } }\n";

    assert_eq!(violations_in_java("M019", 15, source), Vec::<String>::new());
    assert_eq!(violations_in_java("M019", 16, source), ["1:13 M019"]);
}

#[test]
fn raw_uses_of_generic_jdk_types_are_reported() {
    let source = "import java.util.*;

class A {
    List list = new ArrayList();
    Class<?> type = String.class;
}
";

    assert_eq!(violations("B236", source), ["4:5 B236", "4:21 B236"]);
}

#[test]
fn raw_types_are_reported_where_javac_reports_them_and_in_casts() {
    let source = "import java.util.*;
import java.util.function.Function;

class A<T> implements Comparable {
    List[] lists;
    Map.Entry entry;
    List<List> nested;
    Map<String, ? extends Set> bounded;
    java.util.Optional optional;
    A self;
    List m(Map p) { return null; }
    <X extends Comparable> void g(Function f) {
        for (Iterator it = lists[0].iterator(); it.hasNext();) {}
        Object array = new List[3];
        Object cast = (Collection) p();
        Object anonymous = new ArrayList() {};
        Object generic = Collections.<Set>emptyList();
        Function<Object, Object> lambda = (Deque d) -> d;
        if (p() instanceof Queue q) {}
    }
    Object p() { return null; }
    public int compareTo(Object o) { return 0; }
}
";

    assert_eq!(
        violations("B236", source),
        [
            "4:23 B236",
            "5:5 B236",
            "6:5 B236",
            "7:10 B236",
            "8:27 B236",
            "9:5 B236",
            "10:5 B236",
            "11:5 B236",
            "11:12 B236",
            "12:16 B236",
            "12:35 B236",
            "13:14 B236",
            "14:28 B236",
            "15:24 B236",
            "16:32 B236",
            "17:39 B236",
            "18:44 B236",
            "19:28 B236",
        ]
    );
}

#[test]
fn class_literals_imports_instanceof_diamonds_and_qualifiers_are_not_raw() {
    let source = "import java.util.List;
import java.util.Map;
import java.util.ArrayList;
import java.util.function.Supplier;

class A {
    Class<?> type = List.class;
    Object entryType = Map.Entry.class;
    List<String> list = new ArrayList<>();
    Map.Entry<String, Integer> entry;
    Supplier<List<String>> supplier = ArrayList::new;
    boolean b = list instanceof List;
    Object empty = List.of();
    @SuppressWarnings(\"rawtypes\") List suppressed;
    @SuppressWarnings(\"unchecked\") List notSuppressed;
}
";

    assert_eq!(violations("B236", source), ["15:36 B236"]);
}

#[test]
fn only_generic_types_resolved_through_the_imports_are_raw() {
    let source = "package com.acme;

import com.acme.other.List;
import java.awt.*;

class A<Optional> {
    List list;
    Optional optional;
    Iterator iterator;
    Component component;
    void m() {
        class Stream {}
        Stream stream;
    }
}
";

    assert_eq!(violations("B236", source), Vec::<String>::new());
}

#[test]
fn generic_types_declared_in_the_file_are_raw_without_type_arguments() {
    let source = "sealed interface Shape<T> permits Box, Box.Pair {}
final class Box<T> implements Shape<T> {
    static class Plain {}
    static final class Pair<A, B> implements Shape<A> {}
    Box box;
    Box<String> typed;
    Plain plain;
    Pair pair;
    Box.Pair qualified;
}
";

    assert_eq!(violations("B236", source), ["5:5 B236", "8:5 B236", "9:5 B236"]);
}

#[test]
fn generic_types_of_the_project_are_raw_and_shadow_the_jdk() {
    let source = "package com.acme;

import com.acme.model.Page;
import com.acme.model.Plain;
import java.util.*;

class A {
    Page page;
    Page<String> typed;
    Plain plain;
    Optional optional;
    List list;
}
";
    let others = [
        "package com.acme.model;\npublic class Page<T> {}\n",
        "package com.acme.model;\npublic class Plain {}\n",
        "package com.acme;\nclass Optional {}\n",
    ];

    assert_eq!(violations_in_project("B236", source, &others), ["8:5 B236", "12:5 B236"]);
}

#[test]
fn throwing_constructors_overloaded_equals_and_narrower_constructors_in_interfaces_are_skipped() {
    let source = "final class Throwing { private final int x; Throwing(int x) throws Exception { this.x = x; } int x() { return x; } }
final class Overload { private final int x; Overload(int x) { this.x = x; } int x() { return x; } boolean equals(Overload o) { return true; } }
final class Qualified { private final int x; Qualified(int x) { this.x = x; } int x() { return x; } public boolean equals(java.lang.Object o) { return true; } }
interface Api {
    final class Narrow { private final int x; Narrow(int x) { this.x = x; } public int x() { return x; } }
}
";

    assert_eq!(violations("M019", source), ["3:13 M019"]);
}
