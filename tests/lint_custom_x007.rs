//! X007: annotations that require or forbid other annotations and attributes (GitHub issue #25).

mod common;
use common::violations_with_options;

/// The configuration of the issue's example.
const ISSUE_OPTIONS: &str = r#"X007 = { rules = [
  { annotation = "Scheduled", requires-one-of = ["ClusterWide", "NodeLocal"] },
  { annotation = "NodeLocal", forbids = ["ClusterWide"] },
  { annotation = "Scheduled", when = "ClusterWide", requires-attributes = ["cron", "executionMaxDelay"], forbids-attributes = ["every"] },
  { annotation = "OneToMany", forbids-attribute-values = { orphanRemoval = "true" } },
] }"#;

#[test]
fn requires_one_of() {
    let source = r#"class Jobs {
    @Scheduled(every = "1s") void bare() {}
    @Scheduled(every = "1s") @NodeLocal void local() {}
    @io.quarkus.scheduler.Scheduled(every = "1s") void qualified() {}
}
"#;
    let violations = violations_with_options("X007", ISSUE_OPTIONS, source);
    assert_eq!(
        violations,
        [
            "2:5 X007 @Scheduled requires one of @ClusterWide, @NodeLocal",
            "4:5 X007 @Scheduled requires one of @ClusterWide, @NodeLocal"
        ]
    );
}

#[test]
fn forbids_annotations() {
    let source = r#"class Jobs {
    @Scheduled(cron = "x", executionMaxDelay = "1s") @NodeLocal @ClusterWide void both() {}
}
"#;
    let violations = violations_with_options("X007", ISSUE_OPTIONS, source);
    assert_eq!(violations, ["2:54 X007 @NodeLocal forbids @ClusterWide"]);
}

#[test]
fn attributes_when_another_annotation_is_present() {
    let source = r#"class Jobs {
    @ClusterWide @Scheduled(every = "1s") void every() {}
    @ClusterWide @Scheduled(cron = "0 * * * * ?", executionMaxDelay = "10s") void fine() {}
    @NodeLocal @Scheduled(every = "1s") void local() {}
}
"#;
    let violations = violations_with_options("X007", ISSUE_OPTIONS, source);
    assert_eq!(
        violations,
        [
            "2:18 X007 @Scheduled with @ClusterWide requires the attribute 'cron'",
            "2:18 X007 @Scheduled with @ClusterWide requires the attribute 'executionMaxDelay'",
            "2:18 X007 @Scheduled with @ClusterWide forbids the attribute 'every'"
        ]
    );
}

#[test]
fn forbids_attribute_values() {
    let source = r#"class Order {
    @OneToMany(mappedBy = "order", orphanRemoval = true) List<Item> items;
    @OneToMany(orphanRemoval = false) List<Item> others;
    @OneToMany(orphanRemoval =  true ) List<Item> spaced;
    @OneToMany List<Item> plain;
}
"#;
    let violations = violations_with_options("X007", ISSUE_OPTIONS, source);
    assert_eq!(
        violations,
        ["2:5 X007 @OneToMany forbids orphanRemoval = true", "4:5 X007 @OneToMany forbids orphanRemoval = true"]
    );
}

#[test]
fn attribute_values_of_constants_strings_arrays_and_the_value_shorthand() {
    let options = r#"X007 = { rules = [
  { annotation = "OneToMany", forbids-attribute-values = { cascade = "CascadeType.ALL", fetch = "FetchType.EAGER" } },
  { annotation = "Table", forbids-attribute-values = { schema = "legacy" } },
  { annotation = "Named", forbids-attribute-values = { value = "x" }, message = "name it" },
  { annotation = "Timeout", forbids-attribute-values = { value = 0 } },
] }"#;
    let source = r#"class A {
    @OneToMany(cascade = { CascadeType.PERSIST, CascadeType.ALL }) List<B> one;
    @OneToMany(fetch = FetchType.EAGER) List<B> two;
    @OneToMany(fetch = FetchType.LAZY, cascade = CascadeType.MERGE) List<B> three;
    @Table(schema = "legacy") class Inner {}
    @Named("x") String four;
    @Named(value = "x") String five;
    @Timeout(0) void six() {}
    @Named({ "y", "x" }) String seven;
}
"#;
    let violations = violations_with_options("X007", options, source);
    assert_eq!(
        violations,
        [
            "2:5 X007 @OneToMany forbids cascade = CascadeType.ALL",
            "3:5 X007 @OneToMany forbids fetch = FetchType.EAGER",
            "5:5 X007 @Table forbids schema = legacy",
            "6:5 X007 @Named forbids value = x: name it",
            "7:5 X007 @Named forbids value = x: name it",
            "8:5 X007 @Timeout forbids value = 0",
            "9:5 X007 @Named forbids value = x: name it"
        ]
    );
}

