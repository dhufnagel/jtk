//! M036: `Collections` helpers instead of `List.of`, `Set.of` and `Map.of` (GitHub issue #40).

mod common;
use common::{fixed, messages, unsafe_fixed, violations, violations_in_java};

/// A class in a file importing `java.util.*` types, with `body` as the body of a method.
fn class(imports: &str, body: &str) -> String {
    format!("{imports}\nclass A {{\n    Object f(Object a, Object b) {{\n        {body}\n    }}\n}}\n")
}

#[test]
fn empty_collections_are_reported_with_an_unsafe_fix() {
    let source = class(
        "import java.util.Collections;\nimport java.util.List;\nimport java.util.Map;\nimport java.util.Set;\n",
        "return List.of(Collections.emptyList(), Collections.emptySet(), Collections.emptyMap());",
    );

    assert_eq!(violations("M036", &source), ["8:24 M036", "8:49 M036", "8:73 M036"]);
    assert_eq!(
        messages("M036", &source),
        [
            "Collections.emptyList() instead of List.of()",
            "Collections.emptySet() instead of Set.of()",
            "Collections.emptyMap() instead of Map.of()",
        ]
    );
    assert_eq!(fixed("M036", &source), source);
    assert_eq!(
        unsafe_fixed("M036", &source),
        source.replace(
            "List.of(Collections.emptyList(), Collections.emptySet(), Collections.emptyMap())",
            "List.of(List.of(), Set.of(), Map.of())"
        )
    );
}

#[test]
fn the_type_witness_and_the_import_are_kept_and_added() {
    let source = class("import java.util.Collections;\n", "return Collections.<String, Integer>emptyMap();");

    assert_eq!(
        unsafe_fixed("M036", &source),
        class("import java.util.Collections;\nimport java.util.Map;\n", "return Map.<String, Integer>of();")
    );
}

#[test]
fn a_qualified_collections_is_reported_and_another_list_is_written_qualified() {
    let source = class("import java.awt.List;\n", "return java.util.Collections.emptyList();");

    assert_eq!(violations("M036", &source), ["5:16 M036"]);
    assert_eq!(unsafe_fixed("M036", &source), class("import java.awt.List;\n", "return java.util.List.of();"));
}

#[test]
fn other_collections_and_static_imports_are_not_reported() {
    let source = class(
        "import com.example.Collections;\nimport static java.util.Collections.emptyList;\n",
        "return Collections.emptyList() + emptyList() + java.util.Collections.emptySortedSet();",
    );

    assert!(violations("M036", &source).is_empty());
}

#[test]
fn only_java_9_and_later_is_reported() {
    let source = class("import java.util.Collections;\n", "return Collections.emptyList();");

    assert!(violations_in_java("M036", 8, &source).is_empty());
    assert_eq!(violations_in_java("M036", 9, &source), ["5:16 M036"]);
}

#[test]
fn singletons_are_reported_with_an_unsafe_fix() {
    let source = class(
        "import java.util.Collections;\nimport java.util.List;\n",
        "return List.of(Collections.singletonList(a), Collections.singleton(\"x\"), Collections.<Object, Object>singletonMap(a, /* value */ b));",
    );

    assert_eq!(
        messages("M036", &source),
        [
            "Collections.singletonList(...) instead of List.of(...)",
            "Collections.singleton(...) instead of Set.of(...)",
            "Collections.singletonMap(...) instead of Map.of(...)",
        ]
    );
    assert_eq!(fixed("M036", &source), source);
    assert_eq!(
        unsafe_fixed("M036", &source),
        class(
            "import java.util.Collections;\nimport java.util.List;\nimport java.util.Map;\nimport java.util.Set;\n",
            "return List.of(List.of(a), Set.of(\"x\"), Map.<Object, Object>of(a, /* value */ b));",
        )
    );
}

#[test]
fn comments_outside_the_arguments_prevent_the_fix() {
    let source = class(
        "import java.util.Collections;\nimport java.util.List;\n",
        "return Collections.singletonList(/* one */ a) + Collections /* c */ .emptyList();",
    );

    assert_eq!(violations("M036", &source).len(), 2);
    assert_eq!(unsafe_fixed("M036", &source), source);
}

const WRAPPER_IMPORTS: &str =
    "import java.util.ArrayList;\nimport java.util.Arrays;\nimport java.util.Collections;\nimport java.util.HashSet;\n";

