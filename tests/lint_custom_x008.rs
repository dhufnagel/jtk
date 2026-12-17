//! X008: annotated declarations need a visibility (GitHub issue #26).

mod common;
use common::{fixed_with_options, violations_with_options};
use jtk::lint::{RuleOptions, Selection, Settings, fix_with, lint_file};

/// The source after applying the safe and unsafe fixes of X008 with the options.
fn unsafe_fixed(options: &str, source: &str) -> String {
    fix_with(source, &settings(options), true).unwrap()
}

/// The settings that select X008 with the options.
fn settings(options: &str) -> Settings {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let selection = Selection::new(vec!["X008".to_string()], vec![]).unwrap();
    Settings { options, ..selection.into() }
}

/// The example of GitHub issue #26.
#[test]
fn annotation_visibility_issue_example() {
    let options = r#"X008 = { rules = [{ annotation = "VisibleForInterception", visibility = "package-private" }] }"#;
    let source = "class A {
    @VisibleForInterception void intercepted() {}
    @VisibleForInterception public void exposed() {}
    @VisibleForInterception private void hidden() {}
    public void plain() {}
}
";

    let violations = violations_with_options("X008", options, source);

    assert_eq!(
        violations,
        [
            "3:41 X008 Method 'exposed' is annotated with @VisibleForInterception and must be package-private, not public",
            "4:42 X008 Method 'hidden' is annotated with @VisibleForInterception and must be package-private, not private",
        ]
    );
}

/// Types, constructors and fields are checked too, with the access Java gives them: interface members without
/// modifier are public, enum constructors private.
#[test]
fn annotation_visibility_targets_and_effective_access() {
    let options = r#"X008 = { rules = [{ annotation = "Hidden", visibility = "private", message = "internal" }] }"#;
    let source = "@Hidden public class A {
    @Hidden A() {}
    @Hidden protected int a, b;
    @Hidden private int c;
    interface I { @Hidden void m(); @Hidden int X = 1; }
    enum E { ONE; @Hidden E() {} }
}
";

    let violations = violations_with_options("X008", options, source);

    assert_eq!(
        violations,
        [
            "1:22 X008 Type 'A' is annotated with @Hidden and must be private, not public: internal",
            "2:13 X008 Constructor 'A' is annotated with @Hidden and must be private, not package-private: internal",
            "3:27 X008 Field 'a' is annotated with @Hidden and must be private, not protected: internal",
            "5:32 X008 Method 'm' is annotated with @Hidden and must be private, not public: internal",
            "5:49 X008 Field 'X' is annotated with @Hidden and must be private, not public: internal",
        ]
    );
}

/// A list allows several visibilities, such as "anything but public" for `@VisibleForTesting`; a simple annotation
/// name matches qualified uses, a qualified one simple uses of the imported annotation only.
#[test]
fn annotation_visibility_lists_and_annotation_names() {
    let options = r#"X008 = { rules = [
    { annotation = "VisibleForTesting", visibility = ["protected", "package-private", "private"] },
    { annotation = "jakarta.annotation.PostConstruct", visibility = "package-private" },
] }"#;
    let source = "import other.PostConstruct;

class A {
    @VisibleForTesting public void a() {}
    @com.google.common.annotations.VisibleForTesting public void b() {}
    @VisibleForTesting protected void c() {}
    @PostConstruct public void d() {}
    @jakarta.annotation.PostConstruct public void e() {}
}
";

    let violations = violations_with_options("X008", options, source);

    assert_eq!(
        violations,
        [
            "4:36 X008 Method 'a' is annotated with @VisibleForTesting and must be protected, package-private or private, not public",
            "5:66 X008 Method 'b' is annotated with @VisibleForTesting and must be protected, package-private or private, not public",
            "8:51 X008 Method 'e' is annotated with @jakarta.annotation.PostConstruct and must be package-private, not public",
        ]
    );
}

/// The fix sets the one allowed visibility, keeping annotations, other modifiers and comments where they are. It is
/// unsafe, as code elsewhere may use the declaration with its old visibility.
#[test]
fn annotation_visibility_fix() {
    let options = r#"X008 = { rules = [
    { annotation = "Pkg", visibility = "package-private" },
    { annotation = "Priv", visibility = ["private"] },
    { annotation = "Pub", visibility = "public" },
] }"#;
    let source = "class A {
    @Pkg public void a() {}
    @Pkg
    protected static void b() {}
    @Priv /* why */ static final int C = 1;
    @Priv int d;
    @Pub A() {}
    @Pub <T> T e() { return null; }
    @Pub @interface F {}
    @Pub class G {}
    public @Priv void h() {}
}
";

    assert_eq!(fixed_with_options("X008", options, source), source);
    assert_eq!(
        unsafe_fixed(options, source),
        "class A {
    @Pkg void a() {}
    @Pkg
    static void b() {}
    @Priv /* why */ private static final int C = 1;
    @Priv private int d;
    @Pub public A() {}
    @Pub public <T> T e() { return null; }
    @Pub public @interface F {}
    @Pub public class G {}
    private @Priv void h() {}
}
"
    );
}

/// No fix where the visibility is not unambiguous or Java does not allow it.
#[test]
fn annotation_visibility_no_fix_where_not_allowed() {
    let options = r#"X008 = { rules = [
    { annotation = "Priv", visibility = "private" },
    { annotation = "NotPublic", visibility = ["package-private", "private"] },
    { annotation = "Pub", visibility = "public" },
] }"#;
    let source = "@Priv public class A {
    @NotPublic public void a() {}
    interface I { @Priv void b(); }
    @interface J { @Priv int X = 1; }
    abstract static class K { @Priv abstract void c(); @Override @Priv public String toString() { return \"\"; } }
    enum E { ONE; @Pub E() {} }
    void d() { @Priv class Local {} }
    record R(int x) { @Priv public R {} }
}
";

    assert_eq!(violations_with_options("X008", options, source).len(), 9);
    assert_eq!(unsafe_fixed(options, source), source);
}

/// Record constructors must be as visible as the record, accessors public; a public top-level type needs its own
/// file. The fix leaves them alone.
#[test]
fn annotation_visibility_no_fix_for_records_and_other_files() {
    let options = r#"X008 = { rules = [
    { annotation = "Priv", visibility = "private" },
    { annotation = "Pkg", visibility = "package-private" },
    { annotation = "Pub", visibility = "public" },
] }"#;
    let source = "record R(int x) {
    @Priv R(int x) { this.x = x; }
    @Pkg public int x() { return x; }
    @Priv R() { this(0); }
    @Pkg public int twice() { return 2 * x; }
}
@Pub class D {}
";

    let settings = settings(options);
    let diagnostics = lint_file(source, Some(std::path::Path::new("src/R.java")), &settings).unwrap();
    let fixable: Vec<&str> = diagnostics.iter().filter(|d| !d.fix.is_empty()).map(|d| d.message.as_str()).collect();

    assert_eq!(diagnostics.len(), 5);
    assert_eq!(
        fixable,
        [
            "Constructor 'R' is annotated with @Priv and must be private, not package-private",
            "Method 'twice' is annotated with @Pkg and must be package-private, not public",
        ]
    );
}
