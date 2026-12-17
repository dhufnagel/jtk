//! The helpers of Guava and Apache Commons that M055, M056 and M057 report, with their JDK replacements, the Java
//! version the replacement needs and whether the fix is safe (see [`super::jdk_helpers`]). Without a prefix, the
//! helpers are those of Commons Lang (`lang3` and `lang`) and Collections (`collections4` and `collections`):
//!
//! - Guava `ByteStreams.toByteArray(in)`, Commons `IOUtils.toByteArray(in)`: `in.readAllBytes()`, 9, typed.
//! - Guava `ByteStreams.copy(in, out)`, Commons `IOUtils.copyLarge(in, out)` and `IOUtils.copy(in, out)` (as a
//!   statement): `in.transferTo(out)`, 9 (10 for a `Reader`), typed.
//! - Guava `ByteStreams.exhaust(in)`: `in.transferTo(OutputStream.nullOutputStream())`, 11, safe.
//! - Guava `ByteStreams.skipFully(in, n)`: `in.skipNBytes(n)`, 12, safe.
//! - Guava `ByteStreams.nullOutputStream()`, Commons `NullOutputStream.INSTANCE`: `OutputStream.nullOutputStream()`,
//!   11, unsafe (the JDK stream throws once closed).
//! - Guava `CharStreams.nullWriter()`, Commons `NullWriter.INSTANCE`: `Writer.nullWriter()`, 11, unsafe.
//! - Guava `CharStreams.copy(reader, writer)`: `reader.transferTo(writer)`, 10, typed.
//! - Commons `IOUtils.toString(in, charset)`, `IOUtils.toString(in)`: `new String(in.readAllBytes(), charset)`, 9,
//!   typed (safe for a constant of `StandardCharsets`, also statically imported; not reported for a charset name).
//! - Commons `IOUtils.LINE_SEPARATOR`, Commons Lang `SystemUtils.LINE_SEPARATOR`: `System.lineSeparator()`, 7, safe.
//! - Guava `Files.toByteArray(f)`, `Files.toString(f, cs)`, `Files.readLines(f, cs)`, `Files.write(bytes, f)`,
//!   `Files.write(s, f, cs)`, Commons `FileUtils.readFileToByteArray(f)`, `readFileToString(f, cs)`,
//!   `readLines(f, cs)`: `Files.readAllBytes(f.toPath())`, `readString`, `readAllLines`, `write`, `writeString`,
//!   7 (11 for `readString` and `writeString`), unsafe.
//! - `ObjectUtils.equals(a, b)`, `notEqual(a, b)`, `hashCode(o)`, `toString(o)`, `toString(o, s)`:
//!   `Objects.equals(a, b)`, `!Objects.equals(a, b)`, `Objects.hashCode(o)`, `Objects.toString(o, "")`,
//!   `Objects.toString(o, s)`, 7, safe (typed for `s`, which may be a `Supplier`).
//! - `ObjectUtils.defaultIfNull(o, d)`: `Objects.requireNonNullElse(o, d)`, 9, safe if `d` is not `null` (unsafe for
//!   Commons Lang 2, whose result type is `Object`).
//! - `StringUtils.defaultString(s)`, `defaultString(s, d)`: `Objects.toString(s, "")`, `Objects.toString(s, d)`, 7,
//!   safe.
//! - `StringUtils.isBlank(s)`, `isNotBlank(s)`: `s.isBlank()`, 11; `StringUtils.isEmpty(s)`, `isNotEmpty(s)`,
//!   `CollectionUtils.isEmpty(c)`, `isNotEmpty(c)`, `MapUtils.isEmpty(m)`, `isNotEmpty(m)`: `isEmpty()`, 7; no fix.
//!   The `StringUtils` methods are not reported for an argument known not to be a `String`.
//! - Commons Lang 3 `Validate.notNull(x)`, `Validate.notNull(x, message)`: `Objects.requireNonNull(x)`,
//!   `Objects.requireNonNull(x, message)`, 7, unsafe (the message differs), safe for a literal message without `%`
//!   (Validate formats it).
//! - Commons Lang 3 `CharUtils.compare(a, b)`, `BooleanUtils.compare(a, b)`: `Character.compare(a, b)`,
//!   `Boolean.compare(a, b)`, 7, safe.
//! - `IteratorUtils.emptyIterator()`: `Collections.emptyIterator()`, 7, unsafe (it returns a `ResettableIterator`).
//! - `ComparatorUtils.naturalComparator()`: `Comparator.naturalOrder()`, 8, safe.
//! - Codec `Base64.encodeBase64String(b)`, `encodeBase64(b)`, `encodeBase64URLSafeString(b)`,
//!   `encodeBase64URLSafe(b)`: `Base64.getEncoder().encodeToString(b)`, `encode(b)`,
//!   `Base64.getUrlEncoder().withoutPadding()...`, 8, safe if `b` is not `null`.
//! - Codec `Hex.encodeHexString(b)`, `Hex.encodeHexString(b, true|false)`: `HexFormat.of().formatHex(b)`,
//!   `HexFormat.of().withUpperCase().formatHex(b)`, 17, typed (not a `ByteBuffer`).
//! - Guava `Joiner.on(sep).join(...)`: `String.join(sep, ...)`, 8, typed; not in the table, as it is a chain of
//!   two calls (see [`joiner_fix`]).
//! - `StringUtils.join(x, sep)`: `String.join(sep, x)`, 8, no fix; reported only where `x` is known to hold strings
//!   and `sep` to be a `String` or `char`.
//! - Guava `Strings.repeat(s, n)`: `s.repeat(n)`, 11, safe; `StringUtils.repeat(s, n)`: the same, safe if `s` is a
//!   literal and `n` a literal `>= 0`.
//!
//! "Typed" fixes are safe if the arguments' types are known to select the overload the replacement fits, unsafe if
//! they are not known, and the call is not reported if they are known to select another one.

