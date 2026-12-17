//! The rules of group E: exceptions and resources.

mod common;
use common::{fixed, lines_of, messages, unsafe_fixed};

#[test]
fn rethrowing_catch() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            throw e;
        }
        try {
            read();
        } catch (IOException e) {
            throw (e);
        }
        try {
            read();
        } catch (IllegalStateException | IOException e) {
            throw e;
        }
    }

    void notReported() throws Exception {
        try {
            read();
        } catch (IOException e) {
            log(e);
            throw e;
        }
        try {
            read();
        } catch (IOException e) {
            throw new IllegalStateException(e);
        }
        try {
            read();
        } catch (IOException e) {
            Exception other = new Exception();
            throw other;
        }
        try {
            read();
        } catch (IOException e) {
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [7, 12, 17]);
    assert_eq!(messages("E007", source)[0], "'catch' clause only rethrows the caught exception");
}

#[test]
fn rethrowing_catch_skipped_before_broader_catch() {
    let source = r#"import java.io.FileNotFoundException;
import java.io.IOException;
import java.sql.SQLException;

class A {
    void a() throws Exception {
        // A later, broader catch would handle the exception if the clause were removed.
        try {
            read();
        } catch (FileNotFoundException e) {
            throw e;
        } catch (IOException e) {
            log(e);
        }
        try {
            read();
        } catch (IllegalArgumentException | FileNotFoundException e) {
            throw e;
        } catch (RuntimeException e) {
            log(e);
        }
        // Custom exceptions may extend anything.
        try {
            read();
        } catch (MyException e) {
            throw e;
        } catch (IOException e) {
            log(e);
        }
        try {
            read();
        } catch (MyException e) {
            throw e;
        } catch (OtherException e) {
            log(e);
        }
        // Unrelated later catches.
        try {
            read();
        } catch (IOException e) {
            throw e;
        } catch (SQLException e) {
            log(e);
        }
        try {
            read();
        } catch (java.io.IOException e) {
            throw e;
        } catch (MyException | IllegalStateException e) {
            log(e);
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [40, 47]);
}

#[test]
fn rethrowing_catch_takes_imported_namesakes_for_custom_types() {
    let source = r#"import com.acme.TimeoutException;

class A {
    void a() throws Exception {
        try {
            read();
        } catch (TimeoutException e) {
            throw e;
        } catch (MyException e) {
            log(e);
        }
        try {
            read();
        } catch (java.util.concurrent.TimeoutException e) {
            throw e;
        } catch (MyException e) {
            log(e);
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [14]);
}

#[test]
fn rethrowing_catch_fix_removes_the_clause() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            throw e;
        } finally {
            close();
        }
        try (var in = open()) {
            read(in);
        } catch (IOException e) {
            throw e;
        }
        try {
            read();
        } catch (IllegalStateException e) {
            log(e);
        } catch (IOException e) {
            throw e;
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } finally {
            close();
        }
        try (var in = open()) {
            read(in);
        }
        try {
            read();
        } catch (IllegalStateException e) {
            log(e);
        }
    }
}
"#;
    assert_eq!(fixed("E007", source), expected);
    assert_eq!(fixed("E007", expected), expected);
}

#[test]
fn rethrowing_catch_fix_removes_the_try() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
            // Comments in the block are kept.
            write();
        } catch (IOException e) {
            throw e;
        }
        try {
            String s = read();
            write(s);
        } catch (IOException e) {
            throw e;
        } catch (IllegalStateException e) {
            throw e;
        }
        String s = "";
        if (s.isEmpty())
            try {
                read();
                write();
            } catch (IOException e) {
                throw e;
            }
        switch (s) {
            case "a":
                try {
                    read();
                } catch (IOException e) {
                    throw e;
                }
                break;
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;

class A {
    void a() throws IOException {
            read();
            // Comments in the block are kept.
            write();
        {
            String s = read();
            write(s);
        }
        String s = "";
        if (s.isEmpty())
            {
                read();
                write();
            }
        switch (s) {
            case "a":
                    read();
                break;
        }
    }
}
"#;
    assert_eq!(fixed("E007", source), expected);
    assert_eq!(fixed("E007", expected), expected);
}

#[test]
fn rethrowing_catch_fix_before_unrelated_catch_is_unsafe() {
    let source = r#"import java.io.IOException;
import java.sql.SQLException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            throw e;
        } catch (SQLException e) {
            log(e);
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;
import java.sql.SQLException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (SQLException e) {
            log(e);
        }
    }
}
"#;
    assert_eq!(fixed("E007", source), source);
    assert_eq!(unsafe_fixed("E007", source), expected);
}

