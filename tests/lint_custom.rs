//! Rules of group X (user-defined).

mod common;
use common::violations_with_options;

/// The example of GitHub issue #23.
#[test]
fn forbidden_name_methods() {
    let options =
        r#"X005 = { forbidden = [{ pattern = "^find([A-Z]\\w*)?ById$", message = "use get…() for lookups by id" }] }"#;
    let source = "class A {
    User findUserById(long id) { return null; }
    User findById(long id) { return null; }
    User getUserById(long id) { return null; }
    List<User> findUsersByName(String name) { return null; }
    User findUserByIdOrNull(long id) { return null; }
}
";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        [
            "2:10 X005 Method name 'findUserById' is forbidden: use get…() for lookups by id",
            "3:10 X005 Method name 'findById' is forbidden: use get…() for lookups by id",
        ]
    );
}

#[test]
fn forbidden_name_skips_overrides_constructors_and_ignored_annotations() {
    let options = r#"X005 = { forbidden = [{ pattern = "find.*", message = "m" }], ignore-annotated = ["jakarta.ws.rs.GET", "jakarta.ws.rs.POST"] }"#;
    let source = "import jakarta.ws.rs.GET;
import other.POST;

class find {
    find() {}
    @Override public User findOne() { return null; }
    @java.lang.Override public User findTwo() { return null; }
    @GET User findThree() { return null; }
    @jakarta.ws.rs.GET User findFour() { return null; }
    @POST User findFive() { return null; }
    interface I { User findSix(); }
    Runnable r = new Runnable() { public void findSeven() {} };
    @interface A { String findEight(); }
    record R(long findNine) { R { } public long findNine() { return findNine; } }
}
";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        [
            "10:16 X005 Method name 'findFive' is forbidden: m",
            "11:24 X005 Method name 'findSix' is forbidden: m",
            "12:47 X005 Method name 'findSeven' is forbidden: m",
            "13:27 X005 Method name 'findEight' is forbidden: m",
            "14:49 X005 Method name 'findNine' is forbidden: m"
        ]
    );
}

/// Patterns are searched for in the name, anchored only where they say so; the first matching entry gives the message.
#[test]
fn forbidden_name_searches_patterns_first_match() {
    let options = r#"X005 = { forbidden = [
    { pattern = "^get[A-Z]", message = "first" },
    { pattern = "All", message = "second" },
] }"#;
    let source = "class A {\n    void getAll() {}\n    void findAll() {}\n    void forget() {}\n    void get() {}\n}\n";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        ["2:10 X005 Method name 'getAll' is forbidden: first", "3:10 X005 Method name 'findAll' is forbidden: second"]
    );
}

#[test]
fn forbidden_name_without_options() {
    let source = "class AImpl {\n    int mCount;\n    User findUserById(long id) { return null; }\n}\n";

    let violations = violations_with_options("X005", "", source);

    assert_eq!(violations, Vec::<String>::new());
}

/// Entries of kind `type` check classes, interfaces, enums, records and annotation types, local ones too; without a
/// `message`, the message names the pattern.
#[test]
fn forbidden_name_types() {
    let options = r#"X005 = { forbidden = [
    { kind = "type", pattern = "(Impl|Manager)$" },
    { kind = "type", pattern = "^Dto", visibility = ["public"], message = "name the content" },
] }"#;
    let source = "public class UserManager {
    interface ServiceImpl {}
    enum StateManager { ON }
    record DtoUser() {}
    public @interface DtoMarker {}
    void managerImpl() { class LocalImpl {} }
}
";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        [
            "1:14 X005 Type name 'UserManager' matches the forbidden pattern '(Impl|Manager)$'",
            "2:15 X005 Type name 'ServiceImpl' matches the forbidden pattern '(Impl|Manager)$'",
            "3:10 X005 Type name 'StateManager' matches the forbidden pattern '(Impl|Manager)$'",
            "5:23 X005 Type name 'DtoMarker' is forbidden: name the content",
            "6:32 X005 Type name 'LocalImpl' matches the forbidden pattern '(Impl|Manager)$'"
        ]
    );
}

/// Entries of kind `field` check fields, also of interfaces and anonymous classes, but not enum constants, record
/// components or local variables; `ignore-annotated` applies to every kind.
#[test]
fn forbidden_name_fields() {
    let options = r#"X005 = { forbidden = [{ kind = "field", pattern = "^m[A-Z]", message = "no prefixes" }], ignore-annotated = ["jakarta.inject.Inject"] }"#;
    let source = "import jakarta.inject.Inject;

class A {
    private int mCount, other, mTotal;
    @Inject Object mService;
    interface I { int mMax = 1; }
    enum E { mOne }
    record R(int mValue) {}
    void mRun() { int mLocal = 0; Object o = new Object() { int mInner; }; }
}
";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        [
            "4:17 X005 Field name 'mCount' is forbidden: no prefixes",
            "4:32 X005 Field name 'mTotal' is forbidden: no prefixes",
            "6:23 X005 Field name 'mMax' is forbidden: no prefixes",
            "9:65 X005 Field name 'mInner' is forbidden: no prefixes"
        ]
    );
}

/// Members of interfaces and annotation types are public, members of local and anonymous classes count by their
/// modifiers.
#[test]
fn forbidden_name_visibility() {
    let options = r#"X005 = { forbidden = [{ pattern = "^get[A-Z]", visibility = ["private", "package-private"], message = "m" }] }"#;
    let source = "class A {
    private int getOne() { return 1; }
    int getTwo() { return 2; }
    protected int getThree() { return 3; }
    public int getFour() { return 4; }
    interface I { int getFive(); private int getSix() { return 6; } }
    void run() {
        Object o = new Object() { public int getSeven() { return 7; } int getEight() { return 8; } };
    }
}
";

    let violations = violations_with_options("X005", options, source);

    assert_eq!(
        violations,
        [
            "2:17 X005 Method name 'getOne' is forbidden: m",
            "3:9 X005 Method name 'getTwo' is forbidden: m",
            "6:46 X005 Method name 'getSix' is forbidden: m",
            "8:75 X005 Method name 'getEight' is forbidden: m"
        ]
    );
}