use super::written_types::{is_type, type_name, written_type};
use crate::lint::Rule;
use crate::lint::declarations::{Declared, declaration};
use crate::lint::names::{imports_member_statically, names_type, qualified_name, simple_name};
use crate::lint::tree::{Context, strip_parens};
use jtk_parser::ast::{K, LitKind, Tree};

pub(super) const STRING: &str = "java.lang.String";
pub(super) const JOINER: &str = "com.google.common.base.Joiner";

const BYTE_STREAMS: &[&str] = &["com.google.common.io.ByteStreams"];
const CHAR_STREAMS: &[&str] = &["com.google.common.io.CharStreams"];
const GUAVA_FILES: &[&str] = &["com.google.common.io.Files"];
const GUAVA_STRINGS: &[&str] = &["com.google.common.base.Strings"];
const IO_UTILS: &[&str] = &["org.apache.commons.io.IOUtils"];
const FILE_UTILS: &[&str] = &["org.apache.commons.io.FileUtils"];
const NULL_OUTPUT_STREAM: &[&str] = &["org.apache.commons.io.output.NullOutputStream"];
const NULL_WRITER: &[&str] = &["org.apache.commons.io.output.NullWriter"];
const OBJECT_UTILS: &[&str] = &["org.apache.commons.lang3.ObjectUtils", "org.apache.commons.lang.ObjectUtils"];
const OBJECT_UTILS_3: &[&str] = &["org.apache.commons.lang3.ObjectUtils"];
/// Commons Lang 2's `defaultIfNull` returns `Object` where `requireNonNullElse` is generic.
const OBJECT_UTILS_2: &[&str] = &["org.apache.commons.lang.ObjectUtils"];
const STRING_UTILS: &[&str] = &["org.apache.commons.lang3.StringUtils", "org.apache.commons.lang.StringUtils"];
const SYSTEM_UTILS: &[&str] = &["org.apache.commons.lang3.SystemUtils", "org.apache.commons.lang.SystemUtils"];
/// Commons Lang 2's `Validate.notNull` throws an `IllegalArgumentException`.
const VALIDATE: &[&str] = &["org.apache.commons.lang3.Validate"];
const CHAR_UTILS: &[&str] = &["org.apache.commons.lang3.CharUtils"];
const BOOLEAN_UTILS: &[&str] = &["org.apache.commons.lang3.BooleanUtils"];
const COLLECTION_UTILS: &[&str] =
    &["org.apache.commons.collections4.CollectionUtils", "org.apache.commons.collections.CollectionUtils"];
