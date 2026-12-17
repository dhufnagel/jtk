//! The rules of group J: JPA (Jakarta Persistence, Hibernate).

mod common;
use std::sync::Arc;

use common::{fixed, lines_of, messages, unsafe_fixed, violations, violations_with_options};
use jtk::lint::{ProjectIndex, RuleOptions, Selection, Settings, fix_with, lint_file};
use jtk::newlines::line_column;

/// The lines with violations of the rule in `source`, linted with the names of the project's files `others` (and
/// `source` itself).
fn lines_in_project(code: &str, source: &str, others: &[&str]) -> Vec<usize> {
    let settings = project_settings(code, source, others);
    let diagnostics = lint_file(source, None, &settings).unwrap();
    diagnostics.iter().map(|d| line_column(source, d.offset).0).collect()
}

fn unsafe_fixed_in_project(code: &str, source: &str, others: &[&str]) -> String {
    fix_with(source, &project_settings(code, source, others), true).unwrap()
}

fn project_settings(code: &str, source: &str, others: &[&str]) -> Settings {
    let indexes = others.iter().chain([&source]).map(|text| ProjectIndex::of_file(text));
    let selection = Selection::new(vec![code.to_string()], vec![]).unwrap();
    Settings { project: Some(Arc::new(ProjectIndex::merge(indexes))), ..selection.into() }
}

#[test]
fn ordinal_enum_attribute() {
    let source = r#"import jakarta.persistence.*;

@Entity
class Payment {
    PaymentType type;
    @Enumerated(EnumType.ORDINAL) Status s;
    @Enumerated(EnumType.STRING) Status ok;
    @Convert(converter = X.class) Status c;
    @Enumerated Status bare;
    @Enumerated(value = EnumType.ORDINAL) Status named;
    @Enumerated(STRING) Status statically;
    static Status DEFAULT;
    transient Status cached;
    @Transient Status computed;
    String name;

    enum Status { OPEN, PAID }
}

enum PaymentType { CARD, CASH }
"#;
    assert_eq!(lines_of("J001", source), [5, 6, 9, 10]);
    assert_eq!(
        messages("J001", source)[0],
        "Enum attribute 'type' is persisted by its ordinal, which reordering the constants changes: \
         use @Enumerated(EnumType.STRING)"
    );
}

#[test]
fn ordinal_enum_attribute_in_embeddables_and_mapped_superclasses() {
    let source = r#"import javax.persistence.Embeddable;
import javax.persistence.MappedSuperclass;

@Embeddable
class Address {
    Country country;
}

@MappedSuperclass
abstract class Base {
    Country country;
}

@javax.persistence.Embeddable
record Money(Currency currency, long amount) {}

class NotAnEntity {
    Country country;
}

enum Country { DE, AT }

enum Currency { EUR }
"#;
    assert_eq!(lines_of("J001", source), [6, 11, 15]);
}

#[test]
fn ordinal_enum_attribute_needs_to_know_the_type_is_an_enum() {
    let source = r#"import jakarta.persistence.Entity;
import java.time.DayOfWeek;

@Entity
class Shift {
    DayOfWeek day;
    java.time.Month month;
    java.util.concurrent.TimeUnit unit;
    Unknown unknown;
    Status status;

    class Status {}
}
"#;
    assert_eq!(lines_of("J001", source), [6, 7, 8]);
}

#[test]
fn ordinal_enum_attribute_with_enums_of_other_files() {
    let status = "package com.acme.model;\n\npublic enum Status { OPEN }\n";
    let kind = "package com.acme.other;\n\npublic enum Kind { A }\n";
    let shadowing_kind = "package com.acme.entity;\n\npublic class Kind {}\n";
    let outer = "package com.acme.other;\n\npublic class Outer {\n    public enum Inner { A }\n}\n";
    let source = r#"package com.acme.entity;

import com.acme.model.Status;
import com.acme.other.*;
import jakarta.persistence.Entity;

@Entity
class Order {
    Status status;
    Outer.Inner inner;
    com.acme.model.Status qualified;
    Kind kind;
    Outer outer;
}
"#;
    assert_eq!(lines_in_project("J001", source, &[status, kind, outer]), [9, 10, 11, 12]);
    assert_eq!(lines_in_project("J001", source, &[status, kind, outer, shadowing_kind]), [9, 10, 11]);
}

