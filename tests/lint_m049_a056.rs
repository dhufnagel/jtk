//! M049: legacy date-time types instead of `java.time`; A056: time values in primitive types (GitHub issue #36).

mod common;
use common::{messages, violations, violations_in_java, violations_with_options};

#[test]
fn m049_reports_legacy_types_in_declarations() {
    let source = "import java.util.Calendar;
import java.util.Date;
import java.util.List;

class Orders {
    private Date created;
    Calendar due(List<Date> dates, java.util.TimeZone zone) {
        for (Date d : dates) {}
        return null;
    }
}
";

    assert_eq!(violations("M049", source), ["6:13 M049", "7:5 M049", "7:23 M049", "7:36 M049", "8:14 M049"]);
}

#[test]
fn m049_resolves_names_through_the_imports() {
    let source = "import java.sql.Date;
import java.util.*;

class Rows {
    Date day;
    java.sql.Timestamp at;
    Calendar calendar;
    java.util.Date legacy;
}
";

    assert_eq!(violations("M049", source), ["7:5 M049", "8:5 M049"]);
}

#[test]
fn m049_reports_creations_and_static_factories_once_per_declaration() {
    let source = "import java.text.SimpleDateFormat;
import java.util.Calendar;
import java.util.Date;
import java.util.TimeZone;

class Clock {
    Date created = new Date();
    Object stamp() {
        var calendar = Calendar.getInstance();
        Object format = new SimpleDateFormat(\"yyyy\");
        calendar.setTimeZone(TimeZone.getTimeZone(\"UTC\"));
        int year = calendar.get(Calendar.YEAR);
        return Date.from(java.time.Instant.now());
    }
}
";

    assert_eq!(violations("M049", source), ["7:5 M049", "9:24 M049", "10:25 M049", "11:30 M049", "13:16 M049"]);
}

#[test]
fn m049_message_names_the_replacement() {
    let source = "import java.util.TimeZone;\n\nclass A {\n    TimeZone zone;\n}\n";

    assert_eq!(messages("M049", source), ["Legacy date-time type 'TimeZone': use ZoneId of java.time"]);
}

#[test]
fn m049_skips_overriding_methods_and_temporal_mappings() {
    let source = "import jakarta.persistence.Temporal;
import jakarta.persistence.TemporalType;
import java.util.Date;

class Order extends Base {
    @Temporal(TemporalType.TIMESTAMP)
    private Date created = new Date();

    @Override
    Date created(Date fallback) {
        return new Date();
    }
}
";

    assert_eq!(violations("M049", source), ["11:16 M049"]);
}

#[test]
fn m049_ignore_annotated_replaces_the_default_and_covers_enclosing_declarations() {
    let options = r#"M049 = { ignore-annotated = ["jakarta.persistence.Entity"] }"#;
    let source = "import jakarta.persistence.Entity;
import jakarta.persistence.Temporal;
import java.util.Date;

@Entity
class Order {
    Date created = new Date();
}

class Dto {
    @Temporal Date created;
}
";

    assert_eq!(
        violations_with_options("M049", options, source),
        ["11:15 M049 Legacy date-time type 'Date': use Instant, LocalDate or LocalDateTime of java.time"]
    );
}

#[test]
fn m049_needs_java_8() {
    let source = "class A {\n    java.util.Date d;\n}\n";

    assert!(violations_in_java("M049", 7, source).is_empty());
    assert_eq!(violations_in_java("M049", 8, source), ["2:5 M049"]);
}

#[test]
fn a056_reports_numeric_variables_named_with_a_time_suffix() {
    let source = "class Client {
    private static final long TIMEOUT_MS = 100;
    private Long retryMillis;
    private String timeoutMs;
    private int items;
    double elapsed_seconds;

    void call(int delayNanos, long count) {
        long ms = 5;
        Integer waitSeconds = 1;
        for (long startNanos : new long[0]) {}
    }

    record Config(long pollMs) {}
}
";

    assert_eq!(
        violations("A056", source),
        ["2:31 A056", "3:18 A056", "6:12 A056", "8:19 A056", "9:14 A056", "10:17 A056", "11:19 A056", "14:24 A056"]
    );
}

#[test]
fn a056_message_names_the_variable_and_its_type() {
    let source = "class A {\n    long timeoutMs;\n}\n";

    assert_eq!(
        messages("A056", source),
        ["'timeoutMs' holds a time value in a 'long': use java.time.Duration or Instant"]
    );
}

#[test]
fn a056_skips_overriding_method_and_lambda_parameters() {
    let source = "class A extends B {
    @Override
    void sleep(long millisMs) {
        java.util.function.LongConsumer c = (long delayMs) -> {};
    }
}
";

    assert!(violations("A056", source).is_empty());
}

#[test]
fn a056_suffixes_are_configurable() {
    let options = r#"A056 = { suffixes = ["Minutes", "ms"] }"#;
    let source = "class A {
    long timeoutMs;
    long TIMEOUT_MINUTES;
    long retryMillis;
    long items;
}
";

    let violations = violations_with_options("A056", options, source);

    assert_eq!(
        violations,
        [
            "2:10 A056 'timeoutMs' holds a time value in a 'long': use java.time.Duration or Instant",
            "3:10 A056 'TIMEOUT_MINUTES' holds a time value in a 'long': use java.time.Duration or Instant",
        ]
    );
}