const MAP_UTILS: &[&str] = &["org.apache.commons.collections4.MapUtils", "org.apache.commons.collections.MapUtils"];
const ITERATOR_UTILS: &[&str] =
    &["org.apache.commons.collections4.IteratorUtils", "org.apache.commons.collections.IteratorUtils"];
const COMPARATOR_UTILS: &[&str] =
    &["org.apache.commons.collections4.ComparatorUtils", "org.apache.commons.collections.ComparatorUtils"];
const BASE64: &[&str] = &["org.apache.commons.codec.binary.Base64"];
const HEX: &[&str] = &["org.apache.commons.codec.binary.Hex"];

/// Whether and how a violation is fixed.
#[derive(Debug, Clone, Copy)]
pub(super) enum Fix {
    Safe,
    Unsafe,
    /// Reported without a fix, for the reason.
    ReportOnly(&'static str),
    /// Not reported: the arguments select an overload the replacement does not fit.
    Skip,
}

/// How a call's arguments decide the fix.
pub(super) type FixOf = for<'t> fn(&'t [Tree], &'t Tree, &Context<'t>) -> Fix;

/// A static helper method and its replacement.
pub(super) struct Helper {
    pub rule: Rule,
    /// The qualified names of the classes that declare the helper.
    pub owners: &'static [&'static str],
    pub name: &'static str,
    /// The number of arguments.
    pub arity: usize,
    /// The Java version the replacement needs.
    pub java: u32,
    /// The replacement, for the message.
    pub jdk: &'static str,
    /// The replacement, with the placeholders of [`super::jdk_helpers`]'s `expand`.
    pub template: &'static str,
    pub fix: FixOf,
}

/// A constant and its replacement.
pub(super) struct Field {
    pub rule: Rule,
    pub owners: &'static [&'static str],
    pub name: &'static str,
    pub java: u32,
    pub jdk: &'static str,
    pub template: &'static str,
    pub fix: Fix,
}

const NULL: &str = "the JDK method throws on null";

fn safe<'t>(_: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    Fix::Safe
}

fn unsafe_fix<'t>(_: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    Fix::Unsafe
}

/// The helper returns a value for `null` where the JDK method throws.
fn null_tolerant<'t>(_: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    Fix::ReportOnly(NULL)
}

macro_rules! helper {
    (
        $rule:ident $owners:ident . $name:literal / $arity:literal, $java:literal, $jdk:literal, $template:literal,
        $fix:expr
    ) => {
        Helper {
            rule: Rule::$rule,
            owners: $owners,
            name: $name,
            arity: $arity,
            java: $java,
            jdk: $jdk,
            template: $template,
            fix: $fix,
        }
    };
}