#[test]
fn ordinal_enum_attribute_resolves_names_as_javac() {
    let source = r#"import com.acme.Status;
import jakarta.persistence.*;

@Entity
class Order {
    Status status;
    Kind kind;
    @Access(AccessType.FIELD) Kind accessed;
    Kind first, second;

    enum Kind { A }
}

class Other {
    enum Status { OPEN }
}
"#;
    assert_eq!(
        violations("J001", source).iter().map(|v| v.split(' ').next().unwrap()).collect::<Vec<_>>(),
        ["7:10", "8:36", "9:10", "9:17"]
    );
    let fixed = unsafe_fixed("J001", source);
    assert!(fixed.contains("    @Enumerated(EnumType.STRING)\n    Kind first, second;\n"), "{fixed}");
    assert_eq!(unsafe_fixed("J001", &fixed), fixed);
}

#[test]
fn ordinal_enum_attribute_element_collections() {
    let source = r#"import jakarta.persistence.*;
import java.util.Map;
import java.util.Set;

@Entity
class User {
    @ElementCollection Set<Role> roles;
    @ElementCollection @Enumerated(EnumType.STRING) Set<Role> named;
    @ElementCollection Map<Role, String> byRole;
    Set<Role> notMapped;

    enum Role { ADMIN }
}
"#;
    assert_eq!(lines_of("J001", source), [7]);
}

#[test]
fn ordinal_enum_attribute_skips_property_access_and_custom_mappings() {
    let source = r#"import jakarta.persistence.*;
import org.hibernate.annotations.JdbcTypeCode;

@Entity
class ByProperty {
    Status status;

    @Id
    Long getId() { return null; }

    enum Status { OPEN }
}

@Entity
@Access(AccessType.PROPERTY)
class Declared {
    Status status;

    enum Status { OPEN }
}

@Entity
class Custom {
    @JdbcTypeCode(12) Status code;

    enum Status { OPEN }
}
"#;
    assert_eq!(violations("J001", source), Vec::<String>::new());
}

#[test]
fn ordinal_enum_attribute_skips_enums_with_auto_applied_converters() {
    let converter = r#"import jakarta.persistence.AttributeConverter;
import jakarta.persistence.Converter;

@Converter(autoApply = true)
class StatusConverter implements AttributeConverter<Status, String> {}
"#;
    let source = r#"import jakarta.persistence.Entity;

@Entity
class Order {
    Status status;
    Kind kind;
}

enum Status { OPEN }

enum Kind { A }
"#;
    assert_eq!(lines_in_project("J001", source, &[]), [5, 6]);
    assert_eq!(lines_in_project("J001", source, &[converter]), [6]);
}

#[test]
fn ordinal_enum_attribute_fix() {
    let source = r#"import jakarta.persistence.Entity;

@Entity
class Payment {
    /** How it was paid. */
    private PaymentType type;
    @jakarta.persistence.Enumerated
    Status bare;
    @jakarta.persistence.Enumerated(jakarta.persistence.EnumType.ORDINAL) Status s;

    enum Status { OPEN }
}

enum PaymentType { CARD }
"#;
    let expected = r#"import jakarta.persistence.Entity;
import jakarta.persistence.EnumType;
import jakarta.persistence.Enumerated;

@Entity
class Payment {
    /** How it was paid. */
    @Enumerated(EnumType.STRING)
    private PaymentType type;
    @jakarta.persistence.Enumerated(EnumType.STRING)
    Status bare;
    @jakarta.persistence.Enumerated(jakarta.persistence.EnumType.STRING) Status s;

    enum Status { OPEN }
}

enum PaymentType { CARD }
"#;
    assert_eq!(fixed("J001", source), source);
    assert_eq!(unsafe_fixed("J001", source), expected);
    assert_eq!(unsafe_fixed("J001", expected), expected);
}

#[test]
fn ordinal_enum_attribute_fix_with_on_demand_import_and_javax() {
    let source = r#"import javax.persistence.*;

@Embeddable
record Money(Currency currency, @Enumerated(ORDINAL) Currency other) {}

enum Currency { EUR }
"#;
    let expected = r#"import javax.persistence.*;
import javax.persistence.EnumType;

@Embeddable
record Money(@Enumerated(EnumType.STRING) Currency currency, @Enumerated(EnumType.STRING) Currency other) {}

enum Currency { EUR }
"#;
    assert_eq!(unsafe_fixed("J001", source), expected);
}

#[test]
fn ordinal_enum_attribute_fix_with_project_enum() {
    let status = "package com.acme.model;\n\npublic enum Status { OPEN }\n";
    let source = r#"package com.acme.entity;

import com.acme.model.Status;
import javax.persistence.Entity;

@Entity
class Order {
    Status status;
}
"#;
    let expected = r#"package com.acme.entity;

import com.acme.model.Status;
import javax.persistence.Entity;
import javax.persistence.EnumType;
import javax.persistence.Enumerated;

@Entity
class Order {
    @Enumerated(EnumType.STRING)
    Status status;
}
"#;
    assert_eq!(unsafe_fixed_in_project("J001", source, &[status]), expected);
}

