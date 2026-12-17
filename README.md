# jtk

jtk is a Java toolkit written in Rust. Its formatter is a rewrite of
[palantir-java-format](https://github.com/palantir/palantir-java-format) with byte-identical output, limited to formatting
Java source code. No IDE, Gradle or Spotless plugins.

It ports the original pipeline closely:

| Module | Ported from |
|---|---|
| `input.rs` | `JavaInput`, `JavacTokens` (on jtk-parser's lexer instead of javac's) |
| [`crates/jtk-parser`](crates/jtk-parser) | – (a hand-written lexer and recursive-descent parser that builds a javac-shaped AST) |
| `visitor.rs` | `JavaInputAstVisitor`, `Java14InputAstVisitor`, `Java21InputAstVisitor`, `TypeNameClassifier` |
| `ops.rs` | `OpsBuilder` |
| `doc.rs` | `doc/*` (`Level`, `Break`, `State`, …): the line-breaking algorithm |
| `output.rs` | `JavaOutput` |
| `comments.rs` | `JavaCommentsHelper` |
| `modifiers.rs` | `ModifierOrderer` |
| `string_wrapper.rs` | `StringWrapper` (long string reflow, text block indentation) |
| `imports.rs` | `ImportOrderer` (Palantir/Google order), `RemoveUnusedImports` |
| `javadoc.rs` | `javadoc/*` (`JavadocFormatter`, `JavadocLexer`, `JavadocWriter`) |

## Usage

```sh
cargo build --release
./target/release/jtk src                        # fix, format in place, and report the remaining violations
./target/release/jtk format Foo.java Bar.java   # print formatted sources
./target/release/jtk format -i src/**/*.java    # format in place
./target/release/jtk format - < Foo.java        # stdin to stdout
./target/release/jtk format --dry-run --set-exit-if-changed src/**/*.java   # CI check
```

`jtk` without a command does everything that can be done automatically: it applies the safe fixes of the selected
rules (including the Eclipse save actions of the default set), formats the files in place and prints the violations
that remain; it exits with 1 if there are any. `jtk format` is the formatter alone, with the command line of
palantir-java-format.

The command line is compatible with the original's (`--help` lists all options): `-i`, `-`, `--assume-filename`,
`--fix-imports-only`, `--skip-sorting-imports`, `--skip-removing-unused-imports`, `--skip-reflowing-long-strings`,
`--format-javadoc`,
`--dry-run`, `--set-exit-if-changed`, `--lines`, `--character-ranges`, `--offset`/`--length`,
`--output-replacements`, `--version` and `@argfile`. Like the original, it formats, removes unused imports, sorts
imports and reflows long strings, and processes files in parallel.

An extension for Visual Studio Code is in [`editors/vscode`](editors/vscode). It runs `jtk lsp`, a language server
that other editors (IntelliJ with LSP4IJ, Neovim, Zed, ...) can use too: it reports the lint violations of open files,
offers their fixes, suppression comments and `source.fixAll.jtk` as code actions, and formats documents and ranges.
The nearest `jtk.toml` applies; the client's initialization options `sortImports`, `removeUnusedImports`,
`reflowLongStrings`, `formatJavadoc` and `unsafeFixes` (all optional) set the rest.

Differences from the original command line:

- Only the Palantir style exists. `--palantir` is accepted and implied; `--aosp` is rejected. (The original uses the
  Google style unless `--palantir` is given.)
- Syntax error messages come from this port's parser, not javac (same `file:line:column: error:` shape).
- `--format-javadoc` is an addition: the original offers javadoc formatting only through its Java API (and plugins
  built on it), not on the command line.
- `--config FILE` is an addition: the `[format]` settings of a `jtk.toml` (see [Configuration](#configuration)) apply,
  from the given file or the nearest one in each file's directory or above.
- As in the original, usage errors (unknown flags, missing files, conflicting options) print the usage and exit with
  status 0.

## Linter (in development)

```sh
./target/release/jtk lint src                  # file:line:column: CODE message; exit 1 on violations, 2 on usage errors
./target/release/jtk check src                 # CI: unformatted files and violations, changes nothing
./target/release/jtk --unsafe-fixes src        # also apply the unsafe fixes
```

`jtk lint` checks what the formatter leaves alone. The rules come from Checkstyle, PMD, Error Prone, the Eclipse
save actions and further tools (IntelliJ inspections, Picnic, Baseline, NetBeans, ...); [docs/regel-analyse.md](docs/regel-analyse.md) lists them all, [docs/regel-erweiterung.md](docs/regel-erweiterung.md) the rules from further tools. Without `--select`, the default set
runs, chosen for few false alarms:

| Codes | Rules |
|---|---|
| `B001`–`B004`, `B007`, `B009`–`B011`, `B014`–`B017`, `B019`, `B030` | likely bugs: equals/hashCode, empty catch, fall-through, `==` on strings, null checks, unclear operator precedence (`a && b \|\| c`), ... |
| `B026`, `B027` | unused local variables, private fields and methods |
| `S001`–`S003`, `S006`–`S008` | simplifications: braces, boolean expressions, parentheses, semicolons, modifiers |
| `M001`, `M002`, `M004`, `M006`, `M007`, `M009`, `M010` | modernizations and Eclipse save actions: `instanceof` patterns (Java 16), switch rules (Java 14), diamond operator (Java 7), `var` (Java 10), enhanced `for`, text blocks (Java 15), multi-catch (Java 7) |
| `N001`–`N012` | naming conventions, with Checkstyle's default formats |
| `B035`–`B286` (20 rules) | from Error Prone, PMD, IntelliJ and others: comparisons with NaN or `compareTo == 1`, constant overflow, `^` as power, `(int) Math.random()`, invalid regular expressions, `YYYY` date patterns, exceptions created but not thrown, `throw null`, `throw new RuntimeException(...)`, ... |
| `S028`–`S137` (11 rules), `M043` | `extends Object`, duplicate `throws`, static access via instance, unnecessary `break`/`continue`, unused labels, `!(a == b)`, `size() == 0`, `new T[] {...}` in initializers, `Path.of` (Java 11) |
| `A044`, `A059`, `N015` | `protected` in final classes, public static arrays, methods named like their class |
| `T001`–`T062` (13 rules) | tests: JUnit 4/5 tests that do not run, mixed JUnit versions, swallowed or swapped assertions, simpler JUnit and AssertJ assertions, Mockito misuse |
| `L002`–`L009` | logging: foreign logger class, placeholder count, exception not last, guard level (placeholder count and exception position also for JBoss Logging and Quarkus's `Log`, per format style) |
| `K001`–`K058` (13 rules) | concurrency: `Thread.run()`, threads never started, `wait()` outside loops, locks without `try`/`finally`, `synchronized` on non-final fields or boxed values, static formatters, ... |
| `V008`, `V014` | hard-coded crypto keys, Unicode bidi control characters |
| `A020`, `A101`, `B148`, `B174`, `L008`, `S030`, `S155` | issues SonarQube also reports: public constructors of abstract classes, commented-out code, `now()` without time zone, `return null` for collections, concatenated log messages, unnecessary default constructors, `collect(Collectors.toList())` (Java 16) |
| `A065`, `E007`, `E008`, `J001`, `L012`, `M038`, `R001`, `R004`, `S165`, `S188`, `S189`, `T006` | from GitHub issues: methods that always return the same constant, `catch` clauses that only rethrow the caught exception (fix removes them), exceptions wrapped in a new instance of the same type, JPA enum attributes persisted by their ordinal (without `@Enumerated(EnumType.STRING)`), unescaped `'` in `MessageFormat` patterns of JBoss Logging and Quarkus `Log.infov(...)` calls, `"...".formatted` instead of `String.format` (Java 15), `@NotNull`/`@NotEmpty` on REST path parameters, `@QueryParam`, `@PathParam`, `@HeaderParam` and the like instead of `@RestQuery`, `@RestPath`, `@RestHeader`, ... in files that import from Quarkus REST, `opt.get()` in a lambda of `opt.map(...)` and the like, record accessors that only return their component, `Stream.of(a, b)` instead of `Arrays.stream(new T[] {a, b})` or `Arrays.asList(a, b).stream()`, `public` or `protected` JUnit 5 test classes, `@Nested` classes, test and lifecycle methods, which JUnit runs package-private |
| `M049` | from GitHub issues: `java.util.Date`, `Calendar`, `TimeZone`, `SimpleDateFormat` and the like instead of `java.time` (Java 8), in declarations, constructor calls and static factories such as `Calendar.getInstance()`, without JPA `@Temporal` mappings |
| `M042`, `M044` | from GitHub issues (Java 11): `new String(Files.readAllBytes(p), cs)` and `Files.write(p, s.getBytes(cs))` instead of `Files.readString` and `Files.writeString` (safe fix for a known charset, unsafe without one), `java.io.File`, `FileInputStream`, `FileOutputStream`, `FileReader`, `FileWriter` and `File.createTempFile` instead of `java.nio.file` (fix only for `new File(s).toPath()` → `Path.of(s)`, unsafe for `createTempFile`) |
| `M055`, `M056`, `M057` | from GitHub issue #38: Guava and Apache Commons helpers with an exact JDK counterpart, per the configured `java` level: IO (`IOUtils.toByteArray(in)` → `in.readAllBytes()`, `ByteStreams.copy` → `transferTo`, Guava `Files`/`FileUtils` → NIO `Files`), Commons Lang/Collections/Codec (`ObjectUtils.equals` → `Objects.equals`, `Validate.notNull` → `Objects.requireNonNull`, codec `Base64`/`Hex` → `java.util.Base64`/`HexFormat`), `Joiner`/`StringUtils.join` → `String.join` and `repeat` → `String.repeat`; helpers that accept `null` where the JDK method throws (`StringUtils.isBlank`) are reported without fix |
| `M036` | from GitHub issues: `List.of()`, `Set.of(x)`, `Map.of(k, v)`, `List.of(a, b)` instead of `Collections.emptyList()`, `singleton(x)`, `singletonMap(k, v)`, `unmodifiableList(Arrays.asList(a, b))` and the like (Java 9; unsafe fix, the factories reject null) |
| `M017`, `S130` | from GitHub issues: anonymous classes of functional interfaces that a lambda can replace (Java 8), lambdas that only pass their parameters to a method or constructor, as method references (`System.out::println`) |
| `M021`, `M023` | from GitHub issues: `if`-`else if` chains over one variable with string literals, enum constants of the file or type patterns that could be a `switch` (Java 21, unsafe fix to an arrow switch with `case null` where `null` must not throw), `close()` in `finally` instead of try-with-resources (Java 7, fix keeps the declared type; unsafe with `catch` clauses) |
| `M019`, `B236` | from GitHub issues: classes that can be records (Java 16), raw uses of generic types (`List list = new ArrayList();`), of the JDK's and the project's |
| `A048`, `A051` | from GitHub issues: mutable static state, static fields that are not final (fix adds `final` where the file never assigns them; unsafe unless private) and static fields holding a mutable collection |
| `A043`, `A065`, `E007`, `E008`, `J001`, `L012`, `M038`, `R001`, `R004`, `S165`, `S188`, `S189`, `T006` | from GitHub issues: `public` members of non-public types (unsafe fix), methods that always return the same constant, `catch` clauses that only rethrow the caught exception (fix removes them), exceptions wrapped in a new instance of the same type, JPA enum attributes persisted by their ordinal (without `@Enumerated(EnumType.STRING)`), unescaped `'` in `MessageFormat` patterns of JBoss Logging and Quarkus `Log.infov(...)` calls, `"...".formatted` instead of `String.format` (Java 15), `@NotNull`/`@NotEmpty` on REST path parameters, `@QueryParam`, `@PathParam`, `@HeaderParam` and the like instead of `@RestQuery`, `@RestPath`, `@RestHeader`, ... in files that import from Quarkus REST, `opt.get()` in a lambda of `opt.map(...)` and the like, record accessors that only return their component, `Stream.of(a, b)` instead of `Arrays.stream(new T[] {a, b})` or `Arrays.asList(a, b).stream()`, `public` or `protected` JUnit 5 test classes, `@Nested` classes, test and lifecycle methods, which JUnit runs package-private |

The other rules are the remaining Checkstyle checks, with Checkstyle's default properties and limits, and PMD rules
(B016–B019, B022, B028, S004, S005, S010, S019, A010, A011, C022) with PMD's defaults:

| Codes | Rules |
|---|---|
| `I001`–`I005` | star, illegal and static imports, unnecessarily qualified types |
| `B005`–`B034` | missing `default`, inner assignments, parameter assignment, illegal catch/throws, `clone`/`finalize`, ... |
| `S009`–`S021` | annotation order, `super()`, explicit initialization, one variable per declaration, array style, literal case, empty and nested blocks, block lambdas (most with fixes) |
| `M003`–`M016` | `when` guards, unnamed variables (`_`), `final` parameters and locals, `@Deprecated`, `permits` |
| `M012` | the remaining Eclipse save action: `final` fields |
| `N013`, `N014` | abbreviations in names, illegal identifiers |
| `A001`–`A017`, `A109` | design: utility classes, final classes, visibility, grouped overloads and constructors, magic numbers, file names, ... |
| `C001`–`C022` | complexity and size: cyclomatic and cognitive complexity, lengths, counts, nesting depths |
| `X001` | user-defined: restricted method calls and constructors outside the files allowed to make them, such as `Clock.systemUTC()` outside the time source, `UUID.randomUUID()` outside the id factory, `new Date()` or Quarkus `Log.infof` (does nothing until configured) |
| `X005` | user-defined: forbidden names of methods, types or fields, such as `find…ById` where lookups by id are named `get…`, `get…` on private methods, or `…Manager` classes (does nothing until configured) |
| `X006` | user-defined: types with an annotation whose names do not match the pattern configured for it, such as `@RegisterRestClient` interfaces not named `…Client`, and optionally types so named without the annotation (does nothing until configured) |
| `X007` | user-defined: annotations that require or forbid other annotations and attributes on the same element, such as `@Scheduled` that needs `@ClusterWide` or `@NodeLocal`, or `@OneToMany(orphanRemoval = true)` a team bans (does nothing until configured) |
| `X008` | user-defined: annotated types, methods, constructors or fields without the visibility the annotation requires, such as package-private interceptor methods or `@VisibleForTesting` members that must not be public; the unsafe fix sets the visibility when exactly one is allowed (does nothing until configured) |
| `X009` | user-defined: types with an annotation that do not extend the configured class or implement the configured interface, such as `@QuarkusTest` classes without the shared base class; indirect supertypes through the project's types (does nothing until configured) |
| `X010` | user-defined: top-level types of a package of other kind or visibility than configured for it, such as DTO packages that hold only public records or `internal` packages without public types (does nothing until configured) |
| `X011` | user-defined: import control, references to packages that a package dependency rule forbids, such as the public API using internal packages, through imports, static imports and fully qualified type names (does nothing until configured) |
| `T007` | `test` prefix of JUnit 4/5 test method names (`testSum` → `sum`), other prefixes such as `should` configurable; the unsafe fix renames the method and its calls in the file |
| `R002` | REST (Jakarta REST, Quarkus REST): query parameter names that do not match a pattern, such as `@RestQuery("page_size")` |
| `R003` | REST (Jakarta REST, Quarkus REST): `@Path` segments that do not match a pattern, by default kebab-case (`/service-items`) |
| `R005` | REST (Jakarta REST, Quarkus REST): implicitly nullable query parameters, such as `@RestQuery String filter` instead of `Optional<String>` or `@NotNull String`, and optionally the components of records in configured packages |
| `J002` | JPA (Jakarta Persistence, `javax.persistence`): no-arg constructors of entities more visible than `protected`, optionally all public constructors |
| `M062`–`M064` | from GitHub issues: `final` on parameters, local variables and instance fields, the opposites of `M011`, `M015` and `M012`, with fixes that remove it |
| `T068` | JUnit 5 `@ParameterizedTest` without a `name` (or with an empty or default one), whose cases are reported as `[1] a, b` |
| `A056` | from GitHub issues: time values in numbers, such as `long TIMEOUT_MS` or a `long` only passed to `Duration.ofMillis`, instead of `Duration` or `Instant` (Java 8) |

Each module in `src/lint/` documents its rule. `scripts/compare-with-checkstyle.sh` compares the rules with their
Checkstyle equivalents; on the Checkstyle test inputs, they report 99% of Checkstyle's violations on the same line.
`scripts/compare-with-pmd.sh` does the same with PMD 7, on the code of PMD's rule tests
(`scripts/extract-pmd-test-code.py`).

`B285` reports public, protected and package-private methods that are used nowhere in the project (IntelliJ's
`unused`). It needs the names used in the whole project, so only `jtk`, `jtk lint` and `jtk check` report it, not the
language server: they read the files given, all `.java` files below the directory of their `jtk.toml` (only the files
given if there is none), and the templates and resources of the option `used-in`. Like `B027`, it matches by name
only. Annotated methods and the entry points of Jakarta EE and Quarkus are not reported: CDI observers, JAX-RS
providers, JPA converters, servlets, `@RegisterForReflection` and `@TemplateData` classes, implementations of
`@Path` interfaces, and getters and setters of the types that JSON-B or Jackson bind in REST resources.
With `report-weaker-access = true`, it also reports public and protected methods of public types that no file of
another package uses by name (IntelliJ's WeakerAccess), with an unsafe fix that removes the keyword.

`J001` also reads the whole project, to know which attribute types are enums, when a checked file may declare a JPA
entity; the language server knows only the enums of the file and of the JDK.

`T006` reads the same files to keep test classes that another file mentions (a subclass in another package)
`public`; the language server reports only its test methods.

`jtk`, `jtk lint` and `jtk check` take files and directories; in directories they check the `.java` files that no
`.gitignore` file ignores. `jtk check` changes no files and so takes no fix options.

Options:

- `jtk lint --fix` applies the safe fixes, leaving out fixes that could drop side effects, and writes the fixed
  files unformatted (for projects formatted by another tool); `jtk` always applies them and formats.
- `--unsafe-fixes` (with `jtk`, or `jtk lint --fix`) also applies the unsafe fixes, which may change the behaviour in edge cases, as in
  ruff: removing unused variables and private members (B026, B027), `"a".equals(s)` for `==` and literal-first
  `equals` (B007, B008), `x == null` for `x.equals(null)` (B009), switch rules (M002) and
  multi-catch (M010), and among the rules from further tools `x % 2 != 0` (B090), `L` suffixes against overflow
  (B093), `throw` for exceptions created but not thrown (B219), `@Test` for JUnit 3 style methods (T001),
  `start()` for `Thread.run()` (K001), `protected` constructors in abstract classes (A020), deleting commented-out
  code (A101), `List.of()` instead of `return null` (B174), `{}` placeholders (`%s` with `infof` for JBoss
  Logging and Quarkus's `Log`) instead of concatenated log messages (L008), `Stream.toList()`, whose list is
  unmodifiable (S155), the lambda parameter for `field.get()` in a lambda of `field.map(...)` (S165), and removing
  `final` from fields and local variables that may be constants (M063, M064), and `List.of(...)` and the like
  instead of the `Collections` helpers, whose collections allow `contains(null)` (M036). Review their changes.
- `--select` and `--ignore` take comma-separated code prefixes (`--select B,S001`); `--select ALL` checks all rules,
  `--extend-select` adds rules to the selected or default set; see also [Conflicting rules](#conflicting-rules).
- `--java VERSION` skips rules that suggest newer language features than the project's Java version.
- `--config FILE` uses the given `jtk.toml` for all files.
- `--output-format json` prints one JSON object instead of text lines, for CI and AI agents:
  `{"unformatted": ["A.java"], "violations": [{"file": "A.java", "line": 3, "column": 9, "code": "S001",
  "message": "...", "fix": "safe"}]}`. `fix` is `safe`, `unsafe` or `null` (no fix), after the fix settings below.
- `--baseline FILE` reports only the violations that are not frozen in the baseline file, instead of the configured
  one; `--no-baseline` reports the frozen ones too. `--write-baseline` freezes the current violations: it writes them
  to the baseline instead of reporting them (see
  [Introducing rules into existing code](#introducing-rules-into-existing-code)).

### Conflicting rules

Some rules demand the opposite of others, so at most one rule of each pair is checked:

| Rule | Opposite |
|---|---|
| `M011` `final` parameters | `M062` no `final` on parameters |
| `M015` `final` local variables | `M063` no `final` on local variables |
| `M012` `final` fields | `M064` no `final` on instance fields |
| `M014` `permits` for sealed types | `M016` unnecessary `permits` (subtypes in the same file) |

Naming both rules of a pair by their full code (in `select` or `extend-select`, in the configuration or on the command
line, unless `ignore` or `--ignore` drops one of them; `per-file-ignores` do not count) is an error. If only one of them
is named by its full code, it wins over the other from a prefix or `ALL`: `--select M --extend-select M062` checks
`M062`, not `M011`. If neither is named, the rule in the left column wins, so `--select ALL` checks `M011`, `M012`,
`M014` and `M015`.

### Configuration

The nearest `jtk.toml` in a file's directory or above applies to it; paths in it are relative to its directory.
All keys are optional:

```toml
java = 17                          # as --java
exclude = ["src/generated"]        # not checked when a directory is given (glob patterns, as in .gitignore)

[format]                           # also for `jtk` without `check`; the command line can only switch steps off
sort-imports = true
remove-unused-imports = true
reflow-long-strings = true
format-javadoc = false

[lint]
select = ["ALL"]                   # as --select, which replaces it
extend-select = ["C022"]           # --extend-select adds to it
ignore = ["A015"]                  # --ignore adds to it
unfixable = ["B026", "B027"]       # report these violations, but never fix them
extend-safe-fixes = ["M002"]       # apply these unsafe fixes with --fix alone
baseline = "jtk-baseline.json"     # do not report the violations frozen in this file (as --baseline)

[lint.per-file-ignores]
"src/test/**" = ["B022", "C"]

[lint.options]                     # rule parameters, named after Checkstyle's (PMD's for C022) where they have one
C001 = { max = 15 }
```

Rules with parameters, with their defaults:

| Code | Parameters |
|---|---|
| `I002` | `illegal-pkgs = ["sun"]`, the packages whose classes, subpackages and members may not be imported; `illegal-classes = []`, the classes by fully qualified name that may not be imported, together with their static members, nested classes and members on demand (unlike Checkstyle, which matches only the class itself); `regexp = false`, whether the entries of both are regular expressions (in Rust `regex` syntax, without lookaround or backreferences) that match the whole imported name (packages followed by `.` and anything, classes optionally so), such as `'org\.apache\.commons\.lang3?\.StringUtils'` |
| `I003` | `excludes = []`, the members (`java.lang.Math.max`) and classes (`org.hamcrest.Matchers.*`) that may be imported statically; a class also allows the static imports of its members |
| `B020` | `illegal-class-names = ["Exception", "Error", "RuntimeException", "Throwable"]` |
| `B021` | `illegal-class-names = ["Error", "RuntimeException", "Throwable"]`, the types reported in `throws` clauses (`throws Exception` is A010's); `ignore-parameter-types = []`, the parameter types by qualified name that make a method's `throws` forced by an API, such as `org.mockito.invocation.InvocationOnMock`, as in `A010` (whose default lists `InvocationContext`) |
| `A002` | `ignore-annotated = []`, the annotations by qualified name of classes to skip, such as `jakarta.persistence.Entity` |
| `A003` | `ignore-annotated = ["org.junit.Rule", "org.junit.ClassRule", "com.google.common.annotations.VisibleForTesting"]`, the annotations by qualified name that allow a non-private field (a configured list replaces the default); `package-private-allowed = false`; `protected-allowed = false` |
| `N004` | `apply-to-public = true`, `apply-to-protected = true`, `apply-to-package-private = true`, `apply-to-private = true`, whether constants with that access are checked, where fields of interfaces and annotation types are public; the constants skipped are not checked by `N003` or `N005` either, such as `private static final DateTimeFormatter dateFormatter` with `apply-to-private = false` |
| `N013` | `allowed-abbreviation-length = 3` |
| `A010` | `ignore-parameter-types = ["jakarta.interceptor.InvocationContext", "javax.interceptor.InvocationContext"]`, the parameter types by qualified name that make a method's `throws Exception` forced by an API (a configured list replaces the default); CDI interceptor methods (`@AroundInvoke`, `@AroundConstruct`, `@AroundTimeout`) are always skipped, unless a single-type import names another annotation so |
| `A014` | `allowed-distance = 3` |
| `A015` | `ignore-numbers = [-1, 0, 1, 2]`; `ignore-annotation = false`, numbers in annotations; `ignore-hash-code-method = false`, numbers in `hashCode()`; `ignore-field-declaration = false`, numbers in the declarations of fields (also `final` ones) of classes, records, anonymous classes and compact source files, not of enums |
| `C004` | `method-maximum = 50`, `class-maximum = 1500`, `record-maximum = 150`, `file-maximum = 2000` |
| `C010` | `max = 7`; `max-constructor`, the limit for constructors (by default `max`); `ignore-annotated = []`, the annotations by qualified name of methods and constructors to skip, such as `"jakarta.inject.Inject"`, as in `A002`; `ignore-overridden-methods = false`, whether methods annotated with `@Override` are skipped |
| `C011` | `max = 8`; `ignore-annotated = []`, the annotations by qualified name of records to skip, as in `A002`; `ignore-name-patterns = []`, regular expressions that skip records whose simple name they match as a whole, such as `".*Request"`; `access-modifiers = ["public", "protected", "package-private", "private"]`, the records checked, where `package-private` is no modifier and records in interfaces and annotation types are public |
| `C022` | `report-level = 15` |
| `B148` | `replacements = {}`, the expression that the fix puts in place of the `now()` call, per class by qualified name, such as `{ "java.time.LocalDate" = "TimeSource.currentDate()" }`; `import`, the class by qualified name that the fix imports with it, such as `"com.example.TimeSource"` (if it cannot be imported, there is no fix); the fix is safe; classes without an entry keep the fix `now(ZoneId.systemDefault())` |
| `B286` | `illegal-class-names = ["Error", "Exception", "RuntimeException", "Throwable"]`, the types reported in `throw new` statements, as in PMD |
| `B285` | `visibilities = ["public", "protected", "package-private"]`; `entry-point-annotations`, the annotations of a class or parameter that make methods entry points (by default those of Jakarta EE and Quarkus); `entry-point-patterns = []`, methods as `Class.method` with `*`, such as `"*Dto.get*"`; `used-in = ["**/src/main/resources/**", "**/src/main/webapp/**"]`, the templates and resources whose words count as uses of methods and, as `{item.price}`, of getters; `report-weaker-access = false`, also public and protected methods of public types used only in their own package (IntelliJ's WeakerAccess; unsafe fix) |
| `X001` | `calls = []`, the restricted calls as `{ name, allowed-in, message }`: `name` is a qualified method such as `"java.lang.System.currentTimeMillis"` or a constructor such as `"new java.util.Date"`, where `*` matches within one segment between dots (`"java.time.Clock.system*"`, `"io.quarkus.logging.Log.*f"`, `"new java.util.*"`); `allowed-in = []` lists globs of the files that may make the call, with the syntax of `exclude` but matched against each tail of the file's absolute path (`"**/time/TimeSource.java"`, `"**/id/**"`, `"src/main/java/com/acme/Ids.java"`); the optional `message` says why or what to call instead; the first entry whose name matches decides, so a specific entry with `allowed-in` can precede a general one. Calls are resolved without a classpath: static calls, method references and constructors through the qualified name, the types declared in the file, imports, static imports (on demand only for entries that spell out the method name), `java.lang` and the file's package; instance calls only on variables declared in the file with an explicit type (not `var`), matched against that type, not its supertypes; an invalid name or glob is a configuration error |
| `X005` | `forbidden = []`, the forbidden names as `{ kind, pattern, visibility, message }`: `kind` is `"method"` (default), `"type"` (classes, interfaces, enums, records, annotation types) or `"field"` (not enum constants or record components); `pattern` is a regular expression searched for in the name, so `^get[A-Z]` matches `getName` and `(Impl\|Manager)$` matches `UserManager` (anchor with `^…$` to match the whole name; an invalid one is a configuration error); `visibility` lists the access levels checked, `public`, `protected`, `package-private` and `private` (all if missing), where members of interfaces and annotation types are public and other declarations without modifier, also in local and anonymous classes, package-private; the optional `message` says why or what to name it instead, otherwise the message names the pattern; the first matching entry is reported, such as `{ pattern = "^get[A-Z]", visibility = ["private"], message = "private methods name the result" }` or `{ kind = "type", pattern = "(Impl\|Manager)$" }`; `ignore-annotated = []`, the annotations by qualified name of declarations to skip, such as `"jakarta.ws.rs.GET"`, as in `A002`; constructors and methods annotated with `@Override` are always skipped |
| `X006` | `rules = []`, the entries `{ annotation, name, reverse, message }`: `annotation` by simple name (`"RegisterRestClient"`, matching every annotation so named) or qualified name (matching `@RegisterRestClient` unless a single-type import names another type so); `name`, a regular expression the simple names of the annotated types must match as a whole, such as `".*Client"` (an invalid one is a configuration error); `reverse = false`, whether top-level and member types whose names match must have the annotation too (not annotation types, local classes, or member types of a type with the annotation, such as the groups of a config mapping); the optional `message` is appended to the message; such as `{ annotation = "RegisterRestClient", name = ".*Client", reverse = true }` or `{ annotation = "ConfigMapping", name = ".*Config" }` |
| `X007` | `rules = []`, the constraints as `{ annotation, when, requires-one-of, requires, forbids, requires-attributes, forbids-attributes, forbids-attribute-values, message }`: each entry applies to `annotation` on types, methods, constructors, fields, enum constants, parameters and record components (not local variables or lambda parameters), only where the annotation `when` is present too if given; `requires-one-of` needs at least one of the annotations, `requires` all of them, `forbids` none; `requires-attributes` and `forbids-attributes` name attributes the annotation must or must not set (`@A(x)` sets `value`); `forbids-attribute-values` is a table attribute → value as written, trimmed, such as `{ orphanRemoval = "true" }` or `{ fetch = "FetchType.EAGER" }`, where a string literal also matches its content and an array value matches by its elements; the optional `message` is appended to each diagnostic; annotations are named by simple name (any annotation of that simple name) or qualified name (resolved through the imports); an entry without constraint is a configuration error; each violated constraint is reported at the annotation, such as `{ annotation = "Scheduled", requires-one-of = ["ClusterWide", "NodeLocal"] }` or `{ annotation = "Scheduled", when = "ClusterWide", requires-attributes = ["cron"], forbids-attributes = ["every"] }` |
| `X008` | `rules = []`, the required visibilities as `{ annotation, visibility, message }`: `annotation` is a simple name, which matches every annotation of that name, also written qualified, or a qualified name, matched as in `A002`; `visibility` is one access level, `"public"`, `"protected"`, `"package-private"` or `"private"`, or a list of the allowed ones (an unknown or empty one is a configuration error), so "not public" is `["protected", "package-private", "private"]`; members of interfaces and annotation types are public, enum constructors private and other declarations without modifier package-private; the optional `message` says why; every violated entry is reported, such as `{ annotation = "VisibleForInterception", visibility = "package-private" }` |
| `X009` | `rules = []`, the required supertypes as `{ annotation, extends, message }`: `annotation` by simple name (any annotation of that name) or qualified name (matched through the imports), `extends` the qualified name (a configuration error otherwise) of the class to extend or the interface to implement, directly or through the project's types, the optional `message` why, such as `{ annotation = "QuarkusTest", extends = "com.example.testing.BaseIntegrationTest" }`; a supertype outside the project other than the required one counts as possibly extending it unless the project declares the required type and the supertype is named by a qualified name, a single-type import or a type of the file (so `extends Object` is not reported); the type itself is not reported; an annotation or type that is no type name is a configuration error |
| `X010` | `rules = []`, the constraints as `{ packages, kind, visibility, except-extends, except-annotated, message }`: `packages` is a package glob or a list of them, as in `R005`'s `record-packages` (`**.api` matches `api` and `com.acme.api`); `kind` the kinds allowed, one or a list of `class`, `record`, `enum`, `interface` and `annotation`; `visibility` the access levels allowed, one or a list of `public`, `protected`, `package-private` and `private`; an entry needs `kind` or `visibility` (or both); types that extend or implement one of `except-extends` (type arguments ignored) or are annotated with one of `except-annotated` are skipped, each by simple name (any type of that name) or qualified name (resolved through the imports); the optional `message` is appended to the message; every entry a type breaks is reported, such as `{ packages = "**.api", kind = "record", visibility = "public", except-extends = ["AttributeConverter"], except-annotated = ["Path"] }`; only top-level types are checked |
| `X011` | `rules = []`, the package dependency rules as `{ from, forbid, allow-only, except, within, because }` with package patterns in ArchUnit syntax (`*` matches one or more characters within a segment, `..` any number of segments, none included, so `com.example..api..` matches `com.example.api` and `com.example.orders.api.dto`; without wildcards exactly that package; an invalid one is a configuration error): `from` selects the files by their package declaration; `forbid` lists forbidden referenced packages, `allow-only` the only allowed ones (a rule needs one of them); `except` lists packages allowed even so; `within` restricts the rule to referenced packages matching it, so `allow-only` with `within = "com.example.."` leaves libraries allowed; `because` is appended to the message; the four lists also take a single pattern; references are imports, static imports and qualified type names where `I005` checks them (not in expressions or annotation names); references to the file's own package are always allowed, and each reference is reported once, for the first rule that forbids it, such as `{ from = "com.example.core..", allow-only = ["com.example.core..", "com.example.tenant.."], within = "com.example..", because = "core depends on nothing else" }` |
| `T007` | `prefixes = ["test"]`, the prefixes reported at the start of test method names, case-sensitive and followed by an uppercase letter, a digit or `_`, such as `["test", "should", "when", "given"]`; with several matching, the longest is reported; only the leading prefix is removed (`givenX_whenY` → `x_whenY`) |
| `R002` | `pattern = "[a-z][a-zA-Z0-9]*"`, a regular expression that the explicit names of `@RestQuery` and `@QueryParam` must match as a whole (as in `C011`; `^…$` is allowed but not needed); `ignore-annotated = ["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`, the annotations by qualified name of the types (and their nested types) to skip, as in `A002`, by default REST clients, whose names the called API dictates (a configured list replaces the default) |
| `R003` | `pattern = "[a-z0-9]+(-[a-z0-9]+)*"`, the regular expression that each literal `@Path` segment matches as a whole (as in `C011`); templates (`{id}`) and segments that mix text and a template (`v{version}`) are skipped; `ignore-annotated = ["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`, the annotations by qualified name of types whose paths, and those of their methods and nested types, are skipped (a configured list replaces the default) |
| `R004` | `quarkus-rest = false`, whether all files are checked, not only those that import from `org.jboss.resteasy.reactive`; `ignore-annotated = ["org.eclipse.microprofile.rest.client.inject.RegisterRestClient"]`, the annotations by qualified name of the types (and their nested types) to skip, as in `R002` (a configured list replaces the default) |
| `R005` | `record-packages = []`, globs of the packages whose records' components are checked like query parameters, such as `["**.api"]`: segments separated by dots, `*` matches within a segment and `**` any segments, otherwise as in `exclude`; collection components of these records are reported too, as a JSON body without the property binds null |
| other `C` rules | `max`: C001 10, C003 3, C005 30, C006 150, C007 2000, C008 10, C009 20, C013 1, C014–C016 1, C021 4 |
| `A065` | `ignore-annotated = []`, the annotations by qualified name of methods to skip, as in `A002`; `visibilities = ["package-private", "private"]`, the access modifiers of the methods checked, as in `C011`, of those that can not be overridden |
| `J002` | `no-arg-visibility = "protected"`, the most visible access of the no-arg constructor of entities, embeddables and mapped superclasses (`public`, `protected`, `package-private` or `private`; Hibernate also works with `private`), not checked in abstract classes; `forbid-public = false`, whether all other public constructors are reported too |
| `M064` | `only-annotated = []`, the annotations by qualified name of the classes whose fields are checked (all classes if empty), such as `"jakarta.enterprise.context.ApplicationScoped"`, matched as in `A002` |
| `T068` | `allow-default-for-single-argument = false`; with `true`, parameterized tests with a single argument (one parameter besides an injected `TestInfo` or `TestReporter`) may keep the default name |
| `M049` | `ignore-annotated = ["jakarta.persistence.Temporal", "javax.persistence.Temporal"]`, the annotations by qualified name, matched as in `A002`, of the classes, methods, fields and parameters skipped together with the code they enclose, such as JDBC or JPA mappings of legacy columns (`"jakarta.persistence.Entity"` skips whole entities); a configured list replaces the default |
| `A056` | `suffixes = ["Ms", "Millis", "Seconds", "Nanos"]`, the name endings, in camel case, of numeric variables that hold a time value: `Ms` matches `timeoutMs`, `timeoutMS`, `TIMEOUT_MS`, `timeout_ms`, `ms` and `MS`, not `items` |
| `M021` | `min-branches = 3`, the number of conditions over the same variable, from the start of the chain, that make an `if`-`else if` chain reported |
| `M019` | `ignore-annotated = ["jakarta.persistence.Entity", "jakarta.persistence.Embeddable", "jakarta.persistence.MappedSuperclass", "javax.persistence.Entity", "javax.persistence.Embeddable", "javax.persistence.MappedSuperclass"]`, the annotations by qualified name of classes to skip, as in `A002` (a configured list replaces the default) |
| `A048` | `ignore-annotated`, the annotations by qualified name of static fields that a framework or test runner sets, by default `@Inject` (`jakarta.inject`, `javax.inject`, Guice), Spring's `@Autowired` and `@Value`, Mockito's `@Mock` and `@Captor`, Error Prone's `@LazyInit`, `@TestParameter`, JUnit's `@TempDir` and Lombok's `@Setter`, matched as in `A003` (a configured list replaces the default) |

Violations are suppressed by `// jtk:ignore` or `// jtk:ignore[S001]` on their line, and by
`@SuppressWarnings("jtk:S001")` on an enclosing declaration. Existing Checkstyle and PMD suppressions apply to the
equivalent rules: `@SuppressWarnings` with `"checkstyle:needbraces"`, `"NeedBraces"`, `"PMD.ControlStatementBraces"`,
`"PMD"` or `"unused"`, and `// NOPMD`; `"rawtypes"` (B236) and `"ClassCanBeRecord"` (M019) as in javac and IntelliJ.

`jtk check` lints each file on the formatter's thread, sharing the parse of the file with the formatter. With the rules
that Checkstyle and PMD also have, `jtk lint` is 17 to 23 times faster than Checkstyle and 2.6 to 16 times faster than
PMD ([docs/benchmark.md](docs/benchmark.md)).

### Enforcing the rules

Fix where code is written, and only check in CI, so that no manual clean-up remains:

- **Editor:** the VS Code extension's `source.fixAll.jtk` and format on save.
- **AI agents:** [`editors/claude-code`](editors/claude-code) holds Claude Code hooks that run `jtk` after
  each edit and before the agent finishes, and hand the remaining violations back to the agent.
- **Commit:** the `jtk` hook for [pre-commit](https://pre-commit.com) runs `jtk` on the staged Java
  files:

  ```yaml
  repos:
    - repo: https://github.com/dhufnagel/jtk
      rev: v0.10.0
      hooks:
        - id: jtk
  ```

- **CI:** `jtk check src` fails on unformatted files and violations without changing them;
  `--output-format json` gives the same as one JSON object.

### Introducing rules into existing code

A baseline freezes the violations of a point in time, so that only new ones are reported (like PHPStan's baselines
or ArchUnit's `FreezingArchRule`):

```toml
# jtk.toml
[lint]
baseline = "jtk-baseline.json"
```

```sh
jtk --write-baseline src      # fix and format, then freeze the remaining violations
jtk check src                 # CI: fails only on violations that are not frozen
jtk lint --no-baseline src    # all violations, the frozen ones too
```

Without a configuration, `--baseline FILE` names the baseline (`jtk --baseline jtk-baseline.json --write-baseline
src`). The baseline is a JSON file to check in. A violation is identified by its file (relative to the baseline), rule
code, message and the text of its line without indentation, not by its line number: it stays frozen when code
above it moves, and is reported again when its line changes. Identical violations in a file are counted; if there
are more than frozen, all of them are reported. Freeze formatted code, since formatting changes the lines.
jtk notes on stderr how many frozen violations of the checked files are gone; writing the baseline again removes
them, so it only shrinks. Writing it replaces the violations of the checked files only, and keeps those of the
others. The language server does not read baselines.

## Tests

`tests/cli.rs` checks the command line against outputs of the original. `tests/testdata` is the upstream formatter
integration corpus; `tests/imports` holds the upstream import tests
(`GoogleImportStyleTest`, `RemoveUnusedImportsTest`, `RemoveUnusedImportsCaseLabelsTest`), all of which pass. `cargo test` checks that the output matches upstream
byte for byte, and that formatting the expected output with LF, CR and CRLF separators changes nothing.

```sh
cargo test --release -- --nocapture             # summary of all cases
PJF_TEST=B20128760 cargo test --release -- --nocapture   # one case, prints the actual output
cargo run --release --example corpus_check -- <dir>     # crash/idempotency check over a source tree
```

Status: 223 of 226 cases pass. The 3 failures are invalid Java that javac's parser accepts but jtk's parser
rejects:

- `this(...)` / `super(...)` outside a constructor body (`B26952926`, `palantir-expression-lambda-2`)
- annotations mixing positional and named arguments (`B38352414`)

The parser is hand-written ([`crates/jtk-parser`](crates/jtk-parser), usable on its own) and supports Java up to 25,
including compact source files and module imports. It builds the same trees as converting the syntax tree of
[tree-sitter-java-orchard](https://codeberg.org/grammar-orchard/tree-sitter-java-orchard), which jtk used before:
`crates/jtk-parser/tests/parser.rs` and `cargo run --release -p jtk-parser --example parser_check -- <dir>` check
this, with tree-sitter as a development dependency only. Formatting and linting use the same tree.

## Comparison with the original

`scripts/compare-with-original.sh` formats a source tree with the original tool (`--palantir`) and with this port,
and lists the files whose output differs:

```sh
scripts/compare-with-original.sh ./palantir-java-format-native-2.103.0-nativeImage-linux-glibc_x86-64.bin <dir>
```

Against palantir-java-format 2.103.0 (native image from Maven Central), with the full default pipeline:

| Corpus | Files | Identical | Differing |
|---|---|---|---|
| JDK 25 sources (`lib/src.zip`) | 15,227 | 15,227 | 0 |
| palantir-java-format sources + test inputs | 363 | 361 | 2 – the invalid `this(...)` test inputs listed above |

Both report the same 18 "Imports not contiguous" errors on the JDK sources.

Javadoc formatting (`--format-javadoc`, which the original only offers through its Java API as
`formatJavadoc(true)`) produces identical output on all 15,227 JDK files, compared with the original library's
`Formatter.formatSource`. It changes 1,302 of the 1,456 files in `java.base` and other modules that the smaller
comparisons use. The upstream `JavadocFormattingTest` cases are in `tests/javadoc`.

Performance on the same JDK sources (one command per tool, which formats files in parallel on all cores): 12 s for
this port, 244 s for the original native image ([docs/benchmark.md](docs/benchmark.md), `scripts/bench-tools.sh`). On a
single core, 1,456 files from `java.base` and others take 6.9 s (`scripts/bench.sh`).

## Continuous integration and releases

`.github/workflows/ci.yml` checks formatting and Clippy and runs all tests (including the VS Code extension's) on
Linux, macOS and Windows for every push and pull request.

`.github/workflows/release.yml` builds jtk for Linux (glibc 2.17 or later), macOS and Windows on x64 and ARM64,
packages the VS Code extension once per platform, and creates a draft GitHub release. To release:

1. Set the version in `Cargo.toml`, `Cargo.lock`, `editors/vscode/package.json` and `package-lock.json`, and in the
   examples of `README.md`, `editors/vscode/README.md` and `crates/jtk-parser/README.md`; commit, and push.
2. Tag the commit: `git tag -a v0.10.0 -m "Release 0.10.0" && git push origin v0.10.0` (the tag must match the version
   in `Cargo.toml`).
3. Review the draft release on GitHub and publish it.

Each archive contains the binary, `LICENSE`, `NOTICE`, `README.md` and `THIRD-PARTY-LICENSES.md` (the licenses of
the Rust crates compiled into the binary, generated by `scripts/third-party-licenses.py`). Running the workflow
manually builds the same artifacts without creating a release.

## Not ported

- the Google and AOSP styles

## License

Apache License 2.0, like the original. See `LICENSE` and `NOTICE`.
