//! X001: restricted method calls and constructors (GitHub issue #22).

mod common;
use common::{file_violations_with_options, violations_with_options};

/// The configuration of GitHub issue #22.
const ISSUE_OPTIONS: &str = r#"X001 = { calls = [
  { name = "java.time.Clock.system*", allowed-in = ["**/time/TimeSource.java"], message = "read the time through TimeSource" },
  { name = "java.lang.System.currentTimeMillis" },
  { name = "new java.util.Date" },
  { name = "java.util.UUID.randomUUID", allowed-in = ["**/id/**"] },
  { name = "io.quarkus.logging.Log.*f", message = "use the MessageFormat variants (infov, …)" },
] }"#;

#[test]
fn restricted_call_static_calls_through_imports() {
    let source = "package com.acme;

import io.quarkus.logging.Log;
import java.time.Clock;
import java.util.*;

class A {
    void f() {
        Clock a = Clock.systemUTC();
        Clock b = Clock.systemDefaultZone();
        Clock c = Clock.fixed(null, null);
        long d = System.currentTimeMillis();
        UUID e = UUID.randomUUID();
        Date g = new Date();
        Log.infof(\"x %s\", 1);
        Log.infov(\"x {0}\", 1);
        Log.info(\"x\");
    }
}
";

    let violations = violations_with_options("X001", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        [
            "9:19 X001 Call of 'java.time.Clock.systemUTC' is restricted: read the time through TimeSource",
            "10:19 X001 Call of 'java.time.Clock.systemDefaultZone' is restricted: read the time through TimeSource",
            "12:18 X001 Call of 'java.lang.System.currentTimeMillis' is restricted",
            "13:18 X001 Call of 'java.util.UUID.randomUUID' is restricted",
            "14:18 X001 Call of 'new java.util.Date' is restricted",
            "15:9 X001 Call of 'io.quarkus.logging.Log.infof' is restricted: use the MessageFormat variants (infov, …)",
        ]
    );
}

#[test]
fn restricted_call_fully_qualified_and_other_types_of_the_same_name() {
    let source = "package com.acme;

import com.acme.time.Clock;
import org.other.UUID;

class A {
    void f() {
        java.time.Clock.systemUTC();
        Clock.systemUTC();
        UUID.randomUUID();
        java.util.UUID.randomUUID();
        new java.util.Date();
        new java.sql.Date(1);
        java.lang.System.currentTimeMillis();
    }
}
";

    let violations = violations_with_options("X001", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        [
            "8:9 X001 Call of 'java.time.Clock.systemUTC' is restricted: read the time through TimeSource",
            "11:9 X001 Call of 'java.util.UUID.randomUUID' is restricted",
            "12:9 X001 Call of 'new java.util.Date' is restricted",
            "14:9 X001 Call of 'java.lang.System.currentTimeMillis' is restricted",
        ]
    );
}

#[test]
fn restricted_call_types_declared_in_the_file_shadow_imports_and_java_lang() {
    let source = "import java.util.*;

class A {
    static class System { static long currentTimeMillis() { return 0; } }
    static class Date {}

    void f() {
        System.currentTimeMillis();
        new Date();
    }
}
";

    assert_eq!(violations_with_options("X001", ISSUE_OPTIONS, source), Vec::<String>::new());
}

#[test]
fn restricted_call_static_imports() {
    let source = "import static java.util.UUID.randomUUID;
import static java.lang.System.*;

class A {
    void f() {
        randomUUID();
        currentTimeMillis();
        nanoTime();
    }
}

class B {
    long currentTimeMillis() { return 0; }

    void f() {
        currentTimeMillis();
    }
}
";

    let violations = violations_with_options("X001", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        [
            "6:9 X001 Call of 'java.util.UUID.randomUUID' is restricted",
            "7:9 X001 Call of 'java.lang.System.currentTimeMillis' is restricted",
        ]
    );
}

#[test]
fn restricted_call_method_references() {
    let source = "import java.util.Date;
import java.util.function.*;

class A {
    void f() {
        LongSupplier a = System::currentTimeMillis;
        Supplier<Date> b = Date::new;
        Supplier<Object> c = java.util.UUID::randomUUID;
        Supplier<Object> d = Object::new;
    }
}
";

    let violations = violations_with_options("X001", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        [
            "6:26 X001 Call of 'java.lang.System.currentTimeMillis' is restricted",
            "7:28 X001 Call of 'new java.util.Date' is restricted",
            "8:30 X001 Call of 'java.util.UUID.randomUUID' is restricted",
        ]
    );
}

#[test]
fn restricted_call_allowed_in_files() {
    let source = "import java.time.Clock;
import java.util.UUID;

class A {
    Clock clock = Clock.systemUTC();
    UUID id = UUID.randomUUID();
}
";
    let in_file = |path| file_violations_with_options("X001", ISSUE_OPTIONS, path, source);

    assert_eq!(
        in_file("/p/src/main/java/com/acme/time/TimeSource.java"),
        ["6:15 X001 Call of 'java.util.UUID.randomUUID' is restricted"]
    );
    assert_eq!(
        in_file("src/main/java/com/acme/id/Ids.java"),
        ["5:19 X001 Call of 'java.time.Clock.systemUTC' is restricted: read the time through TimeSource"]
    );
    assert_eq!(in_file("/p/src/main/java/com/acme/Other.java").len(), 2);
}

#[test]
fn restricted_call_allowed_in_matches_the_path_relative_to_any_directory() {
    let options = r#"X001 = { calls = [{ name = "java.util.UUID.randomUUID", allowed-in = ["src/main/java/com/acme/Ids.java"] }] }"#;
    let source = "class A { Object id = java.util.UUID.randomUUID(); }\n";

    assert!(
        file_violations_with_options("X001", options, "/home/u/p/src/main/java/com/acme/Ids.java", source).is_empty()
    );
    assert_eq!(
        file_violations_with_options("X001", options, "/home/u/p/src/main/java/com/acme/A.java", source).len(),
        1
    );
}

#[test]
fn restricted_call_instance_calls_on_variables_of_a_declared_type() {
    let options = r#"X001 = { calls = [
  { name = "java.time.Clock.millis" },
  { name = "java.util.Optional.get" },
  { name = "new java.lang.Thread" },
] }"#;
    let source = "import java.time.Clock;
import java.util.Optional;

class A {
    private final Clock clock;

    long f(Optional<String> name, Thread thread) {
        Clock local = clock;
        var inferred = clock;
        clock.millis();
        local.millis();
        inferred.millis();
        name.get();
        name.orElse(null);
        new Thread(() -> {}).start();
        return this.clock.millis();
    }
}
";

    let violations = violations_with_options("X001", options, source);

    assert_eq!(
        violations,
        [
            "10:9 X001 Call of 'java.time.Clock.millis' is restricted",
            "11:9 X001 Call of 'java.time.Clock.millis' is restricted",
            "13:9 X001 Call of 'java.util.Optional.get' is restricted",
            "15:9 X001 Call of 'new java.lang.Thread' is restricted",
        ]
    );
}

#[test]
fn restricted_call_anonymous_classes_call_the_constructor() {
    let options = r#"X001 = { calls = [{ name = "new java.util.TimerTask", message = "use the scheduler" }] }"#;
    let source = "import java.util.TimerTask;

class A {
    Object task = new TimerTask() { public void run() {} };
}
";

    assert_eq!(
        violations_with_options("X001", options, source),
        ["4:19 X001 Call of 'new java.util.TimerTask' is restricted: use the scheduler"]
    );
}

#[test]
fn restricted_call_without_options() {
    let source = "class A { long t = System.currentTimeMillis(); }\n";

    assert_eq!(violations_with_options("X001", "", source), Vec::<String>::new());
}

#[test]
fn restricted_call_wildcards_match_within_one_segment() {
    let options = r#"X001 = { calls = [
  { name = "java.*.currentTimeMillis", message = "one segment" },
  { name = "java.util.Map.Entry.comparingBy*", message = "nested" },
  { name = "new java.util.*", message = "constructor" },
] }"#;
    let source = "import java.util.Map;

