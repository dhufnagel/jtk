//! X006: annotated types must match a name pattern (GitHub issue #24).

mod common;
use common::violations_with_options;

/// The example of GitHub issue #24.
#[test]
fn annotated_types_must_match_the_name_pattern() {
    let options = r#"X006 = { rules = [
  { annotation = "RegisterRestClient", name = ".*Client" },
  { annotation = "ConfigMapping", name = ".*Config" },
] }"#;
    let source = "import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;
import io.smallrye.config.ConfigMapping;

@RegisterRestClient interface GreetingClient {}
@RegisterRestClient interface GreetingService {}
@ConfigMapping(prefix = \"app\") interface AppConfig {}
@ConfigMapping(prefix = \"db\") interface Database {}
interface PlainClient {}
";

    let violations = violations_with_options("X006", options, source);

    assert_eq!(
        violations,
        [
            "5:31 X006 Type 'GreetingService' is annotated with @RegisterRestClient but does not match the name pattern '.*Client'",
            "7:41 X006 Type 'Database' is annotated with @ConfigMapping but does not match the name pattern '.*Config'",
        ]
    );
}

/// A qualified configured name matches an annotation written with its simple name only where the file resolves the
/// simple name to it; a simple configured name matches every annotation of that name.
#[test]
fn qualified_names_are_resolved_through_imports_and_package() {
    let options = r#"X006 = { rules = [{ annotation = "a.rest.Client", name = ".*Client" }, { annotation = "Mapping", name = ".*Config" }] }"#;
    let imported = "package app;
import a.rest.Client;
import other.Mapping;
@Client class One {}
@a.rest.Client class Two {}
@other.Mapping class Three {}
";
    let on_demand = "package app;
import a.rest.*;
@Client class Four {}
";
    let other = "package app;
import other.Client;
@Client class Five {}
@a.rest.Client class Six {}
";
    let same_package = "package a.rest;
@Client class Seven {}
";
    let not_resolved = "package app;
@Client class Eight {}
";
    let nested = "package app;
import a.Outer;
@Outer.Inner class Nine {}
";
    let nested_options = r#"X006 = { rules = [{ annotation = "a.Outer.Inner", name = ".*Client" }] }"#;

    assert_eq!(
        violations_with_options("X006", options, imported),
        [
            "4:15 X006 Type 'One' is annotated with @a.rest.Client but does not match the name pattern '.*Client'",
            "5:22 X006 Type 'Two' is annotated with @a.rest.Client but does not match the name pattern '.*Client'",
            "6:22 X006 Type 'Three' is annotated with @Mapping but does not match the name pattern '.*Config'",
        ]
    );
    assert_eq!(violations_with_options("X006", options, on_demand).len(), 1);
    assert_eq!(
        violations_with_options("X006", options, other),
        ["4:22 X006 Type 'Six' is annotated with @a.rest.Client but does not match the name pattern '.*Client'"]
    );
    assert_eq!(violations_with_options("X006", options, same_package).len(), 1);
    assert_eq!(violations_with_options("X006", options, not_resolved), Vec::<String>::new());
    assert_eq!(violations_with_options("X006", nested_options, nested).len(), 1);
}

/// With `reverse`, top-level and member types whose names match must have the annotation, unless an enclosing type
/// has it (such as the groups of a config mapping); local classes and annotation types are not checked.
#[test]
fn reverse_requires_the_annotation_on_matching_names() {
    let options = r#"X006 = { rules = [
  { annotation = "RegisterRestClient", name = ".*Client", reverse = true, message = "REST clients end in Client" },
  { annotation = "ConfigMapping", name = ".*Config", reverse = true },
] }"#;
    let source = "@RegisterRestClient interface GreetingClient {}
interface FooClient {}
class Outer {
    static class HttpClient {}
    void m() { class LocalClient { interface InLocalClient {} } }
}
@interface MarkerClient {}
@ConfigMapping interface AppConfig {
    interface DbConfig {}
}
@RegisterRestClient interface Greeting {}
";

    let violations = violations_with_options("X006", options, source);

    assert_eq!(
        violations,
        [
            "2:11 X006 Type 'FooClient' matches the name pattern '.*Client' but is not annotated with @RegisterRestClient: REST clients end in Client",
            "4:18 X006 Type 'HttpClient' matches the name pattern '.*Client' but is not annotated with @RegisterRestClient: REST clients end in Client",
            "11:31 X006 Type 'Greeting' is annotated with @RegisterRestClient but does not match the name pattern '.*Client': REST clients end in Client",
        ]
    );
}

#[test]
fn without_rules_nothing_is_reported() {
    assert_eq!(
        violations_with_options("X006", "", "@RegisterRestClient interface Greeting {}\n"),
        Vec::<String>::new()
    );
}

/// A written name with a lowercase first segment is a package, not a type that the imports or the file's package
/// resolve: `@b.Foo` is the top-level package `b`.
#[test]
fn partly_qualified_package_names_are_not_resolved() {
    let options = r#"X006 = { rules = [{ annotation = "a.b.Foo", name = ".*Client" }] }"#;
    let same_package = "package a;\n@b.Foo class One {}\n";
    let on_demand = "package c;\nimport a.*;\n@b.Foo class Two {}\n";

    assert_eq!(violations_with_options("X006", options, same_package), Vec::<String>::new());
    assert_eq!(violations_with_options("X006", options, on_demand), Vec::<String>::new());
}
