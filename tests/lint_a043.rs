//! A043: `public` members of non-public types, and B285's option `report-weaker-access`: public and protected methods
//! used only in their own package (GitHub issue #52).

mod common;

use std::sync::Arc;

use common::{unsafe_fixed, violations};
use jtk::lint::{ProjectIndex, RuleOptions, Selection, Settings, fix_with, lint_file};
use jtk::newlines::line_column;

const WEAKER_ACCESS: &str = "B285 = { report-weaker-access = true }";

/// The settings that check B285 with the options in a project of `source` and the other files.
fn project_settings(options: &str, source: &str, others: &[&str]) -> Settings {
    project_settings_for("B285", options, source, others)
}

/// The settings that check the rule with the options in a project of `source` and the other files.
fn project_settings_for(code: &str, options: &str, source: &str, others: &[&str]) -> Settings {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let selection = Selection::new(vec![code.to_string()], vec![]).unwrap();
    let indexes = others.iter().chain([&source]).map(|text| ProjectIndex::of_file(text));
    Settings { options, project: Some(Arc::new(ProjectIndex::merge(indexes))), ..selection.into() }
}

/// The violations of B285 in `source`, as `line:column message`.
fn b285_violations(options: &str, source: &str, others: &[&str]) -> Vec<String> {
    let diagnostics = lint_file(source, None, &project_settings(options, source, others)).unwrap();
    diagnostics
        .iter()
        .map(|d| {
            let (line, column) = line_column(source, d.offset);
            format!("{line}:{column} {}", d.message)
        })
        .collect()
}

#[test]
fn public_method_in_package_private_class() {
    let source = "class Invoices {
    public void sum() {}
    void kept() {}
}
public class Mailer {
    public void send() {}
}
";
    assert_eq!(violations("A043", source), ["2:5 A043"]);
}

#[test]
fn public_fields_constructors_and_nested_types() {
    let source = "class Invoices {
    public int count;
    public Invoices() {}
    public static class Line {}
    public interface Listener {}
}
";
    assert_eq!(violations("A043", source), ["2:5 A043", "3:5 A043", "4:5 A043", "5:5 A043"]);
}

#[test]
fn members_of_effectively_non_public_nested_types() {
    let source = "public class Outer {
    private static class Hidden {
        public void f() {}
        public static class Deeper {
            public void g() {}
        }
    }
    static class PackagePrivate { public int x; }
    protected static class Protected { public void kept() {} }
    public static class Public { public void kept() {} }
    public interface Api {
        class ImplicitlyPublic { public void kept() {} }
    }
    void method() {
        class Local { public void h() {} }
    }
}
";
    assert_eq!(violations("A043", source), ["3:9 A043", "4:9 A043", "5:13 A043", "8:35 A043", "15:23 A043"]);
}

#[test]
fn methods_that_may_override_or_be_called_by_the_jvm_stay_public() {
    let source = "class Task implements Runnable {
    public int count;
    public Task() {}
    public void run() {}
    public void helper() {}
}
class Base extends Thread {
    public void start2() {}
}
enum Color implements Supplier<String> {
    RED;
    public String get() { return \"\"; }
}
record Point(int x, int y) {
    public int x() { return x; }
    public int y(int scale) { return y * scale; }
}
class Plain {
    @Override public String toString() { return \"\"; }
    public boolean equals(Object o) { return false; }
    public int hashCode() { return 0; }
    public Object clone() { return null; }
    public void finalize() {}
    public static void main(String[] args) {}
    public boolean equals(Plain other) { return false; }
}
";
    assert_eq!(violations("A043", source), ["2:5 A043", "3:5 A043", "16:5 A043", "25:5 A043"]);
}

#[test]
fn members_that_junit_4_needs_public_stay_public() {
    let source = "class OldTest {
    @Rule public TemporaryFolder folder = new TemporaryFolder();
    @ClassRule public static ExternalResource resource;
    @Parameter public int input;
    @Parameters public static List<Object[]> data() { return List.of(); }
    @Before public void setUp() {}
    @Test public void runs() {}
    public void helper() {}
}
";
    assert_eq!(violations("A043", source), ["8:5 A043"]);
}

#[test]
fn fix_removes_public_and_is_unsafe() {
    let source = "class Invoices {
    public static final int MAX = 1;
    @Inject
    public Invoices() {}
    /** Sums. */
    public
    void sum() {}
    private static class Line { public int amount; }
}
";
    assert_eq!(common::fixed("A043", source), source);
    assert_eq!(
        unsafe_fixed("A043", source),
        "class Invoices {
    static final int MAX = 1;
    @Inject
    Invoices() {}
    /** Sums. */
    void sum() {}
    private static class Line { int amount; }
}
"
    );
}

#[test]
fn messages_name_the_member_and_the_type() {
    let source = "class Invoices { public Invoices() {} public void sum() {} public int n; public class Line {} }";
    assert_eq!(
        common::messages("A043", source),
        [
            "public constructor `Invoices` in non-public type `Invoices`",
            "public method `sum` in non-public type `Invoices`",
            "public field `n` in non-public type `Invoices`",
            "public type `Line` in non-public type `Invoices`",
        ]
    );
}

#[test]
fn a043_is_in_the_default_set() {
    assert!(jtk::lint::Rule::PublicMemberInNonPublicType.is_default());
}

const MAILER: &str = "package com.example.mail;

public class Mailer {
    public void send() {}
    protected void retry() {}
    public void sendLater() {}
    public void unused() {}
    void packagePrivate() {}
}
";

const SAME_PACKAGE: &str = "package com.example.mail;

