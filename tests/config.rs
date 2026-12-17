//! The project configuration in `jtk.toml` and directories as arguments.

use std::path::PathBuf;

use jtk::cli::run;

/// A temporary directory with the given files, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str, files: &[(&str, &str)]) -> Dir {
        let dir = std::env::temp_dir().join(format!("jtk-config-{}-{name}", std::process::id()));
        for (file, content) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        Dir(dir)
    }

    fn path(&self, file: &str) -> String {
        self.0.join(file).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The line numbers of the diagnostics in the output of `jtk lint`.
fn line_numbers(out: &str) -> Vec<&str> {
    out.lines().map(|l| l.split(':').nth(1).unwrap()).collect()
}

/// Runs the tool, returning (exit code, stdout with the directory's path removed and `/` as separator, stderr).
fn jtk(dir: &Dir, args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut "".as_bytes(), &mut out, &mut err);
    let prefix = format!("{}{}", dir.0.display(), std::path::MAIN_SEPARATOR);
    // JSON output escapes the `\` of Windows paths.
    let json_prefix = prefix.replace('\\', "\\\\");
    let out = String::from_utf8(out).unwrap().replace(&prefix, "").replace(&json_prefix, "");
    // Windows paths use `\`.
    let out = if cfg!(windows) { out.replace('\\', "/") } else { out };
    (code, out, String::from_utf8(err).unwrap())
}

const LONG_LIST: &str = "class A {\n    void f(int a, int b, int c, int d, int e, int f, int g, int h) {}\n}\n";

#[test]
fn selects_rules_and_sets_their_parameters() {
    let config = "[lint]\nselect = [\"C010\"]\n";
    let d = Dir::new("parameters", &[("jtk.toml", config), ("src/A.java", LONG_LIST)]);
    let (code, out, _) = jtk(&d, &["lint", &d.path("src")]);
    assert_eq!((code, out.as_str()), (1, "src/A.java:2:10: C010 More than 7 parameters (found 8).\n"));

    std::fs::write(d.path("jtk.toml"), format!("{config}[lint.options.C010]\nmax = 8\n")).unwrap();
    assert_eq!(jtk(&d, &["lint", &d.path("src")]), (0, String::new(), String::new()));
    // The command line replaces the selection, but keeps the parameters.
    assert_eq!(jtk(&d, &["lint", "--select", "C01", &d.path("src")]).0, 0);
}

#[test]
fn excludes_files_and_ignores_rules_per_file() {
    let config = "exclude = [\"src/generated\"]\n\n[lint]\nselect = [\"C010\"]\n\n[lint.per-file-ignores]\n\"**/*Test.java\" = [\"C\"]\n";
    let files = [
        ("jtk.toml", config),
        ("src/A.java", LONG_LIST),
        ("src/ATest.java", LONG_LIST),
        ("src/generated/G.java", LONG_LIST),
    ];
    let d = Dir::new("exclude", &files);
    let (_, out, _) = jtk(&d, &["lint", &d.path("")]);
    assert_eq!(out, "src/A.java:2:10: C010 More than 7 parameters (found 8).\n");
    // A file given explicitly is checked even if excluded.
    assert_eq!(jtk(&d, &["lint", &d.path("src/generated/G.java")]).0, 1);
}

#[test]
fn nearest_configuration_applies() {
    let files = [
        ("jtk.toml", "[lint]\nselect = [\"C010\"]\n"),
        ("legacy/jtk.toml", "[lint]\nselect = [\"C010\"]\n\n[lint.options.C010]\nmax = 8\n"),
        ("A.java", LONG_LIST),
        ("legacy/B.java", LONG_LIST),
    ];
    let d = Dir::new("nearest", &files);
    let (_, out, _) = jtk(&d, &["lint", &d.path("")]);
    assert_eq!(out, "A.java:2:10: C010 More than 7 parameters (found 8).\n");
    let (_, out, _) = jtk(&d, &["lint", "--config", &d.path("jtk.toml"), &d.path("")]);
    assert_eq!(out.lines().count(), 2);
}

#[test]
fn java_version_and_format_settings() {
    let source = "import b.B;\nimport a.A;\n\nclass C {\n    A a;\n    B b;\n\n    void f(Object o) {\n        if (o instanceof String) {\n            String s = (String) o;\n            a.use(s);\n        }\n    }\n}\n";
    let config = "java = 11\n\n[format]\nsort-imports = false\n\n[lint]\nselect = [\"M001\"]\n";
    let d = Dir::new("format", &[("jtk.toml", config), ("C.java", source)]);
    assert_eq!(jtk(&d, &["check", &d.path("C.java")]), (0, String::new(), String::new()));
    assert_eq!(jtk(&d, &["lint", "--java", "17", &d.path("C.java")]).0, 1);
    assert_eq!(jtk(&d, &["format", &d.path("C.java")]).1, source);
}

#[test]
fn configuration_errors() {
    let d = Dir::new("errors", &[("jtk.toml", "[lint]\nselect = [\"X1\"]\n"), ("A.java", "class A {}\n")]);
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!((code, err), (2, format!("{}: no rule matches 'X1'\n", d.path("jtk.toml"))));

    std::fs::write(d.path("jtk.toml"), "[lint.options.C013]\nmaximum = 8\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `maximum`, expected `max`"), "{err}");

    std::fs::write(d.path("jtk.toml"), "[lint.options.C010]\nmax-constructors = 8\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `max-constructors`"), "{err}");

    std::fs::write(d.path("jtk.toml"), "[lint.options.N004]\napply-to-privat = false\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `apply-to-privat`"), "{err}");
}

#[test]
fn rule_parameters_have_checkstyle_names() {
    let config = "[lint]\nselect = [\"I002\", \"N013\", \"A015\"]\n\n[lint.options]\nI002 = { illegal-pkgs = [\"com.acme\"] }\nN013 = { allowed-abbreviation-length = 1 }\nA015 = { ignore-numbers = [7] }\n";
    let source = "import com.acme.Internal;\n\nclass A {\n    int parseXMLDoc = 7;\n    int b = 1;\n}\n";
    let d = Dir::new("rule-parameters", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    let codes: Vec<&str> = out.lines().map(|l| l.split(' ').nth(1).unwrap()).collect();
    assert_eq!(codes, ["I002", "N013", "A015"]);
}

#[test]
fn visibility_modifier_options() {
    let config = "[lint]\nselect = [\"A003\"]\n\n[lint.options.A003]\nignore-annotated = [\"jakarta.inject.Inject\", \"org.mockito.Mock\"]\n";
    let source = r#"import jakarta.inject.Inject;
import org.junit.Rule;
import other.Mock;

class A {
    @Inject Object injected;
    @jakarta.inject.Inject Object qualified;
    @Mock Object otherMock;
    @org.mockito.Mock Object mock;
    @Rule public Object rule;
    protected int b;
    int c;
}
"#;
    let d = Dir::new("visibility-modifier", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["8", "10", "11", "12"], "{out}");

    std::fs::write(d.path("jtk.toml"), format!("{config}protected-allowed = true\n")).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["8", "10", "12"], "{out}");

    let allowed = format!("{config}package-private-allowed = true\nprotected-allowed = true\n");
    std::fs::write(d.path("jtk.toml"), allowed).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["10"], "{out}");
}