pub(super) const HELPERS: &[Helper] = &[
    // M055: IO.
    helper!(IoLibraryHelper BYTE_STREAMS."toByteArray"/1, 9, "InputStream.readAllBytes", "{0r}.readAllBytes()", safe),
    helper!(IoLibraryHelper BYTE_STREAMS."copy"/2, 9, "InputStream.transferTo", "{0r}.transferTo({1})", streams),
    helper!(IoLibraryHelper BYTE_STREAMS."exhaust"/1, 11, "InputStream.transferTo",
        "{0r}.transferTo({java.io.OutputStream}.nullOutputStream())", safe),
    helper!(IoLibraryHelper BYTE_STREAMS."skipFully"/2, 12, "InputStream.skipNBytes", "{0r}.skipNBytes({1})", safe),
    helper!(IoLibraryHelper BYTE_STREAMS."nullOutputStream"/0, 11, "OutputStream.nullOutputStream",
        "{java.io.OutputStream}.nullOutputStream()", unsafe_fix),
    helper!(IoLibraryHelper CHAR_STREAMS."nullWriter"/0, 11, "Writer.nullWriter",
        "{java.io.Writer}.nullWriter()", unsafe_fix),
    helper!(IoLibraryHelper CHAR_STREAMS."copy"/2, 10, "Reader.transferTo", "{0r}.transferTo({1})", readers),
    helper!(IoLibraryHelper IO_UTILS."toByteArray"/1, 9, "InputStream.readAllBytes",
        "{0r}.readAllBytes()", input_stream),
    helper!(IoLibraryHelper IO_UTILS."toString"/1, 9, "InputStream.readAllBytes",
        "new {java.lang.String}({0r}.readAllBytes())", input_stream),
    helper!(IoLibraryHelper IO_UTILS."toString"/2, 9, "InputStream.readAllBytes",
        "new {java.lang.String}({0r}.readAllBytes(), {1})", input_stream_with_charset),
    helper!(IoLibraryHelper IO_UTILS."copy"/2, 9, "InputStream.transferTo", "{0r}.transferTo({1})", statement_streams),
    helper!(IoLibraryHelper IO_UTILS."copyLarge"/2, 9, "InputStream.transferTo", "{0r}.transferTo({1})", streams),
    helper!(IoLibraryHelper GUAVA_FILES."toByteArray"/1, 7, "Files.readAllBytes",
        "{java.nio.file.Files}.readAllBytes({0r}.toPath())", files),
    helper!(IoLibraryHelper GUAVA_FILES."toString"/2, 11, "Files.readString",
        "{java.nio.file.Files}.readString({0r}.toPath(), {1})", files),
    helper!(IoLibraryHelper GUAVA_FILES."readLines"/2, 7, "Files.readAllLines",
        "{java.nio.file.Files}.readAllLines({0r}.toPath(), {1})", files),
    helper!(IoLibraryHelper GUAVA_FILES."write"/2, 7, "Files.write",
        "{java.nio.file.Files}.write({1r}.toPath(), {0})", files),
    helper!(IoLibraryHelper GUAVA_FILES."write"/3, 11, "Files.writeString",
        "{java.nio.file.Files}.writeString({1r}.toPath(), {0}, {2})", files),
    helper!(IoLibraryHelper FILE_UTILS."readFileToByteArray"/1, 7, "Files.readAllBytes",
        "{java.nio.file.Files}.readAllBytes({0r}.toPath())", files),
    helper!(IoLibraryHelper FILE_UTILS."readFileToString"/2, 11, "Files.readString",
        "{java.nio.file.Files}.readString({0r}.toPath(), {1})", files),
    helper!(IoLibraryHelper FILE_UTILS."readLines"/2, 7, "Files.readAllLines",
        "{java.nio.file.Files}.readAllLines({0r}.toPath(), {1})", files),
    // M056: Commons Lang, Collections and Codec.
    helper!(CommonsHelper OBJECT_UTILS."equals"/2, 7, "Objects.equals", "{java.util.Objects}.equals({0..})", safe),
    helper!(CommonsHelper OBJECT_UTILS."notEqual"/2, 7, "Objects.equals", "!{java.util.Objects}.equals({0..})", safe),
    helper!(CommonsHelper OBJECT_UTILS."hashCode"/1, 7, "Objects.hashCode", "{java.util.Objects}.hashCode({0})", safe),
    helper!(CommonsHelper OBJECT_UTILS."toString"/1, 7, "Objects.toString",
        "{java.util.Objects}.toString({0}, \"\")", safe),
    helper!(CommonsHelper OBJECT_UTILS."toString"/2, 7, "Objects.toString",
        "{java.util.Objects}.toString({0..})", string_second),
    helper!(CommonsHelper OBJECT_UTILS_3."defaultIfNull"/2, 9, "Objects.requireNonNullElse",
        "{java.util.Objects}.requireNonNullElse({0..})", default_not_null),
    helper!(CommonsHelper OBJECT_UTILS_2."defaultIfNull"/2, 9, "Objects.requireNonNullElse",
        "{java.util.Objects}.requireNonNullElse({0..})", unsafe_default_not_null),
    helper!(CommonsHelper STRING_UTILS."defaultString"/1, 7, "Objects.toString",
        "{java.util.Objects}.toString({0}, \"\")", safe),
    helper!(CommonsHelper STRING_UTILS."defaultString"/2, 7, "Objects.toString",
        "{java.util.Objects}.toString({0..})", safe),
    helper!(CommonsHelper STRING_UTILS."isBlank"/1, 11, "String.isBlank", "", null_tolerant_string),
    helper!(CommonsHelper STRING_UTILS."isNotBlank"/1, 11, "String.isBlank", "", null_tolerant_string),
    helper!(CommonsHelper STRING_UTILS."isEmpty"/1, 7, "String.isEmpty", "", null_tolerant_string),
    helper!(CommonsHelper STRING_UTILS."isNotEmpty"/1, 7, "String.isEmpty", "", null_tolerant_string),
    helper!(CommonsHelper COLLECTION_UTILS."isEmpty"/1, 7, "Collection.isEmpty", "", null_tolerant),
    helper!(CommonsHelper COLLECTION_UTILS."isNotEmpty"/1, 7, "Collection.isEmpty", "", null_tolerant),
    helper!(CommonsHelper MAP_UTILS."isEmpty"/1, 7, "Map.isEmpty", "", null_tolerant),
    helper!(CommonsHelper MAP_UTILS."isNotEmpty"/1, 7, "Map.isEmpty", "", null_tolerant),
    helper!(CommonsHelper VALIDATE."notNull"/1, 7, "Objects.requireNonNull",
        "{java.util.Objects}.requireNonNull({0})", unsafe_fix),
    helper!(CommonsHelper VALIDATE."notNull"/2, 7, "Objects.requireNonNull",
        "{java.util.Objects}.requireNonNull({0..})", literal_message),
    helper!(CommonsHelper CHAR_UTILS."compare"/2, 7, "Character.compare", "{java.lang.Character}.compare({0..})", safe),
    helper!(CommonsHelper BOOLEAN_UTILS."compare"/2, 7, "Boolean.compare", "{java.lang.Boolean}.compare({0..})", safe),
    helper!(CommonsHelper ITERATOR_UTILS."emptyIterator"/0, 7, "Collections.emptyIterator",
        "{java.util.Collections}.emptyIterator()", unsafe_fix),
    helper!(CommonsHelper COMPARATOR_UTILS."naturalComparator"/0, 8, "Comparator.naturalOrder",
        "{java.util.Comparator}.naturalOrder()", safe),
    helper!(CommonsHelper BASE64."encodeBase64String"/1, 8, "Base64.getEncoder()",
        "{java.util.Base64}.getEncoder().encodeToString({0})", first_not_null),
    helper!(CommonsHelper BASE64."encodeBase64"/1, 8, "Base64.getEncoder()",
        "{java.util.Base64}.getEncoder().encode({0})", first_not_null),
    helper!(CommonsHelper BASE64."encodeBase64URLSafeString"/1, 8, "Base64.getUrlEncoder()",
        "{java.util.Base64}.getUrlEncoder().withoutPadding().encodeToString({0})", first_not_null),
    helper!(CommonsHelper BASE64."encodeBase64URLSafe"/1, 8, "Base64.getUrlEncoder()",
        "{java.util.Base64}.getUrlEncoder().withoutPadding().encode({0})", first_not_null),
    helper!(CommonsHelper HEX."encodeHexString"/1, 17, "HexFormat.formatHex",
        "{java.util.HexFormat}.of().formatHex({0})", bytes),
    helper!(CommonsHelper HEX."encodeHexString"/2, 17, "HexFormat.formatHex",
        "{java.util.HexFormat}.of().formatHex({0})", lower_case_bytes),
    helper!(CommonsHelper HEX."encodeHexString"/2, 17, "HexFormat.formatHex",
        "{java.util.HexFormat}.of().withUpperCase().formatHex({0})", upper_case_bytes),
    // M057: joining and repeating strings.
    helper!(JoinRepeatHelper GUAVA_STRINGS."repeat"/2, 11, "String.repeat", "{0r}.repeat({1})", safe),
    helper!(JoinRepeatHelper STRING_UTILS."repeat"/2, 11, "String.repeat", "{0s}.repeat({1})", literal_repeat),
    helper!(JoinRepeatHelper STRING_UTILS."join"/2, 8, "String.join", "", string_utils_join),
];