#[test]
fn a056_reports_variables_only_passed_to_duration_and_time_unit() {
    let source = "import java.time.Duration;
import java.util.concurrent.TimeUnit;

class Poller {
    private static final long TIMEOUT = 100;
    private final long pause = 5;
    public static final long SHARED = 7;
    private long changed = 1;

    void poll(long wait, long interval, int retries) throws Exception {
        Duration timeout = Duration.ofMillis(TIMEOUT);
        Duration.of(changed, java.time.temporal.ChronoUnit.SECONDS);
        changed = 2;
        TimeUnit.SECONDS.sleep(wait);
        TimeUnit.MILLISECONDS.sleep(pause);
        Duration.ofSeconds(SHARED);
        long delay = 3;
        Thread.sleep(delay);
        Duration.ofSeconds(interval + 1);
        for (int i = 0; i < retries; i++) {}
        long unused = 4;
    }
}
";

    assert_eq!(
        violations_with_options("A056", "", source),
        [
            "5:31 A056 'TIMEOUT' is only passed to Duration or TimeUnit methods: hold it in a java.time.Duration",
            "6:24 A056 'pause' is only passed to Duration or TimeUnit methods: hold it in a java.time.Duration",
            "10:20 A056 'wait' is only passed to Duration or TimeUnit methods: hold it in a java.time.Duration",
        ]
    );
}

#[test]
fn a056_other_uses_and_unresolved_names_count_against_duration_uses() {
    let source = "import java.time.Duration;

class Poller extends Base {
    private long pause = 5;
    private long other = 5;

    void poll(long wait) {
        Duration.ofMillis(pause);
        this.pause = 6;
        Duration.ofMillis(other);
        Duration.ofMillis(wait);
        Runnable r = () -> { long wait2 = wait; };
    }
}
";

    assert_eq!(violations("A056", source), ["5:18 A056"]);
}

#[test]
fn m049_reports_creations_nested_in_reported_initializers_and_assignments_once() {
    let source = "import java.util.Date;

class A {
    void f(boolean b) {
        Date d1 = b ? new Date() : null;
        Date d2 = (new Date());
        Date[] all = {new Date()};
        Date d3;
        d3 = new Date();
        Object o = new Date();
    }
}
";

    assert_eq!(violations("M049", source), ["5:9 M049", "6:9 M049", "7:9 M049", "8:9 M049", "10:20 M049"]);
}

#[test]
fn a056_matches_upper_case_suffixes_in_camel_case_and_statically_imported_units() {
    let source = "import static java.util.concurrent.TimeUnit.SECONDS;

class A {
    long timeoutMS;
    long Ms;

    void f() throws Exception {
        long wait = 3;
        SECONDS.sleep(wait);
    }
}
";

    assert_eq!(violations("A056", source), ["4:10 A056", "8:14 A056"]);
}
