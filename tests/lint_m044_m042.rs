//! Tests of M044 (java.io.File API instead of java.nio.file) and M042 (bytes and `new String` instead of
//! `Files.readString` and `Files.writeString`).

mod common;

use common::*;

// M044

#[test]
fn file_api_reports_constructor_calls_of_the_java_io_file_types() {
    let source = "import java.io.*;\nclass A {\n  void f(String s) throws Exception {\n    \
                  var a = new File(s);\n    var b = new FileInputStream(s);\n    var c = new FileOutputStream(s);\n    \
                  var d = new FileReader(s);\n    var e = new FileWriter(s);\n  }\n}\n";
    assert_eq!(violations("M044", source), ["4:13 M044", "5:13 M044", "6:13 M044", "7:13 M044", "8:13 M044"]);
}

#[test]
fn file_api_ignores_other_file_types() {
    let source = "import com.example.File;\nclass A {\n  Object a = new File(\"a\");\n  \
                  Object b = new java.io.File(\"b\");\n}\n";
    assert_eq!(violations("M044", source), ["4:14 M044"]);
}

#[test]
fn file_api_replaces_a_file_converted_to_a_path() {
    let source = "import java.io.File;\nclass A {\n  Object a = new File(s).toPath();\n  Object b = new File(s);\n}\n";
    assert_eq!(violations("M044", source), ["3:14 M044", "4:14 M044"]);
    assert_eq!(
        fixed("M044", source),
        "import java.io.File;\nimport java.nio.file.Path;\nclass A {\n  Object a = Path.of(s);\n  \
         Object b = new File(s);\n}\n"
    );
}

#[test]
fn file_api_keeps_the_path_import() {
    let source =
        "import java.nio.file.Path;\nclass A {\n  Path a = new java.io.File(dir + \"/a\").toPath().getParent();\n}\n";
    assert_eq!(
        fixed("M044", source),
        "import java.nio.file.Path;\nclass A {\n  Path a = Path.of(dir + \"/a\").getParent();\n}\n"
    );
}

#[test]
fn file_api_does_not_fix_other_constructors_or_conversions() {
    let source = "import java.io.File;\nclass A {\n  Object a = new File(p, c).toPath();\n  \
                  Object b = new File(s) {}.toPath();\n  Object c = new File(/* name */ s).toPath();\n  \
                  Object d = new File(s).toURI();\n}\n";
    assert_eq!(violations("M044", source).len(), 4);
    assert_eq!(fixed("M044", source), source);
}

#[test]
fn file_api_qualifies_path_when_the_simple_name_is_taken() {
    let source = "import java.io.File;\nimport jakarta.ws.rs.Path;\nclass A {\n  Object a = new File(s).toPath();\n}\n";
    assert_eq!(
        fixed("M044", source),
        "import java.io.File;\nimport jakarta.ws.rs.Path;\nclass A {\n  Object a = java.nio.file.Path.of(s);\n}\n"
    );
}

#[test]
fn file_api_replaces_create_temp_file_as_an_unsafe_fix() {
    let source = "import java.io.File;\nimport java.util.List;\nclass A {\n  \
                  File a = File.createTempFile(\"abc\", null);\n  \
                  File b = File.createTempFile(\"abc\", \".txt\", dir);\n}\n";
    assert_eq!(violations("M044", source), ["4:12 M044", "5:12 M044"]);
    assert_eq!(fixed("M044", source), source);
    assert_eq!(
        unsafe_fixed("M044", source),
        "import java.io.File;\nimport java.nio.file.Files;\nimport java.util.List;\nclass A {\n  \
         File a = Files.createTempFile(\"abc\", null).toFile();\n  \
         File b = File.createTempFile(\"abc\", \".txt\", dir);\n}\n"
    );
}

// M042

const READ_HEADER: &str = "import java.nio.charset.Charset;\nimport java.nio.charset.StandardCharsets;\n\
                           import java.nio.file.Files;\nimport static java.nio.charset.StandardCharsets.UTF_8;\n\
                           class A {\n";