#[test]
fn ordinal_enum_attribute_is_default() {
    let source = "import jakarta.persistence.Entity;\n\n@Entity\nclass A {\n    E e;\n\n    enum E { X }\n}\n";
    let diagnostics = jtk::lint::lint(source, &Selection::default()).unwrap();
    assert!(diagnostics.iter().any(|d| d.rule.code() == "J001"));
}

/// The source after applying the safe and unsafe fixes of the rule, with the options written as in `[lint.options]`.
fn unsafe_fixed_with_options(code: &str, options: &str, source: &str) -> String {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let selection = Selection::new(vec![code.to_string()], vec![]).unwrap();
    fix_with(source, &Settings { options, ..selection.into() }, true).unwrap()
}

#[test]
fn entity_constructor_visibility() {
    let source = r#"import jakarta.persistence.*;

@Entity
public class Invoice {
    public Invoice() {}
    public Invoice(Customer customer) {}
}

@Entity
class Shielded {
    protected Shielded() {}
}

@Entity
class Hidden {
    Hidden() {}
    private Hidden(int i) {}
}

@Entity
public abstract class Base {
    public Base() {}
}

@Embeddable
public class Address {
    public Address() {}
}

@javax.persistence.MappedSuperclass
public class Audited {
    public Audited() {}
}

public class NotAnEntity {
    public NotAnEntity() {}
}

@Entity
public class Implicit {}
"#;
    assert_eq!(lines_of("J002", source), [5, 27, 32]);
    assert_eq!(
        messages("J002", source)[1],
        "No-arg constructor of embeddable 'Address' is public: only the JPA provider needs it, make it protected"
    );
    assert!(messages("J002", source)[2].starts_with("No-arg constructor of mapped superclass 'Audited'"));
    assert_eq!(
        messages("J002", source)[0],
        "No-arg constructor of entity 'Invoice' is public: only the JPA provider needs it, make it protected"
    );
}

#[test]
fn entity_constructor_visibility_forbid_public() {
    let source = r#"import jakarta.persistence.Entity;

@Entity
public class Invoice {
    public Invoice() {}
    public Invoice(Customer customer) {}
    protected Invoice(int number) {}
}

@Entity
public abstract class Base {
    public Base(String id) {}
}
"#;
    assert_eq!(
        violations_with_options("J002", "J002 = { forbid-public = true }", source),
        [
            "5:12 J002 No-arg constructor of entity 'Invoice' is public: only the JPA provider needs it, make it \
             protected",
            "6:12 J002 Public constructor of entity 'Invoice': create entities through factory methods or non-public \
             constructors (forbid-public)",
            "12:12 J002 Public constructor of entity 'Base': create entities through factory methods or non-public \
             constructors (forbid-public)",
        ]
    );
}

#[test]
fn entity_constructor_visibility_private_no_arg() {
    let source = r#"import jakarta.persistence.Entity;

@Entity
class A {
    protected A() {}
}

@Entity
class B {
    B() {}
}

@Entity
class C {
    private C() {}
}
"#;
    let options = "J002 = { no-arg-visibility = \"private\" }";
    assert_eq!(
        violations_with_options("J002", options, source),
        [
            "5:15 J002 No-arg constructor of entity 'A' is protected: only the JPA provider needs it, make it private",
            "10:5 J002 No-arg constructor of entity 'B' is package-private: only the JPA provider needs it, make it \
             private",
        ]
    );
    let expected = source.replace("protected A()", "private A()").replace("    B() {}", "    private B() {}");
    assert_eq!(unsafe_fixed_with_options("J002", options, source), expected);
    let package_private = "J002 = { no-arg-visibility = \"package-private\" }";
    assert_eq!(unsafe_fixed_with_options("J002", package_private, source), source.replace("protected A()", "A()"));
}

#[test]
fn entity_constructor_visibility_fix() {
    let source = r#"import jakarta.persistence.Entity;

@Entity
public class Invoice {
    /** For the JPA provider. */
    @Deprecated public /* keep */ Invoice() {}
}
"#;
    let expected = source.replace("public /* keep */ Invoice", "protected /* keep */ Invoice");
    assert_eq!(fixed("J002", source), source);
    assert_eq!(unsafe_fixed("J002", source), expected);
    assert_eq!(unsafe_fixed("J002", &expected), expected);
}

#[test]
fn entity_constructor_visibility_is_not_default() {
    let source = "@jakarta.persistence.Entity\npublic class A {\n    public A() {}\n}\n";
    let diagnostics = jtk::lint::lint(source, &Selection::default()).unwrap();
    assert!(!diagnostics.iter().any(|d| d.rule.code() == "J002"));
}