#[test]
fn rethrowing_catch_with_comments_is_not_fixed() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            // Callers handle it.
            throw e;
        }
        try /* reading */ {
            read();
        } catch (IOException e) {
            throw e;
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [7, 13]);
    assert_eq!(unsafe_fixed("E007", source), source);
}

#[test]
fn wrapped_in_same_exception() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            throw new IOException(e);
        }
        try {
            read();
        } catch (java.io.IOException e) {
            throw new IOException(e);
        }
    }

    void notReported() throws Exception {
        try {
            read();
        } catch (IOException e) {
            throw new IOException("Reading failed", e);
        }
        try {
            read();
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        try {
            read();
        } catch (IOException e) {
            log(e);
            throw new IOException(e);
        }
        try {
            read();
        } catch (IllegalStateException | IOException e) {
            throw new IOException(e);
        }
        try {
            read();
        } catch (IOException e) {
            throw new IOException(e) {};
        }
        try {
            read();
        } catch (IOException e) {
            throw new IOException(other);
        }
    }
}
"#;
    assert_eq!(lines_of("E008", source), [8, 13]);
    assert_eq!(
        messages("E008", source)[0],
        "Exception wrapped in a new 'IOException' like the caught one: rethrow it or add a message"
    );
}

#[test]
fn wrapped_in_same_exception_unsafe_fix_rethrows() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            log(e);
        } catch (Exception e) {
            throw new Exception(e);
        }
        try {
            read();
        } catch (IOException e) {
            throw new IOException(/* cause */ e);
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            log(e);
        } catch (Exception e) {
            throw e;
        }
        try {
            read();
        } catch (IOException e) {
            throw new IOException(/* cause */ e);
        }
    }
}
"#;
    assert_eq!(fixed("E008", source), source);
    assert_eq!(unsafe_fixed("E008", source), expected);
}

#[test]
fn rethrowing_catch_ignores_later_clauses_that_only_rethrow() {
    let source = r#"import java.io.FileNotFoundException;
import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (FileNotFoundException e) {
            throw e;
        } catch (IOException e) {
            throw e;
        }
        try {
            read();
        } catch (FileNotFoundException e) {
            throw e;
        } catch (IOException e) {
            throw e;
        } catch (Exception e) {
            log(e);
        }
    }
}
"#;
    let expected = r#"import java.io.FileNotFoundException;
import java.io.IOException;

class A {
    void a() throws IOException {
            read();
        try {
            read();
        } catch (FileNotFoundException e) {
            throw e;
        } catch (IOException e) {
            throw e;
        } catch (Exception e) {
            log(e);
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [8, 10]);
    assert_eq!(fixed("E007", source), expected);
}

#[test]
fn wrapped_in_same_exception_fix_then_rethrowing_catch_fix() {
    let source = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } catch (IOException e) {
            throw new IOException(e);
        } finally {
            close();
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;

class A {
    void a() throws IOException {
        try {
            read();
        } finally {
            close();
        }
    }
}
"#;
    assert_eq!(unsafe_fixed("E00", source), expected);
    assert_eq!(unsafe_fixed("E00", expected), expected);
}

#[test]
fn rethrowing_catch_fix_removes_adjacent_clauses() {
    let source = r#"import java.io.IOException;
import java.sql.SQLException;

class A {
    void a() throws IOException, SQLException {
        try {
            read();
        } catch (IOException e) {
            throw e;
        } catch (SQLException e) {
            throw e;
        } finally {
            close();
        }
    }
}
"#;
    let expected = r#"import java.io.IOException;
import java.sql.SQLException;

class A {
    void a() throws IOException, SQLException {
        try {
            read();
        } finally {
            close();
        }
    }
}
"#;
    assert_eq!(lines_of("E007", source), [8, 10]);
    assert_eq!(fixed("E007", source), expected);
    assert_eq!(fixed("E007", expected), expected);
}

#[test]
fn rethrowing_catch_takes_declared_namesakes_of_java_lang_for_custom_types() {
    let source = r#"class A {
    void a() {
        try {
            read();
        } catch (IllegalStateException e) {
            throw e;
        } catch (RuntimeException e) {
            log(e);
        }
        try {
            read();
        } catch (java.lang.IllegalStateException e) {
            throw e;
        } catch (IllegalArgumentException e) {
            log(e);
        }
    }

    static class IllegalStateException extends RuntimeException {}
}
"#;
    assert_eq!(lines_of("E007", source), [12]);
}
