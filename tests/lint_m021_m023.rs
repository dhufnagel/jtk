//! M021: if-else chains replaceable by a switch (GitHub issue #45); M023: try-with-resources instead of a manual
//! `close()` in `finally` (GitHub issue #48).

mod common;
use common::{fixed, unsafe_fixed, violations, violations_in_java, violations_with_options};

#[test]
fn string_chain_is_reported() {
    let source = r#"class A {
    void f(String s) {
        if ("a".equals(s)) {
            g(1);
        } else if ("b".equals(s)) {
            g(2);
        } else if ("c".equals(s)) {
            g(3);
        }
    }
}
"#;

    assert_eq!(violations("M021", source), ["3:9 M021"]);
}

/// `"a".equals(s)` is false for `null`, so the switch gets `case null` in the `default` branch.
#[test]
fn string_chain_fix_keeps_null_falling_through() {
    let source = r#"class A {
    void f(String s) {
        if ("a".equals(s)) {
            g(1);
        } else if ("b".equals(s) || "c".equals(s)) {
            g(2); // two
        } else if ("d".equals(s))
            g(3);
        else
            g(4);
    }
}
"#;
    let expected = r#"class A {
    void f(String s) {
        switch (s) {
        case "a" -> {
            g(1);
        }
        case "b", "c" -> {
            g(2); // two
        }
        case "d" -> g(3);
        case null, default -> g(4);
        }
    }
}
"#;

    assert_eq!(fixed("M021", source), source);
    assert_eq!(unsafe_fixed("M021", source), expected);
}

/// `s.equals("a")` throws for `null` as the switch does; without `else` no `default` is needed then.
#[test]
fn string_chain_fix_keeps_null_throwing() {
    let source = r#"class A {
    void f(String s) {
        if (s.equals("a")) g(1);
        else if (s.equals("b")) g(2);
        else if ("c".equals(s)) g(3);
    }
    void h(String s) {
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
        else if ("c".equals(s)) g(3);
    }
}
"#;
    let expected = r#"class A {
    void f(String s) {
        switch (s) {
        case "a" -> g(1);
        case "b" -> g(2);
        case "c" -> g(3);
        }
    }
    void h(String s) {
        switch (s) {
        case "a" -> g(1);
        case "b" -> g(2);
        case "c" -> g(3);
        case null, default -> {}
        }
    }
}
"#;

    assert_eq!(unsafe_fixed("M021", source), expected);
}

#[test]
fn enum_chain_of_an_enum_of_the_file() {
    let source = r#"class A {
    enum Color { RED, GREEN, BLUE }
    void f(Color c) {
        if (c == Color.RED) {
            g(1);
        } else if (Color.GREEN == c) {
            g(2);
        } else if (c == Color.BLUE) {
            g(3);
        } else {
            g(4);
        }
    }
    enum Size {
        S, M, L;
        int f() {
            if (this == S) return 1;
            else if (this.equals(M)) return 2;
            return 0;
        }
        int g(Size size) {
            if (size == S) return 1;
            else if (size == M) return 2;
            else if (size == L) return 3;
            return 0;
        }
    }
    void outsideEnum(Size size) {
        if (size == S) g(1);
        else if (size == M) g(2);
        else if (size == L) g(3);
    }
    void unknownType(Object o) {
        if (o == Other.RED) g(1);
        else if (o == Other.GREEN) g(2);
        else if (o == Other.BLUE) g(3);
    }
}
"#;
    let expected = r#"class A {
    enum Color { RED, GREEN, BLUE }
    void f(Color c) {
        switch (c) {
        case RED -> {
            g(1);
        }
        case GREEN -> {
            g(2);
        }
        case BLUE -> {
            g(3);
        }
        case null, default -> {
            g(4);
        }
        }
    }
    enum Size {
        S, M, L;
        int f() {
            if (this == S) return 1;
            else if (this.equals(M)) return 2;
            return 0;
        }
        int g(Size size) {
            switch (size) {
            case S -> { return 1; }
            case M -> { return 2; }
            case L -> { return 3; }
            case null, default -> {}
            }
            return 0;
        }
    }
    void outsideEnum(Size size) {
        if (size == S) g(1);
        else if (size == M) g(2);
        else if (size == L) g(3);
    }
    void unknownType(Object o) {
        if (o == Other.RED) g(1);
        else if (o == Other.GREEN) g(2);
        else if (o == Other.BLUE) g(3);
    }
}
"#;

    assert_eq!(violations("M021", source), ["4:9 M021", "22:13 M021"]);
    assert_eq!(unsafe_fixed("M021", source), expected);
}