pub(super) const FIELDS: &[Field] = &[
    Field {
        rule: Rule::IoLibraryHelper,
        owners: IO_UTILS,
        name: "LINE_SEPARATOR",
        java: 7,
        jdk: "System.lineSeparator",
        template: "{java.lang.System}.lineSeparator()",
        fix: Fix::Safe,
    },
    Field {
        rule: Rule::CommonsHelper,
        owners: SYSTEM_UTILS,
        name: "LINE_SEPARATOR",
        java: 7,
        jdk: "System.lineSeparator",
        template: "{java.lang.System}.lineSeparator()",
        fix: Fix::Safe,
    },
    Field {
        rule: Rule::IoLibraryHelper,
        owners: NULL_OUTPUT_STREAM,
        name: "INSTANCE",
        java: 11,
        jdk: "OutputStream.nullOutputStream",
        template: "{java.io.OutputStream}.nullOutputStream()",
        fix: Fix::Unsafe,
    },
    Field {
        rule: Rule::IoLibraryHelper,
        owners: NULL_OUTPUT_STREAM,
        name: "NULL_OUTPUT_STREAM",
        java: 11,
        jdk: "OutputStream.nullOutputStream",
        template: "{java.io.OutputStream}.nullOutputStream()",
        fix: Fix::Unsafe,
    },
    Field {
        rule: Rule::IoLibraryHelper,
        owners: NULL_WRITER,
        name: "INSTANCE",
        java: 11,
        jdk: "Writer.nullWriter",
        template: "{java.io.Writer}.nullWriter()",
        fix: Fix::Unsafe,
    },
    Field {
        rule: Rule::IoLibraryHelper,
        owners: NULL_WRITER,
        name: "NULL_WRITER",
        java: 11,
        jdk: "Writer.nullWriter",
        template: "{java.io.Writer}.nullWriter()",
        fix: Fix::Unsafe,
    },
];