#[test]
fn requires_all_and_value_shorthand_attribute() {
    let options = r#"X007 = { rules = [
  { annotation = "Entity", requires = ["Table", "Cacheable"], message = "entities declare table and cache" },
  { annotation = "Path", requires-attributes = ["value"] },
] }"#;
    let source = r#"@Entity @Table(name = "a") class A {
    @Path("/a") void a() {}
    @Path void b() {}
}
"#;
    let violations = violations_with_options("X007", options, source);
    assert_eq!(
        violations,
        [
            "1:1 X007 @Entity requires @Cacheable: entities declare table and cache",
            "3:5 X007 @Path requires the attribute 'value'"
        ]
    );
}

#[test]
fn targets_parameters_record_components_constructors_and_types() {
    let options = r#"X007 = { rules = [{ annotation = "PathParam", requires = ["NotNull"] }] }"#;
    let source = r#"@PathParam class T {
    @PathParam T(@PathParam String a) {}
    void m(@PathParam String b, @NotNull @PathParam String c) {}
    record R(@PathParam String d) {}
    @PathParam String field;
    enum E { @PathParam F }
    interface I { @PathParam String G = ""; }
    void local() { @PathParam String e = null; }
}
"#;
    let violations = violations_with_options("X007", options, source);
    assert_eq!(
        violations,
        [
            "1:1 X007 @PathParam requires @NotNull",
            "2:5 X007 @PathParam requires @NotNull",
            "2:18 X007 @PathParam requires @NotNull",
            "3:12 X007 @PathParam requires @NotNull",
            "4:14 X007 @PathParam requires @NotNull",
            "5:5 X007 @PathParam requires @NotNull",
            "6:14 X007 @PathParam requires @NotNull",
            "7:19 X007 @PathParam requires @NotNull"
        ]
    );
}

#[test]
fn qualified_names_resolve_through_imports() {
    let options = r#"X007 = { rules = [
  { annotation = "io.quarkus.scheduler.Scheduled", requires-one-of = ["io.quarkus.cluster.ClusterWide"] },
] }"#;
    let source = r#"import io.quarkus.scheduler.Scheduled;
import io.quarkus.cluster.ClusterWide;

class Jobs {
    @Scheduled void a() {}
    @Scheduled @ClusterWide void b() {}
    @Scheduled @io.quarkus.cluster.ClusterWide void c() {}
    @other.Scheduled void d() {}
}
"#;
    let violations = violations_with_options("X007", options, source);
    assert_eq!(violations, ["5:5 X007 @Scheduled requires one of @ClusterWide"]);
}

#[test]
fn qualified_name_does_not_match_another_imported_type() {
    let options = r#"X007 = { rules = [{ annotation = "io.quarkus.scheduler.Scheduled", requires = ["X"] }] }"#;
    let source =
        "import org.springframework.scheduling.annotation.Scheduled;\n\nclass Jobs {\n    @Scheduled void a() {}\n}\n";
    assert!(violations_with_options("X007", options, source).is_empty());
}

#[test]
fn without_options() {
    let source = "class Jobs {\n    @Scheduled void a() {}\n}\n";
    assert!(violations_with_options("X007", "", source).is_empty());
}