/// The example of GitHub issue #45, with a remaining `else if` of another kind as `default`.
#[test]
fn instanceof_chain_becomes_pattern_switch() {
    let source = r#"class A {
    double area(Shape shape) {
        if (shape instanceof Circle c) {
            return c.area();
        } else if (shape instanceof Square s) {
            return s.area();
        } else if (shape instanceof Rect(var w, var h)) {
            return w * h;
        } else if (shape == null) {
            return 0;
        }
        return -1;
    }
}
"#;
    let expected = r#"class A {
    double area(Shape shape) {
        switch (shape) {
        case Circle c -> {
            return c.area();
        }
        case Square s -> {
            return s.area();
        }
        case Rect(var w, var h) -> {
            return w * h;
        }
        case null, default -> { if (shape == null) {
            return 0;
        } }
        }
        return -1;
    }
}
"#;

    assert_eq!(violations("M021", source), ["3:9 M021"]);
    assert_eq!(unsafe_fixed("M021", source), expected);
}

#[test]
fn short_or_mixed_chains_are_not_reported() {
    let source = r#"class A {
    void f(String s, String t, Object o) {
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
        if ("a".equals(s)) g(1);
        else if ("b".equals(t)) g(2);
        else if ("c".equals(s)) g(3);
        if (o instanceof String) g(1);
        else if (o instanceof Integer) g(2);
        else if (o instanceof Long) g(3);
        if (o instanceof String x && x.isEmpty()) g(1);
        else if (o instanceof Integer i) g(2);
        else if (o instanceof Long l) g(3);
        if (get().equals("a")) g(1);
        else if (get().equals("b")) g(2);
        else if (get().equals("c")) g(3);
    }
}
"#;

    assert!(violations("M021", source).is_empty());
}

/// A chain after an `else if` of another kind is reported on its own.
#[test]
fn chain_after_another_condition() {
    let source = r#"class A {
    void f(String s, boolean b) {
        if (b) g(0);
        else if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
        else if ("c".equals(s)) g(3);
    }
}
"#;

    assert_eq!(violations("M021", source), ["4:14 M021"]);
    assert!(unsafe_fixed("M021", source).contains("        else switch (s) {\n"));
}

#[test]
fn no_fix_where_the_switch_would_change_the_code() {
    let source = r#"class A {
    void f(String s) {
        for (;;) {
            if ("a".equals(s)) break;
            else if ("b".equals(s)) g(2);
            else if ("c".equals(s)) g(3);
        }
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
        else if ("a".equals(s)) g(3);
        if ("a".equals(s)) g(1);
        // comment
        else if ("b".equals(s)) g(2);
        else if ("c".equals(s)) g(3);
    }
}
"#;

    assert_eq!(violations("M021", source).len(), 3);
    assert_eq!(unsafe_fixed("M021", source), source);
}

#[test]
fn min_branches_option() {
    let source = r#"class A {
    void f(String s) {
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
    }
}
"#;

    assert_eq!(
        violations_with_options("M021", "M021 = { min-branches = 2 }", source),
        ["3:9 M021 if-else chain over s can be a switch"]
    );
}

#[test]
fn needs_java_21() {
    let source = r#"class A {
    void f(String s) {
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
        else if ("c".equals(s)) g(3);
    }
}
"#;

    assert!(violations_in_java("M021", 17, source).is_empty());
    assert_eq!(violations_in_java("M021", 21, source), ["3:9 M021"]);
}

/// The example of GitHub issue #48: the declared type is kept rather than replaced by `var`.
#[test]
fn try_finally_close_becomes_try_with_resources() {
    let source = r#"class A {
    void f() throws IOException {
        InputStream in = open();
        try {
            use(in);
        } finally {
            in.close();
        }
    }
    void g() throws IOException {
        final Reader reader = open();
        try {
            use(reader);
        } finally {
            if (reader != null) {
                reader.close();
            }
        }
    }
}
"#;
    let expected = r#"class A {
    void f() throws IOException {
        try (InputStream in = open()) {
            use(in);
        }
    }
    void g() throws IOException {
        try (final Reader reader = open()) {
            use(reader);
        }
    }
}
"#;

    assert_eq!(violations("M023", source), ["4:9 M023", "12:9 M023"]);
    assert_eq!(fixed("M023", source), expected);
}