/// What a known type says about the overload: whether it fits the replacement.
fn fits(type_name: Option<String>, suffix: &str) -> Option<bool> {
    type_name.map(|name| name.ends_with(suffix))
}

/// The fix for types that fit (`Some(true)`), do not fit (`Some(false)`) or are not known (`None`).
fn typed(fits: Option<bool>) -> Fix {
    match fits {
        Some(true) => Fix::Safe,
        Some(false) => Fix::Skip,
        None => Fix::Unsafe,
    }
}

/// Both known, all fit; one known not to fit, no fit; otherwise unknown.
fn all(fits: &[Option<bool>]) -> Option<bool> {
    if fits.contains(&Some(false)) {
        Some(false)
    } else if fits.iter().all(|f| *f == Some(true)) {
        Some(true)
    } else {
        None
    }
}

fn input_stream<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    typed(fits(type_name(&args[0], call, context), "InputStream"))
}

/// `(InputStream, Charset)`, not `(InputStream, String)`: `new String(bytes, name)` throws a checked exception. Safe
/// only for a constant of `StandardCharsets`: `IOUtils` takes a `null` charset for the default one.
fn input_stream_with_charset<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let unit = context.ancestors[0];
    let charset = if is_standard_charset(&args[1], call, context) {
        Some(true)
    } else if written_type(&args[1], call, context).is_some_and(|t| t.is(STRING, unit)) {
        Some(false)
    } else {
        None
    };
    typed(all(&[fits(type_name(&args[0], call, context), "InputStream"), charset]))
}

const STANDARD_CHARSETS: &str = "java.nio.charset.StandardCharsets";

/// Whether the expression is a constant of `StandardCharsets`, a `Charset` that is never `null`: `UTF_8` qualified
/// by the class, or statically imported and not shadowed by a variable.
fn is_standard_charset<'t>(arg: &'t Tree, call: &'t Tree, context: &Context<'t>) -> bool {
    let unit = context.ancestors[0];
    match &strip_parens(arg).kind {
        K::MemberSelect { expr, .. } => names_type(expr, STANDARD_CHARSETS, unit),
        K::Ident(name) => {
            imports_member_statically(unit, STANDARD_CHARSETS, name)
                && declaration(call, &context.ancestors, name, context).is_none()
        }
        _ => false,
    }
}

