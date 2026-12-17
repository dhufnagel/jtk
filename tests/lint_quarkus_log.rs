//! Tests of the logging rules on Quarkus's static facade `io.quarkus.logging.Log` and JBoss Logging's `Logger`,
//! with their method families: plain (`info`), printf style (`infof`) and `MessageFormat` style (`infov`).

mod common;

use common::{fixed, lines_of, messages, unsafe_fixed, violations};

/// A class using Quarkus's `Log`, with `body` in a method with parameters of several types.
fn quarkus(body: &str) -> String {
    format!(
        "import io.quarkus.logging.Log;\nclass A {{\n  void m(String id, int n, Object o, Object[] arr) {{\n{body}\n  \
         }}\n}}\n"
    )
}

// L008

#[test]
fn concatenation_in_quarkus_log_is_reported() {
    let source = quarkus("    Log.info(\"Sent \" + id);");
    assert_eq!(violations("L008", &source), ["4:14 L008"]);
}

#[test]
fn concatenation_in_quarkus_log_is_fixed_with_printf_style() {
    let source = quarkus(
        "    Log.info(\"Sent \" + id + \" now\");\n    Log.debug(String.format(\"n=%d\", n));\n    \
         Log.warnf(\"Sent \" + id);\n    Log.errorf(new RuntimeException(), \"Sent \" + id);",
    );
    assert_eq!(lines_of("L008", &source), [4, 5, 6, 7]);
    assert_eq!(fixed("L008", &source), source);
    let fixed = unsafe_fixed("L008", &source);
    assert!(fixed.contains("Log.infof(\"Sent %s now\", id);"), "{fixed}");
    assert!(fixed.contains("Log.debugf(\"n=%d\", n);"), "{fixed}");
    assert!(fixed.contains("Log.warnf(\"Sent %s\", id);"), "{fixed}");
    assert!(fixed.contains("Log.errorf(new RuntimeException(), \"Sent %s\", id);"), "{fixed}");
    assert_eq!(unsafe_fixed("L008", &fixed), fixed);
}

#[test]
fn concatenation_in_quarkus_log_without_fix() {
    // MessageFormat style, an exception after a plain message, a `%` in the text, further arguments.
    let source = quarkus(
        "    Log.infov(\"Sent \" + id);\n    Log.error(\"Sent \" + id, new RuntimeException());\n    \
         Log.info(\"100% \" + id);\n    Log.infof(\"Sent \" + id + \" %d\", n);",
    );
    assert_eq!(lines_of("L008", &source), [4, 5, 6, 7]);
    assert_eq!(unsafe_fixed("L008", &source), source);
}

#[test]
fn concatenation_with_jboss_logger() {
    let source = "import org.jboss.logging.Logger;\nclass A {\n  private static final Logger LOG = \
                  Logger.getLogger(A.class);\n  void m(String id) {\n    LOG.info(\"Sent \" + id);\n  }\n}\n";
    assert_eq!(lines_of("L008", source), [5]);
    assert!(unsafe_fixed("L008", source).contains("LOG.infof(\"Sent %s\", id);"));
}

#[test]
fn quarkus_log_needs_the_import() {
    let not_imported = "class A {\n  void m(String id) {\n    Log.info(\"Sent \" + id);\n  }\n}\n";
    assert!(lines_of("L008", not_imported).is_empty());
    let qualified = "class A {\n  void m(String id) {\n    io.quarkus.logging.Log.info(\"Sent \" + id);\n  }\n}\n";
    assert_eq!(lines_of("L008", qualified), [3]);
    let variable = quarkus("    Object Log = null;\n    Log.info(\"Sent \" + id);");
    assert!(lines_of("L008", &variable).is_empty());
}

// L004

#[test]
fn placeholder_count_per_format_style() {
    let source = quarkus(
        "    Log.infov(\"Sent {0} to {1}\", id);\n    Log.infof(\"a=%s b=%d\", id);\n    \
         Log.infof(\"x %s\", id, o);\n    Log.debugv(\"{1}\", id);\n    Log.warnf(\"%2$s\", id);",
    );
    assert_eq!(lines_of("L004", &source), [4, 5, 6, 7, 8]);
    assert_eq!(
        messages("L004", &source),
        [
            "2 placeholders but 1 argument",
            "2 placeholders but 1 argument",
            "1 placeholder but 2 arguments",
            "2 placeholders but 1 argument",
            "2 placeholders but 1 argument"
        ]
    );
}

#[test]
fn placeholder_count_near_misses_per_format_style() {
    let source = quarkus(
        "    Log.infof(\"a=%s %% %n\", id);\n    Log.infof(\"%1$s %1$s %<s\", id);\n    \
         Log.infov(\"{0} {0} '{1}' it''s\", id);\n    Log.infov(\"{0,number,#} {1,choice,0#none|1#{1}}\", n, n);\n    \
         Log.infov(\"{0} {1}\", arr);\n    Log.info(\"x {} {0} %s\");\n    Log.info(\"x {}\", new RuntimeException());\n    \
         try {} catch (RuntimeException e) {\n      Log.errorf(e, \"x %s\", id);\n      \
         Log.errorf(\"failed %s\", id, e);\n      Log.errorv(e, \"x\");\n    }\n    \
         Log.infov(\"Can't send {0}\", id);\n    Log.infof(\"100%\", id);\n    Log.infov(\"{0\", id);\n    \
         Log.infov(\"Sent {0}\");\n    Log.errorv(new RuntimeException(), \"Sent {0}\");",
    );
    assert!(lines_of("L004", &source).is_empty(), "{:?}", lines_of("L004", &source));
}

