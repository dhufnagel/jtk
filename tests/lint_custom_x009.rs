//! X009: annotated types must extend a given type (GitHub issue #27).

mod common;

use std::sync::Arc;

use jtk::lint::{ProjectIndex, RuleOptions, Selection, Settings, lint_file};
use jtk::newlines::line_column;

const OPTIONS: &str = r#"X009 = { rules = [
  { annotation = "QuarkusTest", extends = "com.example.testing.BaseIntegrationTest" },
] }"#;

/// The violations of X009 in `source` with the options, as `line:column message`, linted with the project's other
/// files `others` (and `source` itself), or without a project index if `others` is `None`.
fn violations(options: &str, source: &str, others: Option<&[&str]>) -> Vec<String> {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let selection = Selection::new(vec!["X009".to_string()], vec![]).unwrap();
    let project = others.map(|others| {
        let indexes = others.iter().chain([&source]).map(|text| ProjectIndex::of_file(text));
        Arc::new(ProjectIndex::merge(indexes))
    });
    let settings = Settings { options, project, ..selection.into() };
    let diagnostics = lint_file(source, None, &settings).unwrap();
    diagnostics
        .iter()
        .map(|d| {
            let (line, column) = line_column(source, d.offset);
            format!("{line}:{column} {}", d.message)
        })
        .collect()
}

/// The example of GitHub issue #27, with the base class extended directly.
#[test]
fn direct_extends() {
    let source = "package com.example.orders;

import com.example.testing.BaseIntegrationTest;
import io.quarkus.test.junit.QuarkusTest;

@QuarkusTest
class OrderTest extends BaseIntegrationTest {}

@QuarkusTest
class PlainTest {}

class Unannotated {}
";
    assert_eq!(
        violations(OPTIONS, source, None),
        ["10:7 Type 'PlainTest' annotated with @QuarkusTest must extend com.example.testing.BaseIntegrationTest"]
    );
}

/// A base class of the project between the annotated class and the required one, in the same package, imported, or
/// a member type; a project class that does not lead to the required one is reported.
#[test]
fn indirect_extends_through_the_project() {
    let base = "package com.example.testing;

public abstract class BaseIntegrationTest {}
";
    let orders_base = "package com.example.orders;

import com.example.testing.*;

abstract class OrdersTestBase extends BaseIntegrationTest {
    abstract static class Nested extends OrdersTestBase {}
}
";
    let unrelated = "package com.example.util;

public class Fixtures {}
";
    let source = "package com.example.orders;

import com.example.util.Fixtures;
import io.quarkus.test.junit.QuarkusTest;

@QuarkusTest
class OrderTest extends OrdersTestBase {}

@QuarkusTest
class NestedTest extends OrdersTestBase.Nested {}

@QuarkusTest
class FixtureTest extends Fixtures {}
";
    let others: &[&str] = &[base, orders_base, unrelated];
    assert_eq!(
        violations(OPTIONS, source, Some(others)),
        ["13:7 Type 'FixtureTest' annotated with @QuarkusTest must extend com.example.testing.BaseIntegrationTest"]
    );
}

/// A superclass outside the project cannot extend a class of the project, so the type is reported; it may extend a
/// required class outside the project, so the type is not. Without the project index, a supertype other than the
/// required one may extend it.
#[test]
fn supertypes_outside_the_project() {
    let options = r#"X009 = { rules = [
  { annotation = "QuarkusTest", extends = "com.example.testing.BaseIntegrationTest" },
  { annotation = "Provider", extends = "jakarta.ws.rs.WebApplicationException", message = "mapped by JAX-RS" },
] }"#;
    let base = "package com.example.testing;

public abstract class BaseIntegrationTest {}
";
    let source = "package com.example.orders;

import io.quarkus.test.junit.QuarkusTest;
import jakarta.ws.rs.*;
import jakarta.ws.rs.ext.Provider;
import org.acme.ExternalBase;

@QuarkusTest
class ExternalTest extends ExternalBase {}

@Provider
class NotFound extends NotFoundException {}

@Provider
class Direct extends WebApplicationException {}

@Provider
class Plain extends RuntimeException implements java.io.Serializable {}

