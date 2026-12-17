//! Tests of M055, M056 and M057: JDK methods instead of the helpers of Guava and Apache Commons.

mod common;

use common::*;

#[test]
fn guava_strings_repeat_becomes_string_repeat() {
    let source = r#"import com.google.common.base.Strings;
class A {
    String f(String s, int n) {
        return Strings.repeat(s, n) + Strings.repeat(s + "-", 2);
    }
}
"#;
    assert_eq!(violations("M057", source), ["4:16 M057", "4:39 M057"]);
    let expected = r#"import com.google.common.base.Strings;
class A {
    String f(String s, int n) {
        return s.repeat(n) + (s + "-").repeat(2);
    }
}
"#;
    assert_eq!(fixed("M057", source), expected);
    assert_eq!(fixed("M057", expected), expected);
}

#[test]
fn io_utils_to_byte_array_depends_on_the_argument_type() {
    let source = r#"import java.io.*;
import org.apache.commons.io.IOUtils;
class A {
    void f(InputStream in, Reader reader) throws IOException {
        g(IOUtils.toByteArray(in));
        g(IOUtils.toByteArray(new FileInputStream("a")));
        g(IOUtils.toByteArray(reader));
        g(IOUtils.toByteArray(open()));
    }
}
"#;
    assert_eq!(violations("M055", source), ["5:11 M055", "6:11 M055", "8:11 M055"]);
    let safe = source
        .replace("IOUtils.toByteArray(in)", "in.readAllBytes()")
        .replace(r#"IOUtils.toByteArray(new FileInputStream("a"))"#, r#"new FileInputStream("a").readAllBytes()"#);
    assert_eq!(fixed("M055", source), safe);
    assert_eq!(unsafe_fixed("M055", source), safe.replace("IOUtils.toByteArray(open())", "open().readAllBytes()"));
}

#[test]
fn io_utils_to_string_needs_a_charset_object() {
    let source = r#"import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import org.apache.commons.io.IOUtils;
class A {
    void f(InputStream in) throws Exception {
        g(IOUtils.toString(in, StandardCharsets.UTF_8));
        g(IOUtils.toString(in, "UTF-8"));
        g(IOUtils.toString(in));
    }
}
"#;
    assert_eq!(violations("M055", source), ["6:11 M055", "8:11 M055"]);
    let expected = source
        .replace(
            "IOUtils.toString(in, StandardCharsets.UTF_8)",
            "new String(in.readAllBytes(), StandardCharsets.UTF_8)",
        )
        .replace("IOUtils.toString(in))", "new String(in.readAllBytes()))");
    assert_eq!(fixed("M055", source), expected);
}

#[test]
fn copy_becomes_transfer_to() {
    let source = r#"import com.google.common.io.ByteStreams;
import java.io.*;
import org.apache.commons.io.IOUtils;
class A {
    void f(InputStream in, OutputStream out, Reader r, Writer w) throws IOException {
        ByteStreams.copy(in, out);
        IOUtils.copy(in, out);
        int n = IOUtils.copy(in, out);
        long m = IOUtils.copyLarge(r, w);
    }
}
"#;
    assert_eq!(violations("M055", source), ["6:9 M055", "7:9 M055", "8:17 M055", "9:18 M055"]);
    assert_eq!(
        messages("M055", source)[2],
        "IOUtils.copy instead of InputStream.transferTo (not fixed: IOUtils.copy returns an int, transferTo a long)"
    );
    let expected = source
        .replace("ByteStreams.copy(in, out)", "in.transferTo(out)")
        .replace("        IOUtils.copy(in, out);", "        in.transferTo(out);")
        .replace("IOUtils.copyLarge(r, w)", "r.transferTo(w)");
    assert_eq!(fixed("M055", source), expected);
    // `Reader.transferTo` needs Java 10.
    assert_eq!(violations_in_java("M055", 9, source), ["6:9 M055", "7:9 M055", "8:17 M055"]);
}

#[test]
fn guava_files_become_nio_files_with_an_unsafe_fix() {
    let source = r#"import com.google.common.io.Files;
import java.io.File;
import java.nio.charset.Charset;
class A {
    void f(File file, Charset cs) throws Exception {
        g(Files.toByteArray(file));
        g(Files.toString(new File("a"), cs));
        g(Files.readLines(file, "UTF-8"));
    }
}
"#;
    assert_eq!(violations("M055", source), ["6:11 M055", "7:11 M055"]);
    assert_eq!(fixed("M055", source), source);
    let expected =
        source.replace("Files.toByteArray(file)", "java.nio.file.Files.readAllBytes(file.toPath())").replace(
            r#"Files.toString(new File("a"), cs)"#,
            r#"java.nio.file.Files.readString(new File("a").toPath(), cs)"#,
        );
    assert_eq!(unsafe_fixed("M055", source), expected);
    assert_eq!(violations_in_java("M055", 8, source), ["6:11 M055"]);
}

#[test]
fn commons_file_utils_import_nio_files() {
    let source = r#"import java.io.File;
import org.apache.commons.io.FileUtils;
class A {
    byte[] f(File file) throws Exception {
        return FileUtils.readFileToByteArray(file);
    }
}
"#;
    let expected = r#"import java.io.File;
import java.nio.file.Files;
import org.apache.commons.io.FileUtils;
class A {
    byte[] f(File file) throws Exception {
        return Files.readAllBytes(file.toPath());
    }
}
"#;
    assert_eq!(unsafe_fixed("M055", source), expected);
}

#[test]
fn line_separator_constants_become_system_line_separator() {
    let source = r#"import org.apache.commons.io.IOUtils;
import org.apache.commons.lang3.SystemUtils;
class A {
    String a = IOUtils.LINE_SEPARATOR;
    String b = SystemUtils.LINE_SEPARATOR;
    String c = org.apache.commons.io.IOUtils.LINE_SEPARATOR;
}
"#;
    assert_eq!(violations("M055,M056", source), ["4:16 M055", "5:16 M056", "6:16 M055"]);
    let expected = r#"import org.apache.commons.io.IOUtils;
import org.apache.commons.lang3.SystemUtils;
class A {
    String a = System.lineSeparator();
    String b = System.lineSeparator();
    String c = System.lineSeparator();
}
"#;
    assert_eq!(fixed("M055,M056", source), expected);
}

#[test]
fn object_utils_become_objects() {
    let source = r#"import org.apache.commons.lang3.ObjectUtils;
import org.apache.commons.lang3.StringUtils;
class A {
    void f(Object a, Object b, String s) {
        g(ObjectUtils.equals(a, b));
        g(ObjectUtils.notEqual(a, b));
        g(ObjectUtils.hashCode(a));
        g(ObjectUtils.toString(a));
        g(ObjectUtils.toString(a, s));
        g(ObjectUtils.toString(a, () -> s));
        g(StringUtils.defaultString(s));
        g(ObjectUtils.defaultIfNull(s, "x"));
        g(ObjectUtils.defaultIfNull(s, s));
    }
}
"#;
    let expected = r#"import java.util.Objects;
import org.apache.commons.lang3.ObjectUtils;
import org.apache.commons.lang3.StringUtils;
class A {
    void f(Object a, Object b, String s) {
        g(Objects.equals(a, b));
        g(!Objects.equals(a, b));
        g(Objects.hashCode(a));
        g(Objects.toString(a, ""));
        g(Objects.toString(a, s));
        g(ObjectUtils.toString(a, () -> s));
        g(Objects.toString(s, ""));
        g(Objects.requireNonNullElse(s, "x"));
        g(ObjectUtils.defaultIfNull(s, s));
    }
}
"#;
    assert_eq!(lines_of("M056", source), [5, 6, 7, 8, 9, 11, 12, 13]);
    assert_eq!(fixed("M056", source), expected);
    assert_eq!(fixed("M056", expected), expected);
    // `requireNonNullElse` needs Java 9.
    assert_eq!(lines_of_in_java("M056", 8, source), [5, 6, 7, 8, 9, 11]);
}

#[test]
fn null_tolerant_helpers_are_reported_without_fix() {
    let source = r#"import static org.apache.commons.lang3.StringUtils.isBlank;
import org.apache.commons.collections4.CollectionUtils;
import org.apache.commons.lang3.StringUtils;
import java.util.List;
class A {
    boolean f(String s, List<String> l) {
        return isBlank(s) || StringUtils.isNotEmpty(s) || CollectionUtils.isEmpty(l);
    }
}
"#;
    assert_eq!(
        messages("M056", source),
        [
            "StringUtils.isBlank instead of String.isBlank (not fixed: the JDK method throws on null)",
            "StringUtils.isNotEmpty instead of String.isEmpty (not fixed: the JDK method throws on null)",
            "CollectionUtils.isEmpty instead of Collection.isEmpty (not fixed: the JDK method throws on null)",
        ]
    );
    assert_eq!(unsafe_fixed("M056", source), source);
    // `String.isBlank` needs Java 11.
    assert_eq!(lines_of_in_java("M056", 10, source), [7, 7]);
}

#[test]
fn static_imports_on_demand_count_unless_the_file_declares_the_method() {
    let source = r#"import static org.apache.commons.lang3.StringUtils.*;
class A {
    boolean f(String s) { return isBlank(s); }
}
"#;
    assert_eq!(lines_of("M056", source), [3]);
    let source = r#"import static org.apache.commons.lang3.StringUtils.*;
class A {
    boolean f(String s) { return isBlank(s); }
    boolean isBlank(String s) { return false; }
}
"#;
    assert_eq!(lines_of("M056", source), Vec::<usize>::new());
}

#[test]
fn validate_not_null_of_commons_lang_3_only() {
    let source = r#"import org.apache.commons.lang3.Validate;
class A {
    void f(Object a) {
        Validate.notNull(a, "a");
        Validate.notNull(a);
        Validate.notNull(a, "a %s", 1);
        org.apache.commons.lang.Validate.notNull(a);
    }
}
"#;
    assert_eq!(lines_of("M056", source), [4, 5]);
    let safe = source.replace(r#"Validate.notNull(a, "a");"#, r#"Objects.requireNonNull(a, "a");"#).replace(
        "import org.apache.commons.lang3.Validate;",
        "import java.util.Objects;\nimport org.apache.commons.lang3.Validate;",
    );
    assert_eq!(fixed("M056", source), safe);
    assert_eq!(
        unsafe_fixed("M056", source),
        safe.replace("        Validate.notNull(a);", "        Objects.requireNonNull(a);")
    );
}

#[test]
fn codec_base64_becomes_java_util_base64_for_non_null_arguments() {
    let source = r#"import org.apache.commons.codec.binary.Base64;
class A {
    void f(byte[] b, String s) {
        g(Base64.encodeBase64String(b));
        g(Base64.encodeBase64URLSafeString(new byte[] {1}));
        g(Base64.encodeBase64(s.getBytes()));
    }
}
"#;
    assert_eq!(lines_of("M056", source), [4, 5, 6]);
    let expected = source.replace(
        "Base64.encodeBase64URLSafeString(new byte[] {1})",
        "java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(new byte[] {1})",
    );
    assert_eq!(unsafe_fixed("M056", source), expected);
}

#[test]
fn codec_hex_needs_java_17_and_a_byte_array() {
    let source = r#"import org.apache.commons.codec.binary.Hex;
import java.nio.ByteBuffer;
class A {
    void f(byte[] b, ByteBuffer buffer, boolean lower) {
        g(Hex.encodeHexString(b));
        g(Hex.encodeHexString(b, false));
        g(Hex.encodeHexString(b, lower));
        g(Hex.encodeHexString(buffer));
        g(Hex.encodeHexString(digest()));
    }
}
"#;
    assert_eq!(lines_of("M056", source), [5, 6, 9]);
    assert_eq!(lines_of_in_java("M056", 16, source), Vec::<usize>::new());
    let expected = r#"import java.util.HexFormat;
import org.apache.commons.codec.binary.Hex;
import java.nio.ByteBuffer;
class A {
    void f(byte[] b, ByteBuffer buffer, boolean lower) {
        g(HexFormat.of().formatHex(b));
        g(HexFormat.of().withUpperCase().formatHex(b));
        g(Hex.encodeHexString(b, lower));
        g(Hex.encodeHexString(buffer));
        g(Hex.encodeHexString(digest()));
    }
}
"#;
    assert_eq!(fixed("M056", source), expected);
}

#[test]
fn joiner_becomes_string_join() {
    let source = r#"import com.google.common.base.Joiner;
import java.util.List;
class A {
    void f(List<String> names, List<Integer> numbers, String[] array, String a, Object o) {
        g(Joiner.on(", ").join(names));
        g(Joiner.on(',').join(array));
        g(Joiner.on("-").join(a, "b"));
        g(Joiner.on(", ").join(numbers));
        g(Joiner.on(", ").join(items()));
        g(Joiner.on(", ").skipNulls().join(names));
    }
}
"#;
    assert_eq!(lines_of("M057", source), [5, 6, 7, 9]);
    let safe = source
        .replace(r#"Joiner.on(", ").join(names)"#, r#"String.join(", ", names)"#)
        .replace("Joiner.on(',').join(array)", r#"String.join(",", array)"#)
        .replace(r#"Joiner.on("-").join(a, "b")"#, r#"String.join("-", a, "b")"#);
    assert_eq!(fixed("M057", source), safe);
    assert_eq!(
        unsafe_fixed("M057", source),
        safe.replace(r#"Joiner.on(", ").join(items())"#, r#"String.join(", ", items())"#)
    );
    assert_eq!(lines_of_in_java("M057", 7, source), Vec::<usize>::new());
}

#[test]
fn string_utils_join_and_repeat() {
    let source = r#"import org.apache.commons.lang3.StringUtils;
import java.util.List;
class A {
    void f(List<String> names, String a, String b, int n) {
        g(StringUtils.join(names, ", "));
        g(StringUtils.join(a, b));
        g(StringUtils.repeat("-", 80));
        g(StringUtils.repeat('=', 3));
        g(StringUtils.repeat(a, n));
        g(StringUtils.repeat("-", -1));
    }
}
"#;
    assert_eq!(lines_of("M057", source), [5, 7, 8, 9, 10]);
    let expected = source
        .replace(r#"StringUtils.repeat("-", 80)"#, r#""-".repeat(80)"#)
        .replace("StringUtils.repeat('=', 3)", r#""=".repeat(3)"#);
    assert_eq!(unsafe_fixed("M057", source), expected);
    assert_eq!(lines_of_in_java("M057", 10, source), [5]);
}

#[test]
fn comments_and_type_arguments_prevent_the_fix() {
    let source = r#"import org.apache.commons.lang3.ObjectUtils;
class A {
    void f(Object a, Object b) {
        g(ObjectUtils.equals(/* first */ a, b));
        g(ObjectUtils./* name */equals(a, b));
        g(ObjectUtils.<Object>defaultIfNull(a, "x"));
    }
}
"#;
    assert_eq!(lines_of("M056", source), [4, 5, 6]);
    assert_eq!(fixed("M056", source), source);
}

#[test]
fn other_classes_of_the_same_name_are_not_reported() {
    let source = r#"import com.example.IOUtils;
import com.example.StringUtils;
class A {
    void f(java.io.InputStream in, String s) throws Exception {
        g(IOUtils.toByteArray(in));
        g(StringUtils.isBlank(s));
        g(org.apache.commons.lang3.StringUtils.isBlank(s));
    }
}
"#;
    assert_eq!(violations("M055,M056,M057", source), ["7:11 M056"]);
}

#[test]
fn the_type_of_a_var_comes_from_its_initializer() {
    let source = r#"import org.apache.commons.codec.binary.Hex;
class A {
    String f() {
        var bytes = new byte[32];
        return Hex.encodeHexString(bytes);
    }
}
"#;
    let expected = source
        .replace("Hex.encodeHexString(bytes)", "HexFormat.of().formatHex(bytes)")
        .replace("import org.apache", "import java.util.HexFormat;\nimport org.apache");
    assert_eq!(fixed("M056", source), expected);
}

#[test]
fn io_utils_to_string_is_safe_only_for_standard_charsets() {
    let source = r#"import static java.nio.charset.StandardCharsets.UTF_8;
import java.io.InputStream;
import java.nio.charset.Charset;
import org.apache.commons.io.IOUtils;
class A {
    void f(InputStream in, Charset cs) throws Exception {
        g(IOUtils.toString(in, UTF_8));
        g(IOUtils.toString(in, cs));
    }
}
"#;
    let safe = source.replace("IOUtils.toString(in, UTF_8)", "new String(in.readAllBytes(), UTF_8)");
    assert_eq!(fixed("M055", source), safe);
    assert_eq!(
        unsafe_fixed("M055", source),
        safe.replace("IOUtils.toString(in, cs)", "new String(in.readAllBytes(), cs)")
    );
}

#[test]
fn validate_formats_its_message_and_empty_iterator_has_another_type() {
    let source = r#"import org.apache.commons.collections4.IteratorUtils;
import org.apache.commons.lang3.Validate;
class A {
    void f(Object a) {
        Validate.notNull(a, "100%");
        g(IteratorUtils.emptyIterator());
    }
}
"#;
    assert_eq!(lines_of("M056", source), [5, 6]);
    assert_eq!(fixed("M056", source), source);
}

#[test]
fn overloads_without_a_jdk_counterpart_are_not_reported() {
    let source = r#"import org.apache.commons.lang3.StringUtils;
import java.util.Iterator;
import java.util.List;
class A {
    void f(Iterator<String> it, List<Integer> numbers, int[] ints, StringBuilder b, String s) {
        g(StringUtils.join(it, ","));
        g(StringUtils.join(numbers, ","));
        g(StringUtils.join(ints, ','));
        g(StringUtils.join(name(), "-"));
        g(StringUtils.isBlank(b));
        g(StringUtils.isBlank(s));
    }
}
"#;
    assert_eq!(lines_of("M056,M057", source), [11]);
}

#[test]
fn a_class_of_the_file_named_string_is_no_java_lang_string() {
    let source = r#"import com.google.common.base.Joiner;
import java.util.List;
class A {
    class String {}
    void f(List<String> names) {
        g(Joiner.on(", ").join(names));
    }
}
"#;
    assert_eq!(fixed("M057", source), source);
}
