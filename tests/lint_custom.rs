//! Rules of group X (user-defined).

mod common;
use common::violations_with_options;

const FIND_BY_ID: &str =
    r#"X005 = { forbidden = [{ pattern = "^find([A-Z]\\w*)?ById$", message = "use get…() for lookups by id" }] }"#;

#[test]
fn forbidden_method_name() {
    let source = "class A {
    User findUserById(long id) { return null; }
    User findById(long id) { return null; }
    User getUserById(long id) { return null; }
    List<User> findUsersByName(String name) { return null; }
    User findUserByIdOrNull(long id) { return null; }
}
";
    assert_eq!(
        violations_with_options("X005", FIND_BY_ID, source),
        [
            "2:10 X005 Method name 'findUserById' is forbidden: use get…() for lookups by id",
            "3:10 X005 Method name 'findById' is forbidden: use get…() for lookups by id",
        ]
    );
}

#[test]
fn forbidden_method_name_skips_overrides_constructors_and_ignored_annotations() {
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
    assert_eq!(
        violations_with_options("X005", options, source),
        [
            "10:16 X005 Method name 'findFive' is forbidden: m",
            "11:24 X005 Method name 'findSix' is forbidden: m",
            "12:47 X005 Method name 'findSeven' is forbidden: m",
            "13:27 X005 Method name 'findEight' is forbidden: m",
            "14:49 X005 Method name 'findNine' is forbidden: m"
        ]
    );
}

/// Patterns match the whole name, with or without anchors; the first pattern that matches gives the message.
#[test]
fn forbidden_method_name_whole_name_first_match() {
    let options = r#"X005 = { forbidden = [
    { pattern = "find", message = "first" },
    { pattern = "find.*", message = "second" },
    { pattern = "find\\w+", message = "third" },
] }"#;
    let source = "class A {\n    void find() {}\n    void findAll() {}\n    void refind() {}\n}\n";
    assert_eq!(
        violations_with_options("X005", options, source),
        ["2:10 X005 Method name 'find' is forbidden: first", "3:10 X005 Method name 'findAll' is forbidden: second"]
    );
}

#[test]
fn forbidden_method_name_without_options() {
    let source = "class A {\n    User findUserById(long id) { return null; }\n}\n";
    assert_eq!(violations_with_options("X005", "", source), Vec::<String>::new());
}