@Provider
class Nothing {}
";
    let others: &[&str] = &[base];
    assert_eq!(
        violations(options, source, Some(others)),
        [
            "9:7 Type 'ExternalTest' annotated with @QuarkusTest must extend com.example.testing.BaseIntegrationTest",
            "21:7 Type 'Nothing' annotated with @Provider must extend jakarta.ws.rs.WebApplicationException: mapped by \
             JAX-RS"
        ]
    );
    assert_eq!(
        violations(options, source, None),
        ["21:7 Type 'Nothing' annotated with @Provider must extend jakarta.ws.rs.WebApplicationException: mapped by \
          JAX-RS"]
    );
}

/// An interface to implement, directly, through a superclass or a superinterface; the required type itself and
/// annotations by qualified name.
#[test]
fn interfaces_and_qualified_annotations() {
    let options = r#"X009 = { rules = [
  { annotation = "jakarta.enterprise.context.ApplicationScoped", extends = "com.example.Service" },
] }"#;
    let project = "package com.example;

public interface Service {}
interface Repository extends Service {}
abstract class AbstractService implements Service {}
";
    let source = "package com.example;

import jakarta.enterprise.context.ApplicationScoped;

@ApplicationScoped
class Direct implements Service {}

@ApplicationScoped
class ThroughClass extends AbstractService {}

@ApplicationScoped
interface ThroughInterface extends Repository {}

@jakarta.enterprise.context.ApplicationScoped
class Qualified {}

@other.ApplicationScoped
class OtherAnnotation {}
";
    let others: &[&str] = &[project];
    assert_eq!(
        violations(options, source, Some(others)),
        ["15:7 Type 'Qualified' annotated with @ApplicationScoped must extend com.example.Service"]
    );
    let annotated_itself = "package com.example;

@jakarta.enterprise.context.ApplicationScoped
public interface Service {}
";
    assert_eq!(violations(options, annotated_itself, Some(&[])), Vec::<String>::new());
}

/// The project is read only for files that mention an annotation of a rule, and only with rules.
#[test]
fn needs_the_project_only_for_annotated_files() {
    let selection = Selection::new(vec!["X009".to_string()], vec![]).unwrap();
    let without_rules = Settings::from(selection.clone());
    let with_rules = Settings { options: toml::from_str(OPTIONS).unwrap(), ..selection.into() };

    assert!(!without_rules.needs_project("@QuarkusTest class A {}"));
    assert!(!with_rules.needs_project("@ApplicationScoped class A {}"));
    assert!(with_rules.needs_project("@QuarkusTest class A {}"));
}

/// Names resolve as in Java's scopes: member types of the enclosing classes first, then the file's top-level types,
/// then single-type imports; names that may be types this resolution does not see (inherited member types, local
/// classes, static imports) may be the required type.
#[test]
fn scopes_of_supertype_names() {
    let project = "package com.example.testing;

public abstract class BaseIntegrationTest {
    public abstract static class Nested extends BaseIntegrationTest {}
}
";
    let same_package = "package p;

abstract class BaseTest extends com.example.testing.BaseIntegrationTest {}
";
    let nested_elsewhere = "package p;

import io.quarkus.test.junit.QuarkusTest;

@QuarkusTest
class FirstTest extends BaseTest {}

class Fixtures {
    static class BaseTest {}
}
";
    let member_shadows_import = "package p;

import com.example.testing.BaseIntegrationTest;
import io.quarkus.test.junit.QuarkusTest;

class Outer {
    static class BaseIntegrationTest {}

    @QuarkusTest
    static class ShadowedTest extends BaseIntegrationTest {}
}
";
    let unseen = "package p;

import static com.example.testing.Bases.*;
import com.example.testing.BaseIntegrationTest;
import io.quarkus.test.junit.QuarkusTest;

class Outer extends BaseIntegrationTest {
    @QuarkusTest
    static class InheritedTest extends Nested {}

    @QuarkusTest
    static class StaticImportTest extends Inner {}

    void m() {
        class Local extends BaseIntegrationTest {}
        @QuarkusTest
        class LocalTest extends Local {}
    }
}
";
    let others: &[&str] = &[project, same_package];
    assert_eq!(violations(OPTIONS, nested_elsewhere, Some(others)), Vec::<String>::new());
    assert_eq!(
        violations(OPTIONS, member_shadows_import, Some(others)),
        ["10:18 Type 'ShadowedTest' annotated with @QuarkusTest must extend com.example.testing.BaseIntegrationTest"]
    );
    assert_eq!(violations(OPTIONS, unseen, Some(others)), Vec::<String>::new());
}
