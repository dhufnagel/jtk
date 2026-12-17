//! X010: type constraints per package (GitHub issue #28).

mod common;
use common::violations_with_options;

/// The configuration of the issue's example.
const API_RECORDS: &str = r#"X010 = { rules = [
  { packages = "**.api", kind = "record", visibility = "public",
    except-extends = ["AttributeConverter"], except-annotated = ["Path", "ApplicationScoped"] },
] }"#;

#[test]
fn reports_types_of_other_kind_or_visibility() {
    let source = "package com.acme.api;

public record OrderDto(long id) {}
public class OrderService {}
record ItemDto(long id) {}
";

    let violations = violations_with_options("X010", API_RECORDS, source);

    assert_eq!(
        violations,
        [
            "4:14 X010 Type 'OrderService' in package 'com.acme.api' must be a public record (rule for '**.api'), not \
             a public class",
            "5:8 X010 Type 'ItemDto' in package 'com.acme.api' must be a public record (rule for '**.api'), not a \
             package-private record",
        ]
    );
}

#[test]
fn skips_excepted_supertypes_and_annotations_by_simple_or_qualified_name() {
    let source = "package com.acme.api;

import jakarta.persistence.AttributeConverter;
import jakarta.ws.rs.Path;

public class StatusConverter implements AttributeConverter<Status, String> {}
public class OtherConverter implements jakarta.persistence.AttributeConverter<Status, String> {}
public class Base extends AttributeConverter {}
@Path(\"/orders\") public class OrderResource {}
@jakarta.enterprise.context.ApplicationScoped public class OrderService {}
@Deprecated public class Legacy {}
";

    let violations = violations_with_options("X010", API_RECORDS, source);

    assert_eq!(
        violations,
        ["11:26 X010 Type 'Legacy' in package 'com.acme.api' must be a public record (rule for '**.api'), not a \
             public class"]
    );
}

#[test]
fn qualified_exceptions_follow_the_imports() {
    let options = r#"X010 = { rules = [{ packages = "**.api", kind = "record",
        except-extends = "jakarta.persistence.AttributeConverter", except-annotated = "jakarta.ws.rs.Path" }] }"#;
    let source = "package com.acme.api;

import other.AttributeConverter;

@Path(\"/a\") class A {}
@other.Path class B {}
class C implements AttributeConverter<X, Y> {}
interface D extends java.util.List<X> {}
";

    let violations = violations_with_options("X010", options, source);

    assert_eq!(
        violations,
        [
            "6:19 X010 Type 'B' in package 'com.acme.api' must be a record (rule for '**.api'), not a class",
            "7:7 X010 Type 'C' in package 'com.acme.api' must be a record (rule for '**.api'), not a class",
            "8:11 X010 Type 'D' in package 'com.acme.api' must be a record (rule for '**.api'), not an interface",
        ]
    );
}

#[test]
fn checks_only_top_level_types_of_matching_packages() {
    let options =
        r#"X010 = { rules = [{ packages = ["**.internal", "com.acme.impl.*"], visibility = "package-private" }] }"#;
    let nested = "package com.acme.internal;

class Helper {
    public static class Nested {}
    public record Row(int a) {}
}
";
    let sub_package = "package com.acme.internal.sub;\n\npublic class Helper {}\n";
    let glob = "package com.acme.impl.orders;\n\npublic interface Orders {}\n";
    let default_package = "public class Helper {}\n";

    assert_eq!(violations_with_options("X010", options, nested), [] as [String; 0]);
    assert_eq!(violations_with_options("X010", options, sub_package), [] as [String; 0]);
    assert_eq!(
        violations_with_options("X010", options, glob),
        ["3:18 X010 Type 'Orders' in package 'com.acme.impl.orders' must be package-private (rule for \
             '**.internal', 'com.acme.impl.*'), not public"]
    );
    assert_eq!(violations_with_options("X010", options, default_package), [] as [String; 0]);
}

#[test]
fn allows_lists_of_kinds_and_appends_the_message() {
    let options = r#"X010 = { rules = [
  { packages = "**.model", kind = ["record", "enum", "interface"], message = "models hold data" },
  { packages = "**.model", visibility = ["public"] },
] }"#;
    let source = "package com.acme.model;

public enum Status { OPEN }
public sealed interface Shape permits Circle {}
@interface Marker {}
";

    let violations = violations_with_options("X010", options, source);

    assert_eq!(
        violations,
        [
            "5:12 X010 Type 'Marker' in package 'com.acme.model' must be a record or enum or interface (rule for \
             '**.model'), not an annotation type: models hold data",
            "5:12 X010 Type 'Marker' in package 'com.acme.model' must be public (rule for '**.model'), not \
             package-private",
        ]
    );
}

#[test]
fn reports_nothing_without_rules() {
    let source = "package com.acme.api;\n\npublic class A {}\n";

    assert_eq!(violations_with_options("X010", "", source), [] as [String; 0]);
}