class A {
    void f() {
        System.currentTimeMillis();
        Map.Entry.comparingByKey();
        new java.util.ArrayList<String>();
        new java.util.concurrent.Semaphore(1);
    }
}
";

    assert_eq!(
        violations_with_options("X001", options, source),
        [
            "6:9 X001 Call of 'java.util.Map.Entry.comparingByKey' is restricted: nested",
            "7:9 X001 Call of 'new java.util.ArrayList' is restricted: constructor",
        ]
    );
}

#[test]
fn restricted_call_on_demand_static_imports_need_the_method_name_spelled_out() {
    let options = r#"X001 = { calls = [{ name = "java.util.UUID.*" }, { name = "java.lang.System.nanoTime" }] }"#;
    let source = "import static java.lang.System.*;
import static java.util.UUID.*;
import static org.junit.jupiter.api.Assertions.*;

class A {
    void f() {
        assertEquals(1, 1);
        randomUUID();
        nanoTime();
    }
}
";

    assert_eq!(
        violations_with_options("X001", options, source),
        ["9:9 X001 Call of 'java.lang.System.nanoTime' is restricted"]
    );
}

#[test]
fn restricted_call_first_matching_entry_decides() {
    let options = r#"X001 = { calls = [
  { name = "java.util.UUID.randomUUID", allowed-in = ["**/id/**"] },
  { name = "java.util.UUID.*", message = "other" },
] }"#;
    let source = "import java.util.UUID;

class A {
    Object a = UUID.randomUUID();
    Object b = UUID.fromString(\"x\");
}
";

    assert_eq!(
        file_violations_with_options("X001", options, "/p/src/main/java/com/acme/id/Ids.java", source),
        ["5:16 X001 Call of 'java.util.UUID.fromString' is restricted: other"]
    );
}