#[test]
fn placeholder_count_with_jboss_logger_and_lombok() {
    let source = "import org.jboss.logging.Logger;\nclass A {\n  private static final Logger LOG = \
                  Logger.getLogger(A.class);\n  void m(String id) {\n    LOG.infof(\"%s %s\", id);\n  }\n}\n";
    assert_eq!(lines_of("L004", source), [5]);
    let lombok = "import lombok.extern.jbosslog.JBossLog;\n@JBossLog\nclass A {\n  void m(String id) {\n    \
                  log.infov(\"{0} {1}\", id);\n  }\n}\n";
    assert_eq!(lines_of("L004", lombok), [5]);
}

// L006

/// `body` in a catch block of `quarkus`, with the exception `e`.
fn in_catch(body: &str) -> String {
    quarkus(&format!("    try {{\n    }} catch (RuntimeException e) {{\n{body}\n    }}"))
}

#[test]
fn exception_not_first_is_reported_and_fixed() {
    let source = in_catch(
        "      Log.errorf(\"failed %s\", id, e);\n      Log.errorv(\"failed {0}\", e, id);\n      \
         Log.warnf(\"failed\", e);",
    );
    assert_eq!(violations("L006", &source), ["6:35 L006", "7:32 L006", "8:27 L006"]);
    assert_eq!(messages("L006", &source)[0], "exception is not the first argument");
    let fixed = fixed("L006", &source);
    assert!(fixed.contains("Log.errorf(e, \"failed %s\", id);"), "{fixed}");
    assert!(fixed.contains("Log.errorv(e, \"failed {0}\", id);"), "{fixed}");
    assert!(fixed.contains("Log.warnf(e, \"failed\");"), "{fixed}");
    assert_eq!(common::fixed("L006", &fixed), fixed);
}

#[test]
fn exception_not_first_without_fix() {
    // A call that would move, an argument that may be a throwable too, a comment.
    let source = in_catch(
        "      Log.errorf(\"failed %s\", id.trim(), e);\n      Log.errorf(\"failed %s\", o, e);\n      \
         Log.errorf(\"failed %s\", id /* why */, e);",
    );
    assert_eq!(violations("L006", &source).len(), 3);
    assert_eq!(fixed("L006", &source), source);
}

#[test]
fn exception_not_first_near_misses() {
    // First already, formatted by a specifier, a plain message, an unknown format.
    let source = in_catch(
        "      Log.errorf(e, \"x %s\", id);\n      Log.errorf(\"failed %s\", e);\n      Log.error(\"x\", e);\n      \
         Log.errorf(\"x %s %s\", id, e);\n      Log.errorf(id, n, e);\n      Log.errorf(\"%s\", id, n, e);",
    );
    assert!(violations("L006", &source).is_empty(), "{:?}", violations("L006", &source));
}

// L012

#[test]
fn unescaped_quote_in_message_format_is_reported_and_fixed() {
    let source = quarkus(
        "    Log.infov(\"Can't send {0}\", id);\n    Log.warnv(\"Don't retry {0}, won't work\", id);\n    \
         Log.infov(\"'{0}' is 'odd' {0}\", id);\n    Log.infov(\"Recalculating contract '{0}'\", id);",
    );
    assert_eq!(violations("L012", &source), ["4:19 L012", "5:19 L012", "6:16 L012", "7:39 L012"]);
    assert_eq!(
        messages("L012", &source)[0],
        "single quote in MessageFormat pattern is dropped and quotes the text up to the next one; write '' to print \
         it"
    );
    let fixed = fixed("L012", &source);
    assert!(fixed.contains("Log.infov(\"Can''t send {0}\", id);"), "{fixed}");
    assert!(fixed.contains("Log.warnv(\"Don''t retry {0}, won''t work\", id);"), "{fixed}");
    assert!(fixed.contains("Log.infov(\"''{0}'' is ''odd'' {0}\", id);"), "{fixed}");
    assert!(fixed.contains("Log.infov(\"Recalculating contract ''{0}''\", id);"), "{fixed}");
    assert!(violations("L012", &fixed).is_empty());
}

#[test]
fn unescaped_quote_without_fix_and_near_misses() {
    // Escapes in the literal and concatenations are reported without fix.
    let reported =
        quarkus("    Log.infov(\"Can't \\\"send\\\" {0}\", id);\n    Log.infov(\"Can't \" + \"send {0}\", id);");
    assert_eq!(violations("L012", &reported).len(), 2);
    assert_eq!(fixed("L012", &reported), reported);
    // Doubled quotes, quoted braces, no arguments (the pattern is then logged as is), other styles, an exception
    // first.
    let near_misses = quarkus(
        "    Log.infov(\"Can''t send {0}\", id);\n    Log.infov(\"'{'{0}'}'\", id);\n    Log.infov(\"Can't\");\n    \
         Log.infof(\"Can't %s\", id);\n    Log.info(\"Can't\");\n    Log.errorv(new RuntimeException(), \"x {0}\", id);",
    );
    assert!(violations("L012", &near_misses).is_empty(), "{:?}", violations("L012", &near_misses));
    let jboss = "import org.jboss.logging.Logger;\nclass A {\n  Logger log = Logger.getLogger(A.class);\n  void m(int \
                 n) {\n    log.debugv(\"Can't count {0}\", n);\n  }\n}\n";
    assert_eq!(violations("L012", jboss).len(), 1);
    let exception_first = in_catch("      Log.errorv(e, \"Can't send {0}\", id);");
    assert_eq!(violations("L012", &exception_first).len(), 1);
}