/// `(InputStream, OutputStream)`, or from Java 10 `(Reader, Writer)`.
fn streams<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let from = type_name(&args[0], call, context);
    let to = type_name(&args[1], call, context);
    let readers = all(&[fits(from.clone(), "Reader"), fits(to.clone(), "Writer")]);
    if readers == Some(true) {
        return if context.java_version.is_none_or(|v| v >= 10) { Fix::Safe } else { Fix::Skip };
    }
    typed(all(&[fits(from, "InputStream"), fits(to, "OutputStream")]))
}

/// `(Reader, Writer)`: Guava's `CharStreams.copy` takes any `Readable` and `Appendable`.
fn readers<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let from = fits(type_name(&args[0], call, context), "Reader");
    typed(all(&[from, fits(type_name(&args[1], call, context), "Writer")]))
}

/// Like [`streams`], for `IOUtils.copy`, which returns an `int` where `transferTo` returns a `long`.
fn statement_streams<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    match streams(args, call, context) {
        Fix::Skip => Fix::Skip,
        _ if !matches!(context.parent().map(|p| &p.kind), Some(K::ExprStmt(_))) => {
            Fix::ReportOnly("IOUtils.copy returns an int, transferTo a long")
        }
        fix => fix,
    }
}

/// Whether the expression is known to be a `String`.
fn is_string<'t>(arg: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<bool> {
    Some(written_type(arg, call, context)?.is(STRING, context.ancestors[0]))
}

/// The NIO methods throw other exceptions (`NoSuchFileException` instead of `FileNotFoundException`) and report
/// malformed input that the helpers replace. A charset given by name does not fit the NIO methods.
fn files<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let charset_name = args.len() > 1 && is_string(&args[args.len() - 1], call, context) == Some(true);
    if charset_name { Fix::Skip } else { Fix::Unsafe }
}

/// `ObjectUtils.toString(o, String)`, not the `Supplier` overload of Commons Lang 3.11.
fn string_second<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    if matches!(strip_parens(&args[1]).kind, K::Lambda { .. } | K::MemberRef { .. }) {
        return Fix::Skip;
    }
    typed(is_string(&args[1], call, context))
}

/// `Validate.notNull(x, message)` formats the message (as `String.format(message)` before Commons Lang 3.13), so
/// the fix is safe for a literal message without `%`.
fn literal_message<'t>(args: &'t [Tree], _: &'t Tree, context: &Context<'t>) -> Fix {
    let literal = matches!(strip_parens(&args[1]).kind, K::Literal(LitKind::String));
    if literal && !context.source(&args[1]).contains('%') { Fix::Safe } else { Fix::Unsafe }
}

/// The `StringUtils` methods on a `CharSequence`: the JDK has `isBlank` and (before Java 15) `isEmpty` only for a
/// `String`, so calls on another known type are not reported.
fn null_tolerant_string<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    if is_string(&args[0], call, context) == Some(false) { Fix::Skip } else { Fix::ReportOnly(NULL) }
}

/// Whether the expression is never `null`: a literal other than `null`, a `new` expression or a concatenation.
fn is_not_null(arg: &Tree) -> bool {
    match &strip_parens(arg).kind {
        K::Literal(kind) => *kind != LitKind::Null,
        K::NewClass { .. } | K::NewArray { .. } => true,
        K::Binary { op, .. } => op == "+",
        _ => false,
    }
}

fn first_not_null<'t>(args: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    if is_not_null(&args[0]) { Fix::Safe } else { Fix::ReportOnly(NULL) }
}

const NULL_DEFAULT: &str = "Objects.requireNonNullElse throws on a null default";

/// `requireNonNullElse` throws if the default is `null` too, where `defaultIfNull` returns `null`.
fn default_not_null<'t>(args: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    if is_not_null(&args[1]) { Fix::Safe } else { Fix::ReportOnly(NULL_DEFAULT) }
}

/// Like [`default_not_null`], unsafe for Commons Lang 2, whose result type `Object` may select another overload of
/// an enclosing call than the generic `requireNonNullElse`.
fn unsafe_default_not_null<'t>(args: &'t [Tree], _: &'t Tree, _: &Context<'t>) -> Fix {
    if is_not_null(&args[1]) { Fix::Unsafe } else { Fix::ReportOnly(NULL_DEFAULT) }
}