/// With `catch` clauses the fix is unsafe: they would also catch the exceptions of opening and closing.
#[test]
fn try_with_catch_has_unsafe_fix() {
    let source = r#"class A {
    void f() {
        InputStream in = open();
        try {
            use(in);
        } catch (IOException e) {
            log(e);
        } finally {
            if (null != in) in.close();
        }
    }
}
"#;
    let expected = r#"class A {
    void f() {
        try (InputStream in = open()) {
            use(in);
        } catch (IOException e) {
            log(e);
        }
    }
}
"#;

    assert_eq!(fixed("M023", source), source);
    assert_eq!(unsafe_fixed("M023", source), expected);
}

#[test]
fn try_finally_close_reported_without_fix() {
    let source = r#"class A {
    void moreInFinally() throws IOException {
        InputStream in = open();
        try {
            use(in);
        } finally {
            in.close();
            log();
        }
    }
    void usedAfter() throws IOException {
        InputStream in = open();
        try {
            use(in);
        } finally {
            in.close();
        }
        log(in);
    }
    void notDirectlyBefore() throws IOException {
        InputStream in = open();
        log();
        try {
            use(in);
        } finally {
            in.close();
        }
    }
    void assignedInTry() throws IOException {
        InputStream in = null;
        try {
            in = open();
            use(in);
        } finally {
            if (in != null) in.close();
        }
    }
    void usedInCatch() {
        InputStream in = open();
        try {
            use(in);
        } catch (IOException e) {
            log(in);
        } finally {
            in.close();
        }
    }
    void comment() throws IOException {
        InputStream in = open(); // opened
        try {
            use(in);
        } finally {
            in.close(); // closed
        }
    }
}
"#;

    assert_eq!(
        violations("M023", source),
        ["4:9 M023", "13:9 M023", "23:9 M023", "31:9 M023", "40:9 M023", "50:9 M023"]
    );
    assert_eq!(unsafe_fixed("M023", source), source);
}

#[test]
fn other_finally_blocks_are_not_reported() {
    let source = r#"class A {
    InputStream field;
    void f(InputStream parameter) throws IOException {
        try {
            use(parameter);
        } finally {
            parameter.close();
        }
        try {
            use(field);
        } finally {
            field.close();
        }
        InputStream in = open();
        try (InputStream other = open()) {
            use(in);
        } finally {
            in.close();
        }
        Lock lock = lock();
        try {
            use(lock);
        } finally {
            lock.unlock();
        }
    }
}
"#;

    assert!(violations("M023", source).is_empty());
}

#[test]
fn try_with_resources_needs_java_7() {
    let source = r#"class A {
    void f() throws IOException {
        InputStream in = open();
        try {
            use(in);
        } finally {
            in.close();
        }
    }
}
"#;

    assert!(violations_in_java("M023", 6, source).is_empty());
    assert_eq!(violations_in_java("M023", 7, source), ["4:9 M023"]);
}

/// Flow scoping keeps `i` in scope after the `if` chain, as the other branches cannot complete normally; not after a
/// switch.
#[test]
fn no_fix_when_a_pattern_variable_is_used_after_the_chain() {
    let source = r#"class A {
    int f(Object o) {
        if (o instanceof Integer i) {
        } else if (o instanceof String t) {
            throw new IllegalStateException(t);
        } else if (o instanceof Long l) {
            throw new IllegalStateException();
        } else {
            throw new IllegalStateException();
        }
        return i;
    }
}
"#;

    assert_eq!(violations("M021", source), ["3:9 M021"]);
    assert_eq!(unsafe_fixed("M021", source), source);
}

/// A type with a `close()` method need not be `AutoCloseable`, as StAX's `XMLStreamReader`: the fix is unsafe for
/// types other than the common JDK resources and for `var`.
#[test]
fn unknown_resource_type_has_unsafe_fix() {
    let source = r#"class A {
    void f(XMLInputFactory factory, Reader input) throws Exception {
        XMLStreamReader xml = factory.createXMLStreamReader(input);
        try {
            xml.next();
        } finally {
            xml.close();
        }
        var in = open();
        try {
            use(in);
        } finally {
            in.close();
        }
    }
}
"#;
    let expected = r#"class A {
    void f(XMLInputFactory factory, Reader input) throws Exception {
        try (XMLStreamReader xml = factory.createXMLStreamReader(input)) {
            xml.next();
        }
        try (var in = open()) {
            use(in);
        }
    }
}
"#;

    assert_eq!(violations("M023", source), ["4:9 M023", "10:9 M023"]);
    assert_eq!(fixed("M023", source), source);
    assert_eq!(unsafe_fixed("M023", source), expected);
}