#[test]
fn unmodifiable_copies_of_listed_elements_are_reported_with_an_unsafe_fix() {
    for (code, message, expected) in [
        (
            "Collections.unmodifiableList(Arrays.asList(a, /* b */ b))",
            "Collections.unmodifiableList(Arrays.asList(...)) instead of List.of(...)",
            "List.of(a, /* b */ b)",
        ),
        (
            "Collections.unmodifiableList(new ArrayList<>(Arrays.asList(a, b)))",
            "Collections.unmodifiableList(new ArrayList<>(Arrays.asList(...))) instead of List.of(...)",
            "List.of(a, b)",
        ),
        (
            "Collections.unmodifiableSet(new HashSet<String>(Arrays.asList(\"x\", \"y\")))",
            "Collections.unmodifiableSet(new HashSet<>(Arrays.asList(...))) instead of Set.of(...)",
            "Set.<String>of(\"x\", \"y\")",
        ),
        (
            "Collections.unmodifiableList(Arrays.<Number>asList(1, 2))",
            "Collections.unmodifiableList(Arrays.asList(...)) instead of List.of(...)",
            "List.<Number>of(1, 2)",
        ),
        (
            "Collections.<Object>unmodifiableList(Arrays.<Number>asList(1, 2))",
            "Collections.unmodifiableList(Arrays.asList(...)) instead of List.of(...)",
            "List.<Object>of(1, 2)",
        ),
        (
            "Collections.unmodifiableList(Arrays.asList(\"x\"))",
            "Collections.unmodifiableList(Arrays.asList(...)) instead of List.of(...)",
            "List.of(\"x\")",
        ),
        (
            "Collections.unmodifiableList(Arrays.asList())",
            "Collections.unmodifiableList(Arrays.asList(...)) instead of List.of(...)",
            "List.of()",
        ),
    ] {
        let source = class(WRAPPER_IMPORTS, &format!("return {code};"));

        assert_eq!(messages("M036", &source), [message], "{code}");
        assert_eq!(fixed("M036", &source), source, "{code}");
        let factory = if expected.starts_with("Set") { "Set" } else { "List" };
        let imports = WRAPPER_IMPORTS.replace(
            "import java.util.HashSet;\n",
            &format!("import java.util.HashSet;\nimport java.util.{factory};\n"),
        );
        assert_eq!(unsafe_fixed("M036", &source), class(&imports, &format!("return {expected};")), "{code}");
    }
}

#[test]
fn copies_that_may_differ_are_not_reported_or_not_fixed() {
    for code in [
        "Collections.unmodifiableList(Arrays.asList(null))",
        "Collections.unmodifiableList(list)",
        "Collections.unmodifiableList(new ArrayList<>(list))",
        "Collections.unmodifiableList(new ArrayList<>(Arrays.asList(a)) {})",
        "Collections.unmodifiableList(new ArrayList<>(4))",
        "Collections.unmodifiableSet(new LinkedHashSet<>(Arrays.asList(a, b)))",
        "Collections.unmodifiableSet(new java.util.TreeSet<>(Arrays.asList(a, b)))",
        "Collections.unmodifiableList(com.example.Arrays.asList(a, b))",
    ] {
        let source = class(WRAPPER_IMPORTS, &format!("Object[] array = {{}}; return {code};"));

        assert!(violations("M036", &source).is_empty(), "{code}");
    }
}

#[test]
fn sets_with_duplicate_elements_are_not_fixed() {
    let source =
        class(WRAPPER_IMPORTS, "return Collections.unmodifiableSet(new HashSet<>(Arrays.asList(\"x\", a, \"x\")));");

    assert_eq!(violations("M036", &source), ["8:16 M036"]);
    assert_eq!(unsafe_fixed("M036", &source), source);
}

#[test]
fn comments_outside_the_listed_elements_prevent_the_fix() {
    let source = class(WRAPPER_IMPORTS, "return Collections.unmodifiableList(/* c */ Arrays.asList(a, b));");

    assert_eq!(violations("M036", &source), ["8:16 M036"]);
    assert_eq!(unsafe_fixed("M036", &source), source);
}

#[test]
fn null_elements_are_not_reported() {
    let source = class(
        WRAPPER_IMPORTS,
        "return Collections.singletonList(null) + Collections.singletonMap(a, null) + Collections.singleton((null))\n            + Collections.unmodifiableList(Arrays.asList(a, null));",
    );

    assert!(violations("M036", &source).is_empty());
}

#[test]
fn nested_calls_are_fixed_in_rounds() {
    let source = class(
        WRAPPER_IMPORTS,
        "return Collections.unmodifiableList(Arrays.asList(Collections.emptyList(), Collections.singleton(b)));",
    );

    let result = unsafe_fixed("M036", &source);

    assert_eq!(
        result,
        class(
            &format!("{WRAPPER_IMPORTS}import java.util.List;\nimport java.util.Set;\n"),
            "return List.of(List.of(), Set.of(b));"
        )
    );
    assert_eq!(unsafe_fixed("M036", &result), result);
}

#[test]
fn singletons_of_arrays_are_not_fixed() {
    let source = class(
        "import java.util.Collections;\n",
        "String[] array = {\"x\"};\n        return Collections.singletonList(array) + Collections.singleton(new int[] {1})\n            + Collections.singletonList((Object[]) a);",
    );

    assert_eq!(violations("M036", &source).len(), 3);
    assert_eq!(unsafe_fixed("M036", &source), source);
}

#[test]
fn a_wrapped_list_of_an_array_lists_its_elements_like_list_of() {
    let source =
        class(WRAPPER_IMPORTS, "String[] array = {}; return Collections.unmodifiableList(Arrays.asList(array));");

    assert_eq!(
        unsafe_fixed("M036", &source),
        class(&format!("{WRAPPER_IMPORTS}import java.util.List;\n"), "String[] array = {}; return List.of(array);")
    );
}

#[test]
fn arrays_as_list_alone_is_not_reported() {
    let source = class(WRAPPER_IMPORTS, "return Arrays.asList(a, b);");

    assert!(violations("M036", &source).is_empty());
}

#[test]
fn an_on_demand_import_provides_the_factory_once_the_file_uses_its_simple_name() {
    let source = class("import java.util.*;\n", "Set<?> s = Collections.singleton(a); return Collections.emptyList();");

    assert_eq!(
        unsafe_fixed("M036", &source),
        class("import java.util.*;\nimport java.util.List;\n", "Set<?> s = Set.of(a); return List.of();")
    );
}