/// `Hex.encodeHexString(byte[])`, not `(ByteBuffer)`.
fn bytes<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    typed(type_name(&args[0], call, context).map(|name| name == "byte[]"))
}

fn lower_case_bytes<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    case_bytes(args, call, context, "true")
}

fn upper_case_bytes<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    case_bytes(args, call, context, "false")
}

/// `Hex.encodeHexString(bytes, toLowerCase)` with the literal `toLowerCase`; other flags are not reported.
fn case_bytes<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>, flag: &str) -> Fix {
    if context.source(strip_parens(&args[1])) != flag {
        return Fix::Skip;
    }
    bytes(args, call, context)
}

/// `StringUtils.repeat` returns `null` for `null` and `""` for a negative count, where `String.repeat` throws.
fn literal_repeat<'t>(args: &'t [Tree], _: &'t Tree, context: &Context<'t>) -> Fix {
    let string = matches!(strip_parens(&args[0]).kind, K::Literal(LitKind::String | LitKind::Char));
    let count = matches!(args[1].kind, K::Literal(LitKind::Int)) && !context.source(&args[1]).starts_with('-');
    if string && count { Fix::Safe } else { Fix::ReportOnly("String.repeat throws on null and on a negative count") }
}

/// Whether the separator is known to be a `String` or a `char`.
fn is_separator<'t>(separator: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<bool> {
    let ty = written_type(separator, call, context)?;
    Some(ty.is(STRING, context.ancestors[0]) || ty.simple_name().as_deref() == Some("char"))
}

/// `StringUtils.join(strings, separator)` where the elements are known to be strings; its other overloads
/// (`Iterator`, primitive arrays, elements of other types, the concatenation `join(a, b)`) have no `String.join`
/// counterpart and are not reported.
fn string_utils_join<'t>(args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let strings = string_elements(&args[0], call, context) == Some(true);
    if strings && is_separator(&args[1], call, context) == Some(true) {
        Fix::ReportOnly("String.join throws on null and writes null elements as \"null\"")
    } else {
        Fix::Skip
    }
}

/// `Joiner.on(separator).join(...)`: safe if the separator is a `String` or `char` and the elements are strings
/// (a collection or array of `String` or `CharSequence`, or `String` arguments), unsafe if a type is not known.
pub(super) fn joiner_fix<'t>(separator: &'t Tree, args: &'t [Tree], call: &'t Tree, context: &Context<'t>) -> Fix {
    let separator = is_separator(separator, call, context);
    let elements = match args {
        [single] => string_elements(single, call, context),
        _ => all(&args.iter().map(|arg| is_string(arg, call, context)).collect::<Vec<_>>()),
    };
    typed(all(&[separator, elements]))
}

/// Whether the expression is known to hold strings: a new array or a variable declared as a collection or array of
/// `String` or `CharSequence`. `None` if its type is not known.
fn string_elements<'t>(arg: &'t Tree, call: &'t Tree, context: &Context<'t>) -> Option<bool> {
    let unit = context.ancestors[0];
    let is_string = |ty: &Tree| is_type(ty, STRING, unit) || is_type(ty, "java.lang.CharSequence", unit);
    if let K::NewArray { elem: Some(elem), dims, .. } = &strip_parens(arg).kind {
        return Some(dims.len() <= 1 && is_string(elem));
    }
    let K::Ident(name) = &strip_parens(arg).kind else { return None };
    let Declared::Var(var) = declaration(call, &context.ancestors, name, context)? else { return Some(false) };
    let ty = var.ty.as_deref()?;
    match &ty.kind {
        K::ArrayType { elem, dims } => Some(dims.len() == 1 && is_string(elem)),
        K::Parameterized { base, args } => {
            let base = qualified_name(base)?;
            let collection = ["List", "Set", "Collection", "Iterable", "Queue", "Deque"]
                .iter()
                .any(|c| simple_name(&base).ends_with(c));
            Some(collection && matches!(args.as_slice(), [element] if is_string(element)))
        }
        _ => Some(false),
    }
}