#[test]
fn read_write_string_replaces_reading_utf_8_bytes() {
    let source = format!(
        "{READ_HEADER}  String a = new String(Files.readAllBytes(p), StandardCharsets.UTF_8);\n  \
         String b = new String(Files.readAllBytes(p), UTF_8);\n  \
         String c = new String(java.nio.file.Files.readAllBytes(dir.resolve(\"c\")), \
         java.nio.charset.StandardCharsets.UTF_8);\n}}\n"
    );
    assert_eq!(violations("M042", &source), ["6:14 M042", "7:14 M042", "8:14 M042"]);
    assert_eq!(
        fixed("M042", &source),
        format!(
            "{READ_HEADER}  String a = Files.readString(p);\n  String b = Files.readString(p);\n  \
             String c = java.nio.file.Files.readString(dir.resolve(\"c\"));\n}}\n"
        )
    );
}

#[test]
fn read_write_string_keeps_other_charsets() {
    let source = format!(
        "{READ_HEADER}  String a = new String(Files.readAllBytes(p), StandardCharsets.ISO_8859_1);\n  \
         String b = new String(Files.readAllBytes(p), Charset.forName(name));\n}}\n"
    );
    assert_eq!(
        fixed("M042", &source),
        format!(
            "{READ_HEADER}  String a = Files.readString(p, StandardCharsets.ISO_8859_1);\n  \
             String b = Files.readString(p, Charset.forName(name));\n}}\n"
        )
    );
}

#[test]
fn read_write_string_replaces_the_default_charset_as_an_unsafe_fix() {
    let source = format!("{READ_HEADER}  String a = new String(Files.readAllBytes(p));\n}}\n");
    assert_eq!(violations("M042", &source), ["6:14 M042"]);
    assert_eq!(fixed("M042", &source), source);
    assert_eq!(unsafe_fixed("M042", &source), format!("{READ_HEADER}  String a = Files.readString(p);\n}}\n"));
}

#[test]
fn read_write_string_does_not_fix_charset_names_or_unknown_charsets() {
    let source = format!(
        "{READ_HEADER}  String a = new String(Files.readAllBytes(p), \"UTF-8\");\n  \
         String b = new String(Files.readAllBytes(p), cs);\n  \
         String c = new String(Files.readAllBytes(/* path */ p), UTF_8);\n}}\n"
    );
    assert_eq!(violations("M042", &source), ["6:14 M042", "7:14 M042", "8:14 M042"]);
    assert_eq!(unsafe_fixed("M042", &source), source);
}

#[test]
fn read_write_string_ignores_other_reads() {
    let source = "import java.nio.file.Files;\nclass A {\n  String a = new String(Files.readAllBytes(p), 0, 3);\n  \
                  String b = new String(bytes, UTF_8);\n  String c = new String(Other.readAllBytes(p));\n}\n";
    assert_eq!(violations("M042", source), Vec::<String>::new());
}

#[test]
fn read_write_string_replaces_writing_string_bytes() {
    let source = format!(
        "{READ_HEADER}  void f() throws Exception {{\n    Files.write(p, s.getBytes(UTF_8));\n    \
         Files.write(p, text().getBytes(StandardCharsets.UTF_8), StandardOpenOption.APPEND);\n    \
         Files.write(p, \"x\".getBytes(StandardCharsets.US_ASCII), CREATE, APPEND);\n  }}\n}}\n"
    );
    assert_eq!(violations("M042", &source), ["7:5 M042", "8:5 M042", "9:5 M042"]);
    assert_eq!(
        fixed("M042", &source),
        format!(
            "{READ_HEADER}  void f() throws Exception {{\n    Files.writeString(p, s);\n    \
             Files.writeString(p, text(), StandardOpenOption.APPEND);\n    \
             Files.writeString(p, \"x\", StandardCharsets.US_ASCII, CREATE, APPEND);\n  }}\n}}\n"
        )
    );
}

#[test]
fn read_write_string_replaces_writing_with_the_default_charset_as_an_unsafe_fix() {
    let source =
        format!("{READ_HEADER}  Object a = Files.write(p, s.getBytes());\n  Object b = Files.write(p, bytes);\n}}\n");
    assert_eq!(violations("M042", &source), ["6:14 M042"]);
    assert_eq!(fixed("M042", &source), source);
    assert_eq!(
        unsafe_fixed("M042", &source),
        format!("{READ_HEADER}  Object a = Files.writeString(p, s);\n  Object b = Files.write(p, bytes);\n}}\n")
    );
}