#[test]
fn final_class_ignore_annotated() {
    let source = r#"import jakarta.persistence.Entity;
import other.Embeddable;

@Entity
class A {
    private A() {}
}

@jakarta.persistence.MappedSuperclass
class B {
    private B() {}
}

@Embeddable
class C {
    private C() {}
}

@Deprecated
class D {
    private D() {}
}
"#;
    let d = Dir::new("final-class", &[("jtk.toml", "[lint]\nselect = [\"A002\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4", "9", "14", "19"], "{out}");

    let config = "[lint]\nselect = [\"A002\"]\n\n[lint.options]\nA002 = { ignore-annotated = [\"jakarta.persistence.Entity\", \"jakarta.persistence.Embeddable\", \"jakarta.persistence.MappedSuperclass\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["14", "19"], "{out}");
}

#[test]
fn magic_number_ignore_annotation() {
    let source = r#"@Cache(maxAge = 600)
class A {
    @Size(max = 366) String name;
    @Throttled(maxCallsPerSecond = 100)
    void f(@Min(18) int age) {
        @Max(65) int b = 3;
        java.util.List<@Size(max = 4) String> c = null;
    }
}
"#;
    let d = Dir::new("magic-number-annotation", &[("jtk.toml", "[lint]\nselect = [\"A015\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["1", "3", "4", "5", "6", "6", "7"], "{out}");

    let config = "[lint]\nselect = [\"A015\"]\n\n[lint.options]\nA015 = { ignore-annotation = true }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["6"], "{out}");
}

#[test]
fn magic_number_ignore_hash_code_method() {
    let source = r#"class A {
    int a;
    @Override
    public int hashCode() {
        java.util.function.IntSupplier s = () -> 37 * a;
        return 31 * a + 17 + new Object() { int f() { return 5; } }.f();
    }
    int hashCode(int seed) {
        return 31 * seed;
    }
    int other() {
        return 31 * a;
    }
}
"#;
    let d = Dir::new("magic-number-hash-code", &[("jtk.toml", "[lint]\nselect = [\"A015\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5", "6", "6", "6", "9", "12"], "{out}");

    let config = "[lint]\nselect = [\"A015\"]\n\n[lint.options]\nA015 = { ignore-hash-code-method = true }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["6", "9", "12"], "{out}");
}

#[test]
fn magic_number_ignore_field_declaration() {
    let source = r#"class A {
    int a = 5;
    int[] b = {6, 7};
    final int[] c = new int[8];
    @Size(max = 9) String d;
    Object e = new Object() { int f = 10; int g() { return 11; } };
    void m() { int h = 12; }
    enum E { X; int i = 13; }
    record R(int x) { static int j = 14; }
    Runnable r = () -> { int k = 15; };
    int l = foo(16);
    static int foo(int x) { return x; }
}
"#;
    let d = Dir::new("magic-number-field", &[("jtk.toml", "[lint]\nselect = [\"A015\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "3", "4", "5", "6", "6", "7", "8", "9", "10", "11"], "{out}");

    let compact = "int m = 17;\n\nvoid main() {\n    System.out.println(m * 18);\n}\n";
    std::fs::write(d.path("B.java"), compact).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("B.java")]);
    assert_eq!(line_numbers(&out), ["1", "4"], "{out}");

    let config = "[lint]\nselect = [\"A015\"]\n\n[lint.options]\nA015 = { ignore-field-declaration = true }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["6", "7", "8", "10"], "{out}");
    let (_, out, _) = jtk(&d, &["lint", &d.path("B.java")]);
    assert_eq!(line_numbers(&out), ["4"], "{out}");
}

#[test]
fn throws_exception_ignore_parameter_types() {
    let source = r#"import jakarta.interceptor.InvocationContext;
import com.example.Task;

class A {
    Object a(InvocationContext context) throws Exception { return null; }
    void b(Task task) throws Exception {}
    void c(java.util.concurrent.Callable<String> task) throws Exception {}
    void d(String name) throws Exception {}
}

class B {
    Object e(InvocationContext context) throws Exception { return null; }
}
"#;
    let d = Dir::new("throws-exception", &[("jtk.toml", "[lint]\nselect = [\"A010\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["6", "7", "8"], "{out}");

    let config = "[lint]\nselect = [\"A010\"]\n\n[lint.options]\nA010 = { ignore-parameter-types = [\"com.example.Task\", \"java.util.concurrent.Callable\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5", "8", "12"], "{out}");

    std::fs::write(
        d.path("jtk.toml"),
        "[lint]\nselect = [\"A010\"]\n\n[lint.options]\nA010 = { ignore-parameter-types = [] }\n",
    )
    .unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5", "6", "7", "8", "12"], "{out}");
}

#[test]
fn default_time_zone_replacements() {
    let source = "import java.time.LocalDate;\nimport java.time.LocalTime;\n\nclass A {\n    Object a = LocalDate.now();\n    Object b = LocalTime.now();\n}\n";
    let config = "[lint]\nselect = [\"B148\"]\n\n[lint.options]\nB148 = { replacements = { \"java.time.LocalDate\" = \"TimeSource.currentDate()\" }, import = \"com.example.TimeSource\" }\n";
    let d = Dir::new("default-time-zone", &[("jtk.toml", config), ("A.java", source)]);
    let (code, _, err) = jtk(&d, &["lint", "--fix", &d.path("A.java")]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        std::fs::read_to_string(d.path("A.java")).unwrap(),
        "import com.example.TimeSource;\nimport java.time.LocalDate;\nimport java.time.LocalTime;\nimport java.time.ZoneId;\n\nclass A {\n    Object a = TimeSource.currentDate();\n    Object b = LocalTime.now(ZoneId.systemDefault());\n}\n"
    );

    for (options, error) in [
        (
            "replacements = { \"java.time.Instant\" = \"TimeSource.now()\" }",
            "unknown type `java.time.Instant`, expected one of `java.time.LocalDate`",
        ),
        ("replacements = { \"LocalDate\" = \"TimeSource.currentDate()\" }", "unknown type `LocalDate`"),
        ("import = \"TimeSource\"", "`import` must be a qualified class name, not `TimeSource`"),
        ("import = \"com.example.TimeSource\"", "`import = \"com.example.TimeSource\"` needs `replacements`"),
    ] {
        let config = format!("[lint]\nselect = [\"B148\"]\n\n[lint.options]\nB148 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();
        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn raw_exception_thrown_illegal_class_names() {
    let source = r#"class A {
    void a() { throw new Exception("not found"); }
    void b() { throw new java.lang.Exception(); }
    void c() { throw new RuntimeException(); }
    void d() throws Exception, RuntimeException {}
}
"#;
    let d = Dir::new("raw-exception-thrown", &[("jtk.toml", "[lint]\nselect = [\"B286\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "4"], "{out}");

    let config =
        "[lint]\nselect = [\"B286\"]\n\n[lint.options]\nB286 = { illegal-class-names = [\"RuntimeException\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4"], "{out}");

    let config = "[lint]\nselect = [\"B021\"]\n\n[lint.options]\nB021 = { illegal-class-names = [\"Exception\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5"], "{out}");
}

#[test]
fn illegal_throws_ignore_parameter_types() {
    let source = r#"import org.mockito.invocation.InvocationOnMock;
import com.example.Task;

class A {
    Object a(InvocationOnMock invocation) throws Throwable { return invocation.callRealMethod(); }
    void b(String name, Task task) throws Throwable {}
    void c(jakarta.interceptor.InvocationContext context) throws RuntimeException {}
    void d(InvocationOnMock[] invocations) throws Throwable {}
}

class B {
    void e(other.InvocationOnMock invocation) throws Error {}
}
"#;
    let d = Dir::new("illegal-throws", &[("jtk.toml", "[lint]\nselect = [\"B021\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5", "6", "7", "8", "12"], "{out}");

    let config = "[lint]\nselect = [\"B021\"]\n\n[lint.options]\nB021 = { ignore-parameter-types = [\"org.mockito.invocation.InvocationOnMock\", \"com.example.Task\", \"jakarta.interceptor.InvocationContext\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["8", "12"], "{out}");

    let config = "[lint]\nselect = [\"B021\"]\n\n[lint.options]\nB021 = { illegal-class-names = [\"Error\"], ignore-parameter-types = [\"com.example.Task\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["12"], "{out}");

    let config = "[lint]\nselect = [\"B020\"]\n\n[lint.options]\nB020 = {}\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_ne!(code, 2, "{err}");

    let config =
        "[lint]\nselect = [\"B020\"]\n\n[lint.options]\nB020 = { ignore-parameter-types = [\"com.example.Task\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `ignore-parameter-types`"), "{err}");
}

#[test]
fn avoid_static_import_excludes() {
    let config = "[lint]\nselect = [\"I003\"]\n\n[lint.options]\nI003 = { excludes = [\"java.lang.Math.max\", \"org.hamcrest.Matchers.*\", \" java.lang.Math.min\"] }\n";
    let source = r#"import static java.lang.Math.max;
import static java.lang.Math.min;
import static java.lang.Math.*;
import static org.hamcrest.Matchers.is;
import static org.hamcrest.Matchers.*;
import static org.hamcrest.Matchers.Inner.value;
import static org.hamcrest.MatchersX.is;
import static org.hamcrest.MatchersX.*;
import static org.hamcrest.Matchers.Inner.*;
import static org.hamcrest . Matchers . is;

class A {}
"#;
    let d = Dir::new("avoid-static-import", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    let lines: Vec<&str> = out.lines().map(|l| l.split(':').nth(1).unwrap()).collect();
    assert_eq!(lines, ["2", "3", "6", "7", "8", "9"], "{out}");
}

const NULL_CHECK: &str =
    "class A {\n    boolean f(String x) {\n        if (x.equals(null)) return true;\n        return false;\n    }\n}\n";

#[test]
fn fix_policy_decides_which_fixes_apply() {
    let config = "[lint]\nselect = [\"S001\", \"B009\"]\nunfixable = [\"S001\"]\nextend-safe-fixes = [\"B009\"]\n";
    let d = Dir::new("fix-policy", &[("jtk.toml", config), ("A.java", NULL_CHECK)]);
    let (code, out, _) = jtk(&d, &["lint", "--fix", &d.path("A.java")]);
    assert_eq!((code, out.as_str()), (1, "A.java:3:9: S001 'if' body without braces\n"));
    let fixed = std::fs::read_to_string(d.path("A.java")).unwrap();
    assert!(fixed.contains("if (x == null) return true;"), "{fixed}");
}

#[test]
fn reports_as_json() {
    let source = "class A {\n    boolean f(String x) {\n        if (x.equals(null)) return true;\n            return false;\n    }\n}\n";
    let d = Dir::new("json", &[("A.java", source)]);
    let (code, out, _) = jtk(&d, &["check", "--output-format", "json", &d.path("A.java")]);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let expected = serde_json::json!({
        "unformatted": ["A.java"],
        "violations": [
            {"file": "A.java", "line": 3, "column": 9, "code": "S001", "message": "'if' body without braces", "fix": "safe"},
            {"file": "A.java", "line": 3, "column": 13, "code": "B009", "message": "equals(null) instead of == null", "fix": "unsafe"},
        ],
    });
    assert_eq!((code, report), (1, expected));
}

const SERVICE: &str = "public class Service {
    public void used() {}
    public void unused() {}
    protected void unusedProtected() {}
    void unusedPackagePrivate() {}
    private void unusedPrivate() {}
    void calledByName() {}
    void referenced() {}
    @Override public String toString() { return \"\"; }
    public static void main(String[] args) {}
    @Deprecated void annotated() {}
    Service() {}
    Runnable r = new Runnable() { public void tick() {} };
    interface Api { void unusedInInterface(); }
}
";

const CLIENT: &str = "class Client {
    void f(Service s) {
        s.used();
        Runnable r = s::referenced;
    }
    String name = \"calledByName\";
}
";

#[test]
fn unused_methods_are_found_in_the_whole_project() {
    let files = [
        ("jtk.toml", "[lint]\nselect = [\"B285\"]\n"),
        ("src/main/java/Service.java", SERVICE),
        ("src/test/java/Client.java", CLIENT),
    ];
    let d = Dir::new("unused-methods", &files);
    let expected = "src/main/java/Service.java:3:17: B285 Unused public method 'unused'
src/main/java/Service.java:4:20: B285 Unused protected method 'unusedProtected'
src/main/java/Service.java:5:10: B285 Unused package-private method 'unusedPackagePrivate'
src/main/java/Service.java:14:26: B285 Unused public method 'unusedInInterface'
";
    // Uses in files that are not checked count too.
    let (code, out, _) = jtk(&d, &["lint", &d.path("src/main/java/Service.java")]);
    assert_eq!((code, out.as_str()), (1, expected));
    let in_client = "src/test/java/Client.java:2:10: B285 Unused package-private method 'f'\n";
    assert_eq!(jtk(&d, &["lint", &d.path("")]).1, format!("{expected}{in_client}"));
}

#[test]
fn without_a_configuration_only_the_checked_files_are_the_project() {
    let d = Dir::new("unused-methods-no-config", &[("Service.java", SERVICE), ("Client.java", CLIENT)]);
    let (_, out, _) = jtk(&d, &["lint", "--select", "B285", &d.path("Service.java")]);
    assert!(out.contains("Unused public method 'used'"), "{out}");
    let (_, out, _) = jtk(&d, &["lint", "--select", "B285", &d.path("")]);
    assert!(!out.contains("'used'"), "{out}");
}

#[test]
fn entry_points_of_jakarta_ee_and_quarkus_are_used() {
    let resource = "@Path(\"/items\")
public class ItemResource {
    @GET public List<ItemDto> list() { return List.of(); }
    @POST public void create(@Valid CreateItem body, @PathParam(\"id\") Query query) {}
    @UserMessage(\"\"\"
        {item.getPrompt()}
        \"\"\")
    String ask(Item item);
}
";
    let items = "class ItemDto { public String getName() { return \"\"; } public void unusedOnDto() {} }
class CreateItem { public void setName(String name) {} }
class Query { public void setId(String id) {} }
class Metadata { public void setHidden(boolean hidden) {} public void unusedOnMetadata() {} }
class Item {
    public String getPrompt() { return \"\"; }
    public BigDecimal getPrice() { return null; }
    public boolean isZero() { return false; }
    public void setPrice(BigDecimal price) {}
}
class Events {
    void onStart(@Observes StartupEvent event) {}
    void notAnObserver(@NotNull String s) {}
}
@Provider
class NotFoundMapper implements ExceptionMapper<NotFoundException> {
    public Response toResponse(NotFoundException e) { return null; }
    public void helper() {}
}
class Validator implements ConstraintValidator<Valid, String> {
    public boolean isValid(String value, ConstraintValidatorContext context) { return true; }
}
class NoSupertype { public boolean isValid(String value) { return true; } }
@SuppressWarnings(\"unused\")
class Kept { public void unused() {} }
class Patterns { public void keptByPattern() {} void packagePrivate() {} }
class Reader { Metadata read(Jsonb jsonb, String s) { return jsonb.fromJson(s, Metadata.class); } }
";
    let template = "<p>{item.price}</p>{#if item.isZero}0{/if}";
    let config = "[lint]\nselect = [\"B285\"]\n\n[lint.options.B285]\nentry-point-patterns = [\"Patterns.kept*\"]\n";
    let files = [
        ("jtk.toml", config),
        ("src/main/java/ItemResource.java", resource),
        ("src/main/java/Items.java", items),
        ("src/main/resources/templates/item.html", template),
    ];
    let d = Dir::new("entry-points", &files);
    let (_, out, _) = jtk(&d, &["lint", &d.path("src/main/java")]);
    assert_eq!(
        out,
        "src/main/java/Items.java:1:68: B285 Unused public method 'unusedOnDto'
src/main/java/Items.java:3:27: B285 Unused public method 'setId'
src/main/java/Items.java:4:71: B285 Unused public method 'unusedOnMetadata'
src/main/java/Items.java:9:17: B285 Unused public method 'setPrice'
src/main/java/Items.java:13:10: B285 Unused package-private method 'notAnObserver'
src/main/java/Items.java:23:36: B285 Unused public method 'isValid'
src/main/java/Items.java:26:54: B285 Unused package-private method 'packagePrivate'
src/main/java/Items.java:27:25: B285 Unused package-private method 'read'
"
    );

    // Only the visibilities asked for.
    let config = format!("{config}visibilities = [\"public\"]\n");
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("src/main/java")]);
    assert!(!out.contains("package-private"), "{out}");
}

#[test]
fn jax_rs_resources_need_only_path() {
    // Quarkus finds resources by `@Path` alone; their methods are entry points by their own annotations.
    let resource = "@Path(\"/items\")
public class ItemResource {
    @GET public List<String> list() { return format(List.of()); }
    @Path(\"{id}\") public ItemSubResource item() { return new ItemSubResource(); }
    List<String> format(List<String> items) { return items; }
    public void helper() {}
}
";
    // An interface as the OpenAPI generator writes it, implemented without `@Override`.
    let api = "@Path(\"/orders\")
public interface OrderApi {
    @GET List<Order> listOrders(@QueryParam(\"q\") String q);
}
";
    let implementation = "public class OrderResource implements OrderApi {
    public List<Order> listOrders(String q) { return List.of(); }
    public void deleteAll() {}
}
class Standalone { public List<Order> listOrders(String q) { return List.of(); } }
";
    let files = [
        ("jtk.toml", "[lint]\nselect = [\"B285\"]\n"),
        ("src/main/java/ItemResource.java", resource),
        ("src/main/java/OrderApi.java", api),
        ("src/main/java/OrderResource.java", implementation),
    ];
    let d = Dir::new("jax-rs", &files);
    let (_, out, _) = jtk(&d, &["lint", &d.path("src/main/java")]);
    assert_eq!(
        out,
        "src/main/java/ItemResource.java:6:17: B285 Unused public method 'helper'
src/main/java/OrderResource.java:3:17: B285 Unused public method 'deleteAll'
src/main/java/OrderResource.java:5:39: B285 Unused public method 'listOrders'
"
    );
}

#[test]
fn weaker_access_reads_the_packages_of_the_whole_project() {
    let mailer = "package mail;\npublic class Mailer {\n    public void send() {}\n    public void sendLater() {}\n}\n";
    let outbox = "package mail;\nclass Outbox { void f(Mailer m) { m.send(); m.sendLater(); } }\n";
    let app = "package app;\nclass App { void f(mail.Mailer m) { m.sendLater(); } }\n";
    let config = "[lint]\nselect = [\"B285\"]\n\n[lint.options.B285]\nreport-weaker-access = true\n";
    let files = [
        ("jtk.toml", config),
        ("src/main/java/mail/Mailer.java", mailer),
        ("src/main/java/mail/Outbox.java", outbox),
        ("src/main/java/app/App.java", app),
    ];
    let d = Dir::new("weaker-access", &files);
    let (code, out, _) = jtk(&d, &["lint", &d.path("src/main/java/mail/Mailer.java")]);
    let expected = "src/main/java/mail/Mailer.java:3:17: B285 Public method 'send' is only used in its own package\n";
    assert_eq!((code, out.as_str()), (1, expected));
}

/// Records with more than the 8 components C011 allows.
const RECORDS: &str = r#"import io.quarkus.qute.TemplateData;
import other.RegisterForReflection;

@TemplateData
record A(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}

@io.quarkus.runtime.annotations.RegisterForReflection
record B(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}

@RegisterForReflection
record C(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}

record D(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
"#;

#[test]
fn record_component_number_ignore_annotated() {
    let d = Dir::new("record-annotated", &[("jtk.toml", "[lint]\nselect = [\"C011\"]\n"), ("A.java", RECORDS)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4", "7", "10", "13"], "{out}");

    let config = "[lint]\nselect = [\"C011\"]\n\n[lint.options]\nC011 = { ignore-annotated = [\"io.quarkus.qute.TemplateData\", \"io.quarkus.runtime.annotations.RegisterForReflection\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["10", "13"], "{out}");
}

#[test]
fn record_component_number_ignore_name_patterns() {
    let source = "record OrderRequest(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
record OrderRequestRow(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
record ExportRow(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
record Order(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
";
    let config = "[lint]\nselect = [\"C011\"]\n\n[lint.options]\nC011 = { ignore-name-patterns = [\".*Request\", \"Export(Row)?\"] }\n";
    let d = Dir::new("record-name-patterns", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "4"], "{out}");

    let config = "[lint]\nselect = [\"C011\"]\n\n[lint.options]\nC011 = { ignore-name-patterns = [\"Order(\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("invalid pattern `Order(`"), "{err}");
}

#[test]
fn record_component_number_access_modifiers() {
    let source = "public record A(int a, int b, int c, int d, int e, int f, int g, int h, int i) {
    protected record B(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
    private record C(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
    record D(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}

interface E {
    record F(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}

enum G {
    ;
    record H(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}
";
    let d = Dir::new("record-access-modifiers", &[("jtk.toml", "[lint]\nselect = [\"C011\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["1", "2", "3", "4", "8", "13"], "{out}");

    let config = "[lint]\nselect = [\"C011\"]\n\n[lint.options]\nC011 = { access-modifiers = [\"protected\", \"package-private\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "4", "13"], "{out}");

    let config =
        "[lint]\nselect = [\"C011\"]\n\n[lint.options]\nC011 = { access-modifiers = [\"public\", \"private\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["1", "3", "8"], "{out}");
}

/// A method and constructors of 9 parameters each, more than the 7 C010 allows. The compact constructor has none.
const LONG_METHOD_AND_CONSTRUCTORS: &str = "class A {
    void f(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
    A(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}

record R(int a, int b, int c, int d, int e, int f, int g, int h, int i) {
    R(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}

record S(int a, int b, int c, int d, int e, int f, int g, int h, int i) {
    S {}
}

enum E {
    X;

    E(int a, int b, int c, int d, int e, int f, int g, int h, int i) {}
}
";

#[test]
fn parameter_number_max_constructor() {
    let d = Dir::new(
        "max-constructor",
        &[("jtk.toml", "[lint]\nselect = [\"C010\"]\n"), ("A.java", LONG_METHOD_AND_CONSTRUCTORS)],
    );
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "7", "17"], "{out}");

    let config = "[lint]\nselect = [\"C010\"]\n\n[lint.options]\nC010 = { max-constructor = 9 }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(out, "A.java:2:10: C010 More than 7 parameters (found 9).\n");

    let config = "[lint]\nselect = [\"C010\"]\n\n[lint.options]\nC010 = { max = 9, max-constructor = 8 }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3", "7", "17"], "{out}");
    assert!(out.starts_with("A.java:3:5: C010 More than 8 parameters (found 9).\n"), "{out}");
}

#[test]
fn parameter_number_ignore_overridden_methods() {
    let source = "class A extends B {
    @Override public void f(int a, int b, int c, int d, int e, int f, int g, int h) {}
    @java.lang.Override public void g(int a, int b, int c, int d, int e, int f, int g, int h) {}
    @Deprecated public void h(int a, int b, int c, int d, int e, int f, int g, int h) {}
}
";
    let d = Dir::new("ignore-overridden", &[("jtk.toml", "[lint]\nselect = [\"C010\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "4"], "{out}");

    let config = "[lint]\nselect = [\"C010\"]\n\n[lint.options]\nC010 = { ignore-overridden-methods = true }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4"], "{out}");
}

#[test]
fn parameter_number_ignore_annotated() {
    let source = "import jakarta.inject.Inject;
import other.Generated;

class A {
    @Inject A(int a, int b, int c, int d, int e, int f, int g, int h) {}
    @javax.annotation.processing.Generated void f(int a, int b, int c, int d, int e, int f, int g, int h) {}
    @Generated void g(int a, int b, int c, int d, int e, int f, int g, int h) {}
    void h(int a, int b, int c, int d, int e, int f, int g, int h) {}
}
";
    let d = Dir::new("ignore-annotated", &[("jtk.toml", "[lint]\nselect = [\"C010\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5", "6", "7", "8"], "{out}");

    let config = "[lint]\nselect = [\"C010\"]\n\n[lint.options]\nC010 = { ignore-annotated = [\"jakarta.inject.Inject\", \"javax.annotation.processing.Generated\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["7", "8"], "{out}");
}

/// Imports of `java.util.logging.Logger`, its package, its members and nested classes.
const LOGGER_IMPORTS: &str = "import java.util.logging.Logger;
import java.util.logging.Level;
import static java.util.logging.Logger.getLogger;
import java.util.logging.Logger.Inner;
import java.util.logging.Logger.*;
import org.apache.commons.lang3.StringUtils;
import org.apache.commons.lang3.StringUtilsTest;
import sun.misc.Unsafe;

class A {}
";

#[test]
fn illegal_import_illegal_classes() {
    let config = "[lint]\nselect = [\"I002\"]\n\n[lint.options]\nI002 = { illegal-classes = [\"java.util.logging.Logger\", \"org.apache.commons.lang3.StringUtils\"] }\n";
    let d = Dir::new("illegal-classes", &[("jtk.toml", config), ("A.java", LOGGER_IMPORTS)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    // The class with its static members, nested classes and members on demand, but not `StringUtilsTest`.
    assert_eq!(line_numbers(&out), ["1", "3", "4", "5", "6", "8"], "{out}");
}

#[test]
fn illegal_import_regexp() {
    let config = r#"[lint]
select = ["I002"]

[lint.options]
I002 = { regexp = true, illegal-pkgs = ["sun", 'org\.apache\.commons\.lang3?'], illegal-classes = ['java\.util\.logging\.Logg(er)'] }
"#;
    let d = Dir::new("illegal-import-regexp", &[("jtk.toml", config), ("A.java", LOGGER_IMPORTS)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["1", "3", "4", "5", "6", "7", "8"], "{out}");

    let config =
        "[lint]\nselect = [\"I002\"]\n\n[lint.options]\nI002 = { regexp = true, illegal-classes = [\"Logger(\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("invalid pattern `Logger(`"), "{err}");

    let config =
        "[lint]\nselect = [\"I002\"]\n\n[lint.options]\nI002 = { regexp = true, illegal-pkgs = [\"java.(util\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("invalid pattern `java.(util`:"), "{err}");
}

#[test]
fn constant_name_apply_to_private() {
    let source = "class A {
    public static final int publicValue = 1;
    protected static final int protectedValue = 2;
    static final int packageValue = 3;
    private static final java.text.DateFormat dateFormat = null;
    private static int counter;
    private final int Total = 0;
}
";
    let config = "[lint]\nselect = [\"N\"]\n";
    let d = Dir::new("constant-apply-to-private", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "4", "5", "7"], "{out}");

    // N003 and N005 do not check the private constant N004 skips.
    let config = "[lint]\nselect = [\"N\"]\n\n[lint.options]\nN004 = { apply-to-private = false }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "4", "7"], "{out}");
}

#[test]
fn constant_name_apply_to_access() {
    let source = "public class A {
    public static final int publicValue = 1;
    protected static final int protectedValue = 2;
    static final int packageValue = 3;
    private static final int privateValue = 4;
}

interface B {
    int interfaceValue = 5;
}

@interface C {
    int annotationValue = 6;
}
";
    let d = Dir::new("constant-apply-to", &[("jtk.toml", "[lint]\nselect = [\"N004\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "3", "4", "5", "9", "13"], "{out}");

    let config = "[lint]\nselect = [\"N004\"]\n\n[lint.options]\nN004 = { apply-to-public = false }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3", "4", "5"], "{out}");

    let config = "[lint]\nselect = [\"N004\"]\n\n[lint.options]\nN004 = { apply-to-protected = false, apply-to-package-private = false }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2", "5", "9", "13"], "{out}");
}

#[test]
fn constant_name_apply_to_declaration_kinds() {
    let source = "interface A {
    class B {
        static final int nestedValue = 1;
    }
    enum C {
        ;
        private static final int enumValue = 2, otherEnumValue = 3;
    }
}

record D(int a) {
    static final int recordValue = 4;
    private static final long serialVersionUID = 1L;
    Object o = new Object() {
        static final int anonymousValue = 5;
    };
}
";
    let d = Dir::new("constant-kinds", &[("jtk.toml", "[lint]\nselect = [\"N004\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3", "7", "7", "12", "15"], "{out}");

    let config = "[lint]\nselect = [\"N004\"]\n\n[lint.options]\nN004 = { apply-to-package-private = false }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["7", "7"], "{out}");

    let config = "[lint]\nselect = [\"N004\"]\n\n[lint.options]\nN004 = { apply-to-private = false }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3", "12", "15"], "{out}");
}

/// The configuration of the owner's comment on GitHub issue #23.
#[test]
fn forbidden_name_options() {
    let source = "class UserManager {
    private String getName() { return null; }
    public String getAll() { return null; }
}
";
    let config = r#"[lint]
select = ["X005"]

[lint.options]
X005 = { forbidden = [
  { pattern = "^get[A-Z]", visibility = ["private"], message = "private methods name the result, not the access" },
  { kind = "type", pattern = "(Impl|Manager|Creator|Dto)$" },
] }
"#;
    let d = Dir::new("forbidden-name", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(
        out.contains(":1:7: X005 Type name 'UserManager' matches the forbidden pattern '(Impl|Manager|Creator|Dto)$'"),
        "{out}"
    );
    assert!(
        out.contains(":2:20: X005 Method name 'getName' is forbidden: private methods name the result, not the access"),
        "{out}"
    );
    assert!(!out.contains("getAll"), "{out}");
}

#[test]
fn forbidden_name_option_errors() {
    let d = Dir::new("forbidden-name-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("forbidden = [{ pattern = \"find(\" }]", "invalid pattern `find(`"),
        ("forbidden = [{ kind = \"variable\", pattern = \"x\" }]", "unknown variant `variable`"),
        ("forbidden = [{ pattern = \"x\", visibility = [\"package\"] }]", "unknown variant `package`"),
        ("forbidden = [{ pattern = \"x\", fix = \"get\" }]", "unknown field `fix`"),
        ("ignore-overrides = false", "unknown field `ignore-overrides`"),
    ] {
        let config = format!("[lint]\nselect = [\"X005\"]\n\n[lint.options]\nX005 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn import_control() {
    let source = "package com.example.publicapi;\n\nimport com.example.internal.api.Store;\n\nclass A {}\n";
    let config = r#"[lint]
select = ["X011"]

[lint.options]
X011 = { rules = [
  { from = "com.example.publicapi..", forbid = ["com.example..api.."], because = "the public API must not use internals" },
] }
"#;
    let d = Dir::new("import-control", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(
        out.contains(
            ":3:8: X011 Forbidden dependency 'com.example.publicapi..' -> 'com.example.internal.api' \
             (matches 'com.example..api..'): the public API must not use internals"
        ),
        "{out}"
    );
}

#[test]
fn import_control_option_errors() {
    let d = Dir::new("import-control-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ from = \"app..\" }]", "the rule from `app..` needs `forbid` or `allow-only`"),
        ("rules = [{ forbid = [\"lib\"] }]", "missing field `from`"),
        ("rules = [{ from = \"app\", forbid = [\"lib...x\"] }]", "invalid package pattern `lib...x`: `...`"),
        ("rules = [{ from = \"app.\", forbid = [\"lib\"] }]", "invalid package pattern `app.`: empty segment"),
        ("rules = [{ from = \"app\", forbid = [\"[a|b]\"] }]", "invalid package pattern `[a|b]`: unexpected `[`"),
        ("rules = [{ from = \"app\", allow-only = [\"lib\"], within = \"a b\" }]", "invalid package pattern `a b`"),
        ("rules = [{ from = \"app\", forbid = [\"lib\"], message = \"m\" }]", "unknown field `message`"),
        ("rules = [{ from = \"app\", allow-only = [\"lib\"], within = [] }]", "empty `within`"),
    ] {
        let config = format!("[lint]\nselect = [\"X011\"]\n\n[lint.options]\nX011 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{options}: {err}");
    }
}

#[test]
fn same_return_value_ignore_annotated() {
    let source = r#"import com.fasterxml.jackson.annotation.JsonValue;
import other.Generated;

class A {
    @JsonValue private String value() { return "a"; }
    @Generated private String generated() { return "a"; }
    private String plain() { return "a"; }
}
"#;
    let config = "[lint]\nselect = [\"A065\"]\n\n[lint.options]\nA065 = { ignore-annotated = [\"com.fasterxml.jackson.annotation.JsonValue\", \"javax.annotation.processing.Generated\"] }\n";
    let d = Dir::new("same-return-value", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["6", "7"], "{out}");
}

#[test]
fn unnecessary_test_prefix_prefixes() {
    let source = r#"import org.junit.jupiter.api.Test;

class CartTest {
    @Test void testSum() {}
    @Test void shouldSumItems() {}
    @Test void should_skip_empty() {}
    @Test void shoulder() {}
    @Test void whenEmpty() {}
}
"#;
    let d = Dir::new("test-method-prefix", &[("jtk.toml", "[lint]\nselect = [\"T007\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4"], "{out}");

    let config = "[lint]\nselect = [\"T007\"]\n\n[lint.options]\nT007 = { prefixes = [\"test\", \"should\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4", "5", "6"], "{out}");
    let messages: Vec<&str> = out.lines().map(|line| line.split_once(" T007 ").unwrap().1).collect();
    assert_eq!(
        messages,
        [
            "Test method name starts with the unnecessary prefix `test`",
            "Test method name starts with the unnecessary prefix `should`",
            "Test method name starts with the unnecessary prefix `should`",
        ]
    );

    jtk(&d, &["lint", "--fix", "--unsafe-fixes", &d.path("A.java")]);
    let fixed = std::fs::read_to_string(d.path("A.java")).unwrap();
    let expected = r#"import org.junit.jupiter.api.Test;

class CartTest {
    @Test void sum() {}
    @Test void sumItems() {}
    @Test void skip_empty() {}
    @Test void shoulder() {}
    @Test void whenEmpty() {}
}
"#;
    assert_eq!(fixed, expected);

    std::fs::write(d.path("jtk.toml"), "[lint.options.T007]\nprefix = [\"should\"]\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `prefix`, expected `prefixes`"), "{err}");
}

#[test]
fn path_segment_name_options() {
    let source = "@jakarta.ws.rs.Path(\"/service-items/serviceItems\")\nclass A {}\n";
    let config = "[lint]\nselect = [\"R003\"]\n\n[lint.options]\nR003 = { pattern = \"[a-z][a-zA-Z0-9]*\" }\n";
    let d = Dir::new("path-segment-name", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(
        out.contains(":1:23: R003 Path segment 'service-items' does not match the pattern '[a-z][a-zA-Z0-9]*'"),
        "{out}"
    );
    assert_eq!(out.matches("R003").count(), 1, "{out}");

    let external = "@com.example.External\n@jakarta.ws.rs.Path(\"/serviceItems\")\nclass B {}\n";
    std::fs::write(d.path("B.java"), external).unwrap();
    let config =
        "[lint]\nselect = [\"R003\"]\n\n[lint.options]\nR003 = { ignore-annotated = [\"com.example.External\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, out, err) = jtk(&d, &["lint", &d.path("B.java")]);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("R003"), "{out}");

    for (options, error) in [
        ("pattern = \"[a-z\"", "invalid pattern `[a-z`"),
        ("ignore-annotated-types = []", "unknown field `ignore-annotated-types`"),
    ] {
        let config = format!("[lint]\nselect = [\"R003\"]\n\n[lint.options]\nR003 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();
        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn query_param_name_options() {
    let source = "@com.example.External\nclass A {\n    Object list(@org.jboss.resteasy.reactive.RestQuery(\"page_size\") int size) { return null; }\n}\n";
    let d = Dir::new("query-param-name", &[("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(!out.contains("R002"), "not in the default set: {out}");

    let config = "[lint]\nselect = [\"R002\"]\n\n[lint.options]\nR002 = { ignore-annotated = [] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(
        out.contains(":3:56: R002 Query parameter name 'page_size' does not match the pattern '[a-z][a-zA-Z0-9]*'"),
        "{out}"
    );
    let config =
        "[lint]\nselect = [\"R002\"]\n\n[lint.options]\nR002 = { ignore-annotated = [\"com.example.External\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, out, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("R002"), "{out}");

    for (options, error) in [
        ("pattern = \"[a-z\"", "invalid pattern `[a-z`"),
        ("ignore-annotated-types = []", "unknown field `ignore-annotated-types`"),
    ] {
        let config = format!("[lint]\nselect = [\"R002\"]\n\n[lint.options]\nR002 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();
        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

/// A class with a violation of M011 (parameter not final) and one of M062 (final parameter).
const FINAL_PARAMETERS: &str = "class A {\n    void f(int a) {}\n    void g(final int b) {}\n}\n";

/// The rule codes in the output of `jtk lint`.

#[test]
fn jax_rs_param_annotation_options() {
    let quarkus = "import org.jboss.resteasy.reactive.RestPath;\nclass A {\n    Object get(@jakarta.ws.rs.QueryParam(\"q\") String q) { return null; }\n}\n";
    let plain = "class B {\n    Object get(@jakarta.ws.rs.QueryParam(\"q\") String q) { return null; }\n}\n";
    let d = Dir::new("jax-rs-param-annotation", &[("A.java", quarkus), ("B.java", plain)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(out.contains(":3:16: R004 Use @RestQuery instead of @QueryParam"), "in the default set: {out}");
    let (_, out, _) = jtk(&d, &["lint", &d.path("B.java")]);
    assert!(!out.contains("R004"), "only in files that use Quarkus REST: {out}");

    std::fs::write(d.path("jtk.toml"), "[lint.options]\nR004 = { quarkus-rest = true }\n").unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("B.java")]);
    assert!(out.contains(":2:16: R004 Use @RestQuery instead of @QueryParam"), "{out}");

    std::fs::write(d.path("jtk.toml"), "[lint.options]\nR004 = { quarkus = true }\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("B.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `quarkus`"), "{err}");
}

#[test]
fn implicitly_nullable_options() {
    let source = "package com.acme.api;\n\nrecord A(String name) {}\n";
    let d = Dir::new("implicitly-nullable", &[("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(!out.contains("R005"), "not in the default set: {out}");

    let config = "[lint]\nselect = [\"R005\"]\n\n[lint.options]\nR005 = { record-packages = [\"**.api\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(out.contains(":3:17: R005 Record component 'name' may be null"), "{out}");

    for (options, error) in [
        ("record-packages = [\"com.{acme\"]", "unclosed alternate group"),
        ("packages = []", "unknown field `packages`"),
    ] {
        let config = format!("[lint]\nselect = [\"R005\"]\n\n[lint.options]\nR005 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();
        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn entity_constructor_visibility_options() {
    let source = "@jakarta.persistence.Entity\npublic class A {\n    protected A() {}\n    public A(int i) {}\n}\n";
    let config = "[lint]\nselect = [\"J002\"]\n\n[lint.options]\nJ002 = { no-arg-visibility = \"private\", forbid-public = true }\n";
    let d = Dir::new("entity-constructor-visibility", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(out.contains(":3:15: J002 No-arg constructor of entity 'A' is protected"), "{out}");
    assert!(out.contains(":4:12: J002 Public constructor of entity 'A'"), "{out}");

    let config = "[lint]\nselect = [\"J002\"]\n\n[lint.options]\nJ002 = { no-arg-visibility = \"package\" }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown variant `package`"), "{err}");
}

fn codes(out: &str) -> Vec<&str> {
    out.lines().filter_map(|l| l.split(": ").nth(1)?.split(' ').next()).collect()
}

#[test]
fn opposite_rules_named_explicitly_are_an_error() {
    let d = Dir::new("opposites-explicit", &[("A.java", FINAL_PARAMETERS)]);
    let error = "rules M011 and M062 contradict each other: select only one of them\n";
    // A usage error on the command line, followed by the usage.
    let (code, _, err) = jtk(&d, &["lint", "--select", "M011,M062", &d.path("A.java")]);
    assert_eq!((code, err.lines().next()), (2, error.lines().next()), "{err}");
    let (code, _, err) = jtk(&d, &["lint", "--select", "M062", "--extend-select", "M011", &d.path("A.java")]);
    assert_eq!((code, err.lines().next()), (2, error.lines().next()), "{err}");

    std::fs::write(d.path("jtk.toml"), "[lint]\nselect = [\"M011\"]\nextend-select = [\"M062\"]\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!((code, err), (2, format!("{}: {error}", d.path("jtk.toml"))));

    // One named in the configuration, the other on the command line.
    std::fs::write(d.path("jtk.toml"), "[lint]\nextend-select = [\"M011\"]\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", "--extend-select", "M062", &d.path("A.java")]);
    assert_eq!((code, err.as_str()), (2, error));
    // `--select` replaces the configured `select`, so that only M062 is named.
    std::fs::write(d.path("jtk.toml"), "[lint]\nselect = [\"M011\"]\n").unwrap();
    let (_, out, err) = jtk(&d, &["lint", "--select", "M062", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M062"], "{err}");
    for (pair, error) in [
        ("M015,M063", "rules M015 and M063"),
        ("M064,M012", "rules M012 and M064"),
        ("M016,M014", "rules M014 and M016"),
    ] {
        let (code, _, err) = jtk(&d, &["lint", "--select", pair, &d.path("A.java")]);
        assert!(code == 2 && err.starts_with(error), "{err}");
    }
    // An ignored rule is no conflict.
    let (_, out, err) = jtk(&d, &["lint", "--select", "M011,M062", "--ignore", "M011", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M062"], "{err}");
}

#[test]
fn explicitly_named_rule_wins_over_its_opposite_from_a_prefix() {
    let d = Dir::new("opposites-prefix", &[("A.java", FINAL_PARAMETERS)]);
    let (_, out, _) = jtk(&d, &["lint", "--select", "M01,M06", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M011"], "neither named: the established rule");
    let (_, out, _) = jtk(&d, &["lint", "--select", "ALL", &d.path("A.java")]);
    assert!(out.contains("M011") && !out.contains("M062"), "{out}");
    let (_, out, _) = jtk(&d, &["lint", "--select", "M", "--extend-select", "M062", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M062"]);
    let (_, out, _) = jtk(&d, &["lint", "--select", "M062", "--extend-select", "M", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M062"]);
    let (_, out, _) = jtk(&d, &["lint", "--select", "M06", "--extend-select", "M011", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M011"]);
}

#[test]
fn public_test_classes_are_kept_if_used_in_other_files() {
    let invoice_test = "import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;

public class InvoiceTest {
    @Test public void sums() {}

    @Nested
    protected class WhenEmpty {
        @Test void isZero() {}
    }
}
";
    let base_test = "import org.junit.jupiter.api.Test;

public class BaseTest {
    @Test public void base() {}
}
";
    let sub_test = "package other;

import org.junit.jupiter.api.Test;

public class SubTest extends BaseTest {
    @Test void sub() {}
}
";
    let files = [
        ("jtk.toml", "[lint]\nselect = [\"T006\"]\n"),
        ("src/test/java/InvoiceTest.java", invoice_test),
        ("src/test/java/BaseTest.java", base_test),
        ("src/test/java/other/SubTest.java", sub_test),
    ];
    let d = Dir::new("public-tests", &files);
    // The subclass in another file keeps `BaseTest` and its members as they are.
    let expected = "src/test/java/InvoiceTest.java:4:1: T006 Test class `InvoiceTest` is unnecessarily public
src/test/java/InvoiceTest.java:5:11: T006 Test method `sums` is unnecessarily public
src/test/java/InvoiceTest.java:8:5: T006 Test class `WhenEmpty` is unnecessarily protected
";
    let (code, out, _) =
        jtk(&d, &["lint", &d.path("src/test/java/InvoiceTest.java"), &d.path("src/test/java/BaseTest.java")]);
    assert_eq!((code, out.as_str()), (1, expected));
    let (_, out, _) = jtk(&d, &["lint", &d.path("")]);
    assert_eq!(
        out,
        format!("{expected}src/test/java/other/SubTest.java:5:1: T006 Test class `SubTest` is unnecessarily public\n")
    );
    jtk(&d, &["lint", "--fix", &d.path("src/test/java/InvoiceTest.java")]);
    let fixed = std::fs::read_to_string(d.path("src/test/java/InvoiceTest.java")).unwrap();
    assert!(fixed.contains("\nclass InvoiceTest {\n    @Test void sums() {}"), "{fixed}");
    assert!(fixed.contains("\n    class WhenEmpty {"), "{fixed}");
}

#[test]
fn public_test_classes_are_kept_if_a_class_of_the_same_name_extends_them() {
    let base = "package base;

import org.junit.jupiter.api.Test;

public class InvoiceTest {
    @Test public void sums() {}
}
";
    let sub = "package sub;

import org.junit.jupiter.api.Test;

class InvoiceTest extends base.InvoiceTest {
    @Test void more() {}
}
";
    let files = [
        ("jtk.toml", "[lint]\nselect = [\"T006\"]\n"),
        ("src/test/java/base/InvoiceTest.java", base),
        ("src/test/java/sub/InvoiceTest.java", sub),
    ];
    let d = Dir::new("public-tests-same-name", &files);
    let (code, out, _) = jtk(&d, &["lint", &d.path("")]);
    assert_eq!((code, out.as_str()), (0, ""));
}

#[test]
fn parameterized_test_name_options() {
    let source = r#"import org.junit.jupiter.params.ParameterizedTest;

class DueDateTest {
    @ParameterizedTest void one(String invoice) {}
    @ParameterizedTest void two(String invoice, int days) {}
}
"#;
    let d = Dir::new("parameterized-test-name", &[("jtk.toml", "[lint]\nselect = [\"T068\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4", "5"], "{out}");

    let config = "[lint]\nselect = [\"T068\"]\n\n[lint.options]\nT068 = { allow-default-for-single-argument = true }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["5"], "{out}");

    std::fs::write(d.path("jtk.toml"), "[lint.options.T068]\nallow-default = true\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `allow-default`"), "{err}");
}

#[test]
fn required_and_unnecessary_permits_are_opposites() {
    let source = "sealed interface Shape permits Circle {}\n\nfinal class Circle implements Shape {}\n";
    let d = Dir::new("opposites-permits", &[("A.java", source)]);
    // M016 would remove the clause that M014 asks for, so `ALL` keeps M014 only.
    let (_, out, err) = jtk(&d, &["lint", "--java", "17", "--select", "ALL", &d.path("A.java")]);
    assert!(!codes(&out).contains(&"M016"), "{out}{err}");
    let (_, out, err) =
        jtk(&d, &["lint", "--java", "17", "--select", "M", "--extend-select", "M016", &d.path("A.java")]);
    assert_eq!(codes(&out), ["M016"], "{err}");
}

/// The configuration of GitHub issue #22, with a file where the call is allowed.
#[test]
fn restricted_call_options() {
    let source = "import java.time.Clock;\n\nclass A {\n    Clock clock = Clock.systemUTC();\n    long t = System.currentTimeMillis();\n}\n";
    let config = r#"[lint]
select = ["X001"]

[lint.options]
X001 = { calls = [
  { name = "java.time.Clock.system*", allowed-in = ["**/time/TimeSource.java"], message = "read the time through TimeSource" },
  { name = "java.lang.System.currentTimeMillis" },
] }
"#;
    let d = Dir::new("restricted-call", &[("jtk.toml", config), ("A.java", source), ("time/TimeSource.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java"), &d.path("time/TimeSource.java")]);

    assert!(
        out.contains(
            "A.java:4:19: X001 Call of 'java.time.Clock.systemUTC' is restricted: read the time through TimeSource"
        ),
        "{out}"
    );
    assert!(out.contains("A.java:5:14: X001 Call of 'java.lang.System.currentTimeMillis' is restricted"), "{out}");
    assert!(out.contains("TimeSource.java:5:14: X001"), "{out}");
    assert!(!out.contains("TimeSource.java:4"), "{out}");
}

#[test]
fn restricted_call_option_errors() {
    let d = Dir::new("restricted-call-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("calls = [{ name = \"currentTimeMillis\" }]", "invalid call `currentTimeMillis`"),
        ("calls = [{ name = \"java.lang.System.currentTimeMillis()\" }]", "invalid call"),
        ("calls = [{ name = \"new \" }]", "invalid call `new `"),
        ("calls = [{ name = \"a.B.c\", allowed-in = [\"a/{b\"] }]", "unclosed alternate group"),
        ("calls = [{ name = \"a.B.c\", allowed = [\"x\"] }]", "unknown field `allowed`"),
        ("calls = [{ allowed-in = [\"x\"] }]", "missing field `name`"),
        ("methods = []", "unknown field `methods`"),
    ] {
        let config = format!("[lint]\nselect = [\"X001\"]\n\n[lint.options]\nX001 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn annotated_type_name_options() {
    let source = "import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;

@RegisterRestClient
interface GreetingService {}
";
    let config = r#"[lint]
select = ["X006"]

[lint.options]
X006 = { rules = [
  { annotation = "RegisterRestClient", name = ".*Client" },
  { annotation = "ConfigMapping", name = ".*Config" },
] }
"#;
    let d = Dir::new("annotated-type-name", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(
        out.contains(
            ":4:11: X006 Type 'GreetingService' is annotated with @RegisterRestClient but does not match the name pattern '.*Client'"
        ),
        "{out}"
    );
}

#[test]
fn annotated_type_name_option_errors() {
    let d = Dir::new("annotated-type-name-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ annotation = \"A\", name = \"(\" }]", "invalid pattern `(`"),
        ("rules = [{ name = \".*Client\" }]", "missing field `annotation`"),
        ("rules = [{ annotation = \"A\" }]", "missing field `name`"),
        ("rules = [{ annotation = \"A\", name = \"x\", pattern = \"y\" }]", "unknown field `pattern`"),
        ("annotations = []", "unknown field `annotations`"),
        ("rules = [{ annotation = \"\", name = \"x\" }]", "invalid annotation name ``"),
        ("rules = [{ annotation = \"@Path\", name = \"x\" }]", "invalid annotation name `@Path`"),
        ("rules = [{ annotation = \"a..B\", name = \"x\" }]", "invalid annotation name `a..B`"),
    ] {
        let config = format!("[lint]\nselect = [\"X006\"]\n\n[lint.options]\nX006 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn annotation_constraint_options() {
    let source = "class Jobs {
    @ClusterWide @Scheduled(every = \"1s\") void a() {}
}
";
    let config = r#"[lint]
select = ["X007"]

[lint.options]
X007 = { rules = [
  { annotation = "Scheduled", requires-one-of = ["ClusterWide", "NodeLocal"] },
  { annotation = "NodeLocal", forbids = ["ClusterWide"] },
  { annotation = "Scheduled", when = "ClusterWide", requires-attributes = ["cron", "executionMaxDelay"], forbids-attributes = ["every"] },
  { annotation = "OneToMany", forbids-attribute-values = { orphanRemoval = "true" } },
] }
"#;
    let d = Dir::new("annotation-constraint", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(out.contains(":2:18: X007 @Scheduled with @ClusterWide requires the attribute 'cron'"), "{out}");
    assert!(out.contains(":2:18: X007 @Scheduled with @ClusterWide forbids the attribute 'every'"), "{out}");
    assert!(!out.contains("requires one of"), "{out}");
}

#[test]
fn annotation_constraint_option_errors() {
    let d = Dir::new("annotation-constraint-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ annotation = \"Scheduled\" }]", "the rule for `Scheduled` needs a constraint"),
        ("rules = [{ annotation = \"Scheduled\", when = \"ClusterWide\", message = \"m\" }]", "needs a constraint"),
        ("rules = [{ requires = [\"A\"] }]", "missing field `annotation`"),
        ("rules = [{ annotation = \"A\", require = [\"B\"] }]", "unknown field `require`"),
        ("rules = [{ annotation = \"A\", forbids-attribute-values = { x = [1] } }]", "forbids-attribute-values"),
        ("rules = [{ annotation = \"A\", forbids-attribute-values = { x = 1.0 } }]", "forbids-attribute-values"),
    ] {
        let config = format!("[lint]\nselect = [\"X007\"]\n\n[lint.options]\nX007 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{options}: {err}");
    }
}

#[test]
fn annotation_visibility_options() {
    let source =
        "class A {\n    @VisibleForInterception public void a() {}\n    @VisibleForInterception void b() {}\n}\n";
    let config = r#"[lint]
select = ["X008"]

[lint.options]
X008 = { rules = [
  { annotation = "VisibleForInterception", visibility = "package-private" },
] }
"#;
    let d = Dir::new("annotation-visibility", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(
        out.contains(
            ":2:41: X008 Method 'a' is annotated with @VisibleForInterception and must be package-private, not public"
        ),
        "{out}"
    );
    assert!(!out.contains("'b'"), "{out}");
}

#[test]
fn annotation_visibility_option_errors() {
    let d = Dir::new("annotation-visibility-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ annotation = \"A\", visibility = \"package\" }]", "unknown visibility `package`"),
        ("rules = [{ annotation = \"A\", visibility = [\"public\", \"internal\"] }]", "unknown visibility `internal`"),
        ("rules = [{ annotation = \"A\", visibility = [] }]", "`visibility` must name at least one visibility"),
        ("rules = [{ annotation = \"A\" }]", "missing field `visibility`"),
        ("rules = [{ visibility = \"public\" }]", "missing field `annotation`"),
        ("rules = [{ annotation = \"A\", visibility = \"public\", fix = true }]", "unknown field `fix`"),
    ] {
        let config = format!("[lint]\nselect = [\"X008\"]\n\n[lint.options]\nX008 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{options}: {err}");
    }
}

#[test]
fn required_supertype_reads_the_project() {
    let config = r#"[lint]
select = ["X009"]

[lint.options]
X009 = { rules = [
  { annotation = "QuarkusTest", extends = "com.example.testing.BaseIntegrationTest", message = "it manages the transactions" },
] }
"#;
    let base = "package com.example.testing;\n\npublic abstract class BaseIntegrationTest {}\n";
    let orders_base = "package com.example.orders;\n\nimport com.example.testing.BaseIntegrationTest;\n\nabstract class OrdersTestBase extends BaseIntegrationTest {}\n";
    let fixtures = "package com.example.util;\n\npublic class Fixtures {}\n";
    let source = "package com.example.orders;

import com.example.util.Fixtures;
import io.quarkus.test.junit.QuarkusTest;

@QuarkusTest
class OrderTest extends OrdersTestBase {}

@QuarkusTest
class FixtureTest extends Fixtures {}
";
    let d = Dir::new(
        "required-supertype",
        &[
            ("jtk.toml", config),
            ("src/test/java/com/example/testing/BaseIntegrationTest.java", base),
            ("src/test/java/com/example/orders/OrdersTestBase.java", orders_base),
            ("src/test/java/com/example/util/Fixtures.java", fixtures),
            ("src/test/java/com/example/orders/OrderTest.java", source),
        ],
    );

    let (_, out, _) = jtk(&d, &["lint", &d.path("src/test/java/com/example/orders/OrderTest.java")]);

    assert!(
        out.ends_with(
            ":10:7: X009 Type 'FixtureTest' annotated with @QuarkusTest must extend \
             com.example.testing.BaseIntegrationTest: it manages the transactions\n"
        ),
        "{out}"
    );
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn required_supertype_option_errors() {
    let d = Dir::new("required-supertype-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ annotation = \"@QuarkusTest\", extends = \"a.B\" }]", "`@QuarkusTest` is not a type name"),
        ("rules = [{ annotation = \"QuarkusTest\", extends = \"a.B<C>\" }]", "`a.B<C>` is not a type name"),
        ("rules = [{ annotation = \"QuarkusTest\", extends = \"\" }]", "`` is not a type name"),
        (
            "rules = [{ annotation = \"QuarkusTest\", extends = \"BaseTest\" }]",
            "`BaseTest` is not a qualified type name",
        ),
        ("rules = [{ annotation = \"QuarkusTest\" }]", "missing field `extends`"),
        ("rules = [{ annotation = \"A\", extends = \"a.B\", except = [] }]", "unknown field `except`"),
    ] {
        let config = format!("[lint]\nselect = [\"X009\"]\n\n[lint.options]\nX009 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn package_type_constraint_options() {
    let source = "package com.acme.api;\n\npublic class OrderService {}\n";
    let config = r#"[lint]
select = ["X010"]

[lint.options]
X010 = { rules = [
  { packages = "**.api", kind = "record", visibility = "public",
    except-extends = ["AttributeConverter"], except-annotated = ["Path", "ApplicationScoped"] },
] }
"#;
    let d = Dir::new("package-type-constraint", &[("jtk.toml", config), ("A.java", source)]);

    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);

    assert!(
        out.contains(
            ":3:14: X010 Type 'OrderService' in package 'com.acme.api' must be a public record (rule for '**.api'), \
             not a public class"
        ),
        "{out}"
    );
}

#[test]
fn package_type_constraint_option_errors() {
    let d = Dir::new("package-type-constraint-errors", &[("A.java", "class A {}\n")]);
    for (options, error) in [
        ("rules = [{ packages = \"**.api\" }]", "needs `kind` or `visibility`"),
        ("rules = [{ packages = \"**.api\", kind = \"dto\" }]", "unknown variant `dto`"),
        ("rules = [{ packages = \"**.api\", visibility = [\"package\"] }]", "unknown variant `package`"),
        ("rules = [{ packages = \"**.[api\", kind = \"record\" }]", "**/[api"),
        ("rules = [{ kind = \"record\" }]", "missing field `packages`"),
        ("rules = [{ packages = \"**.api\", kind = \"record\", except = [] }]", "unknown field `except`"),
    ] {
        let config = format!("[lint]\nselect = [\"X010\"]\n\n[lint.options]\nX010 = {{ {options} }}\n");
        std::fs::write(d.path("jtk.toml"), config).unwrap();

        let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);

        assert_eq!(code, 2, "{options}");
        assert!(err.contains(error), "{options}: {err}");
    }
}

#[test]
fn legacy_date_time_ignore_annotated() {
    let source = r#"import jakarta.persistence.Entity;
import jakarta.persistence.Temporal;
import java.util.Date;

@Entity
class Order {
    Date created;
}

class Dto {
    @Temporal Date created;
}
"#;
    let config = "[lint]\nselect = [\"M049\"]\n\n[lint.options]\nM049 = { ignore-annotated = [\"jakarta.persistence.Entity\"] }\n";
    let d = Dir::new("legacy-date-time", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["11"], "{out}");
}

#[test]
fn primitive_time_value_suffixes() {
    let source = "class A {\n    long timeoutMs;\n    long delayMinutes;\n}\n";
    let config = "[lint]\nselect = [\"A056\"]\n\n[lint.options]\nA056 = { suffixes = [\"Minutes\"] }\n";
    let d = Dir::new("primitive-time-value", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3"], "{out}");
}

#[test]
fn if_chain_to_switch_options() {
    let source = r#"class A {
    void f(String s) {
        if ("a".equals(s)) g(1);
        else if ("b".equals(s)) g(2);
    }
}
"#;
    let d = Dir::new("if-chain-to-switch", &[("jtk.toml", "[lint]\nselect = [\"M021\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert!(line_numbers(&out).is_empty(), "{out}");

    let config = "[lint]\nselect = [\"M021\"]\n\n[lint.options]\nM021 = { min-branches = 2 }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["3"], "{out}");

    std::fs::write(d.path("jtk.toml"), "[lint.options.M021]\nmin = 2\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `min`"), "{err}");
}

#[test]
fn class_can_be_record_ignore_annotated() {
    let source = r#"@javax.persistence.Embeddable
final class A {
    private final int x;
    A(int x) { this.x = x; }
    int x() { return x; }
}

@com.acme.Value
final class B {
    private final int x;
    B(int x) { this.x = x; }
    int x() { return x; }
}
"#;
    let d = Dir::new("class-can-be-record", &[("jtk.toml", "[lint]\nselect = [\"M019\"]\n"), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["9"], "{out}");

    let config = "[lint]\nselect = [\"M019\"]\n\n[lint.options]\nM019 = { ignore-annotated = [\"com.acme.Value\"] }\n";
    std::fs::write(d.path("jtk.toml"), config).unwrap();
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["2"], "{out}");
}

#[test]
fn non_final_static_field_options() {
    let config = "[lint]\nselect = [\"A048\"]\n\n[lint.options.A048]\nignore-annotated = [\"com.acme.Managed\"]\n";
    let source = r#"import jakarta.inject.Inject;

class A {
    @Inject static Object injected;
    @com.acme.Managed static Object managed;
    static int counter;
}
"#;
    let d = Dir::new("non-final-static-field", &[("jtk.toml", config), ("A.java", source)]);
    let (_, out, _) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(line_numbers(&out), ["4", "6"], "{out}");

    std::fs::write(d.path("jtk.toml"), format!("{config}unknown = 1\n")).unwrap();
    let (code, _, err) = jtk(&d, &["lint", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `unknown`"), "{err}");
}