class Outbox {
    void flush(Mailer mailer) { mailer.send(); mailer.retry(); mailer.sendLater(); mailer.packagePrivate(); }
}
";

const OTHER_PACKAGE: &str = "package com.example.app;

class App {
    void start(Mailer mailer) { mailer.sendLater(); }
}
";

#[test]
fn weaker_access_reports_methods_used_only_in_their_own_package() {
    assert_eq!(
        b285_violations(WEAKER_ACCESS, MAILER, &[SAME_PACKAGE, OTHER_PACKAGE]),
        [
            "4:17 Public method 'send' is only used in its own package",
            "5:20 Protected method 'retry' is only used in its own package",
            "7:17 Unused public method 'unused'",
        ]
    );
}

#[test]
fn weaker_access_is_opt_in() {
    assert_eq!(b285_violations("", MAILER, &[SAME_PACKAGE, OTHER_PACKAGE]), ["7:17 Unused public method 'unused'"]);
}

#[test]
fn weaker_access_keeps_methods_that_other_packages_may_override_or_reach() {
    let source = "package com.example.mail;

public class Mailer {
    public void overridden() {}
    protected void overriddenAnonymously() {}
    public void named() {}
    public void entryPoint(@Observes StartupEvent event) {}
    @Inject public void annotated() {}
    public static class Nested { public void inPublicNested() {} }
    static class Hidden { public void inHidden() {} }
    public interface Api { void inInterface(); }
}
class Other { public void inPackagePrivateClass() {} }
public class Sender implements Runnable {
    public void mayImplement() {}
}
";
    let same_package = "package com.example.mail;

class Uses {
    void all(Mailer m) {
        m.overridden(); m.overriddenAnonymously(); m.named(); m.entryPoint(null); m.annotated();
        m.inPublicNested(); m.inHidden(); m.inInterface(); m.inPackagePrivateClass(); m.mayImplement();
        String s = \"call named\";
    }
}
";
    let subclass = "package com.example.app;

class Special extends Mailer {
    public void overridden() {}
    Mailer anonymous = new Mailer() { protected void overriddenAnonymously() {} };
}
";
    assert_eq!(
        b285_violations(WEAKER_ACCESS, source, &[same_package, subclass]),
        ["9:46 Public method 'inPublicNested' is only used in its own package"]
    );
}

#[test]
fn weaker_access_fix_removes_the_keyword_and_is_unsafe() {
    let settings = project_settings(WEAKER_ACCESS, MAILER, &[SAME_PACKAGE, OTHER_PACKAGE]);
    assert_eq!(fix_with(MAILER, &settings, false).unwrap(), MAILER);
    let fixed = fix_with(MAILER, &settings, true).unwrap();
    assert!(fixed.contains("\n    void send() {}\n    void retry() {}\n    public void sendLater() {}"), "{fixed}");
}

#[test]
fn members_with_framework_annotations_stay_public() {
    let source = "@Path(\"/items\")
class ItemApi {
    @Inject public ItemApi(Service service) {}
    @GET public List<Item> list() { return List.of(); }
    @ArchTest public static final ArchRule RULE = null;
    @Deprecated @SuppressWarnings(\"unused\") public void old() {}
    @jakarta.annotation.Nullable public String name;
}
@TemplateData
class InvoiceData { public String number() { return \"\"; } }
@RegisterForReflection
class Reflected { public int amount; }
";
    assert_eq!(violations("A043", source), ["3:13 A043", "6:45 A043", "7:34 A043"]);
}

#[test]
fn nested_types_with_a_supertype_stay_public() {
    // Frameworks instantiate implementations of their interfaces by reflection, such as Quarkus test profiles.
    let source = "class ServiceTest {
    public static class Profile implements QuarkusTestProfile {}
    public static class Special extends Base {}
    public static class Plain {}
}
";
    assert_eq!(violations("A043", source), ["4:5 A043"]);
}

#[test]
fn constructors_of_public_records_stay_public() {
    // The canonical constructor must be as accessible as the record.
    let source = "class Outer {
    public record Point(int x) { public Point {} }
    record Hidden(int x) { public Hidden {} }
}
";
    assert_eq!(violations("A043", source), ["2:5 A043", "3:28 A043"]);
}

#[test]
fn inherited_members_of_extended_or_abstract_types_stay_public() {
    // Other packages reach the members of `Base` through the public `Mailer`, and `Base.run()` implements `Runnable`
    // for `Task`.
    let source = "class Base {
    public Base() {}
    public void send() {}
    public int retries;
    public static class Line {}
}
public class Mailer extends Base {}
abstract class Template {
    public void render() {}
}
";
    assert_eq!(violations("A043", source), ["2:5 A043"]);
    let base = "class Base { public void run() {} }";
    let task = "class Task extends Base implements Runnable {}";
    let settings = project_settings_for("A043", "", base, &[task]);
    assert!(lint_file(base, None, &settings).unwrap().is_empty());
}

#[test]
fn weaker_access_skips_interfaces_and_types_extended_in_other_packages() {
    let source = "package a;

public class Base {
    public void run() {}
    public interface Api { public void f(); }
}
";
    let same_package = "package a;\nclass Uses { void f(Base b, Base.Api api) { b.run(); api.f(); } }\n";
    let subclass = "package b;\nclass Task extends a.Base implements Runnable {}\n";
    assert_eq!(b285_violations(WEAKER_ACCESS, source, &[same_package, subclass]), Vec::<String>::new());
    assert_eq!(
        b285_violations(WEAKER_ACCESS, source, &[same_package]),
        ["4:17 Public method 'run' is only used in its own package"]
    );
}
