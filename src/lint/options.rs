//! The rules' parameters, as set in `[lint.options.<code>]` of `jtk.toml`. Defaults are those of the Checkstyle
//! check or PMD rule the rule follows, under the same names in kebab case (`max`, `allowed-distance`, …) where it
//! has the parameter.

use std::collections::BTreeMap;

use regex::Regex;
use serde::{Deserialize, Deserializer, de};

use super::bugs::default_time_zone;

/// The parameters of all rules that have some.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuleOptions {
    #[serde(rename = "I002")]
    pub illegal_import: IllegalImport,
    #[serde(rename = "I003")]
    pub avoid_static_import: AvoidStaticImport,
    #[serde(rename = "B020")]
    pub illegal_catch: IllegalCatch,
    #[serde(rename = "B021")]
    pub illegal_throws: IllegalThrows,
    #[serde(rename = "A002")]
    pub final_class: FinalClass,
    #[serde(rename = "A003")]
    pub visibility_modifier: VisibilityModifier,
    #[serde(rename = "N004")]
    pub constant_name: ConstantName,
    #[serde(rename = "N013")]
    pub abbreviation_in_name: AbbreviationInName,
    #[serde(rename = "A010")]
    pub throws_exception: ThrowsException,
    #[serde(rename = "A014")]
    pub declaration_usage_distance: DeclarationUsageDistance,
    #[serde(rename = "A015")]
    pub magic_number: MagicNumber,
    #[serde(rename = "C001")]
    pub cyclomatic_complexity: Max,
    #[serde(rename = "C003")]
    pub boolean_expression_complexity: Max,
    #[serde(rename = "C004")]
    pub java_ncss: JavaNcss,
    #[serde(rename = "C005")]
    pub executable_statement_count: Max,
    #[serde(rename = "C006")]
    pub method_length: Max,
    #[serde(rename = "C007")]
    pub file_length: Max,
    #[serde(rename = "C008")]
    pub lambda_body_length: Max,
    #[serde(rename = "C009")]
    pub anon_inner_length: Max,
    #[serde(rename = "C010")]
    pub parameter_number: ParameterNumber,
    #[serde(rename = "C011")]
    pub record_component_number: RecordComponentNumber,
    #[serde(rename = "C013")]
    pub outer_type_number: Max,
    #[serde(rename = "C014")]
    pub nested_if_depth: Max,
    #[serde(rename = "C015")]
    pub nested_for_depth: Max,
    #[serde(rename = "C016")]
    pub nested_try_depth: Max,
    #[serde(rename = "C021")]
    pub throws_count: Max,
    #[serde(rename = "C022")]
    pub cognitive_complexity: CognitiveComplexity,
    #[serde(rename = "B148")]
    pub default_time_zone: DefaultTimeZone,
    #[serde(rename = "B285")]
    pub unused_method: UnusedMethod,
    #[serde(rename = "B286")]
    pub raw_exception_thrown: RawExceptionThrown,
    #[serde(rename = "X005")]
    pub forbidden_name: ForbiddenName,
    #[serde(rename = "A065")]
    pub same_return_value: SameReturnValue,
    #[serde(rename = "T007")]
    pub test_method_prefix: TestMethodPrefix,
    #[serde(rename = "R003", deserialize_with = "path_segment_name")]
    pub path_segment_name: RestNamePattern,
    #[serde(rename = "R002", deserialize_with = "query_param_name")]
    pub query_param_name: RestNamePattern,
    #[serde(rename = "R004")]
    pub jax_rs_param_annotation: JaxRsParamAnnotation,
    #[serde(rename = "R005")]
    pub implicitly_nullable: ImplicitlyNullable,
    #[serde(rename = "J002")]
    pub entity_constructor_visibility: EntityConstructorVisibility,
    #[serde(rename = "M064")]
    pub no_final_field: NoFinalField,
    #[serde(rename = "T068")]
    pub parameterized_test_name: ParameterizedTestName,
    #[serde(rename = "X011")]
    pub import_control: ImportControl,
}

impl Default for RuleOptions {
    /// Checkstyle's defaults, and PMD's for C022 and B286. IllegalThrows allows `Exception`, unlike IllegalCatch.
    fn default() -> Self {
        RuleOptions {
            illegal_import: IllegalImport::default(),
            avoid_static_import: AvoidStaticImport::default(),
            illegal_catch: IllegalCatch::default(),
            illegal_throws: IllegalThrows::default(),
            final_class: FinalClass::default(),
            visibility_modifier: VisibilityModifier::default(),
            constant_name: ConstantName::default(),
            abbreviation_in_name: AbbreviationInName::default(),
            throws_exception: ThrowsException::default(),
            declaration_usage_distance: DeclarationUsageDistance::default(),
            magic_number: MagicNumber::default(),
            cyclomatic_complexity: Max { max: 10 },
            boolean_expression_complexity: Max { max: 3 },
            java_ncss: JavaNcss::default(),
            executable_statement_count: Max { max: 30 },
            method_length: Max { max: 150 },
            file_length: Max { max: 2000 },
            lambda_body_length: Max { max: 10 },
            anon_inner_length: Max { max: 20 },
            parameter_number: ParameterNumber::default(),
            record_component_number: RecordComponentNumber::default(),
            outer_type_number: Max { max: 1 },
            nested_if_depth: Max { max: 1 },
            nested_for_depth: Max { max: 1 },
            nested_try_depth: Max { max: 1 },
            throws_count: Max { max: 4 },
            cognitive_complexity: CognitiveComplexity::default(),
            default_time_zone: DefaultTimeZone::default(),
            unused_method: UnusedMethod::default(),
            raw_exception_thrown: RawExceptionThrown::default(),
            forbidden_name: ForbiddenName::default(),
            same_return_value: SameReturnValue::default(),
            test_method_prefix: TestMethodPrefix::default(),
            path_segment_name: RestNamePattern::new(PATH_SEGMENT_NAME),
            query_param_name: RestNamePattern::new(QUERY_PARAM_NAME),
            jax_rs_param_annotation: JaxRsParamAnnotation::default(),
            implicitly_nullable: ImplicitlyNullable::default(),
            entity_constructor_visibility: EntityConstructorVisibility::default(),
            no_final_field: NoFinalField::default(),
            parameterized_test_name: ParameterizedTestName::default(),
            import_control: ImportControl::default(),
        }
    }
}

/// The option `only-annotated` of M064, asked for in GitHub issue #16.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct NoFinalField {
    /// The annotations, by qualified name, of the classes whose fields are checked, such as CDI scopes; all classes
    /// if empty.
    pub only_annotated: Vec<String>,
}

/// The most of something a rule allows.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Max {
    pub max: u32,
}

/// Checkstyle IllegalImport's `illegalPkgs`, `illegalClasses` and `regexp`. Unlike in Checkstyle, a class also matches
/// the static imports of its members, its nested classes and its members on demand.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "IllegalImportNames")]
pub struct IllegalImport(IllegalNames);

#[derive(Debug, Clone, PartialEq)]
enum IllegalNames {
    /// Packages, which match the names in them, and classes, which match their own name and the names in them.
    Exact { packages: Vec<String>, classes: Vec<String> },
    /// Regular expressions that match the whole name: packages followed by `.` and anything, classes optionally so.
    Patterns(Vec<NamePattern>),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct IllegalImportNames {
    illegal_pkgs: Vec<String>,
    illegal_classes: Vec<String>,
    regexp: bool,
}

impl Default for IllegalImportNames {
    fn default() -> Self {
        IllegalImportNames { illegal_pkgs: strings(&["sun"]), illegal_classes: Vec::new(), regexp: false }
    }
}

impl TryFrom<IllegalImportNames> for IllegalImport {
    type Error = String;

    fn try_from(names: IllegalImportNames) -> Result<Self, String> {
        if !names.regexp {
            return Ok(IllegalImport::exact(names));
        }
        let packages = names.illegal_pkgs.iter().map(|p| NamePattern::followed_by(p, r"\..*"));
        let classes = names.illegal_classes.iter().map(|c| NamePattern::followed_by(c, r"(\..*)?"));
        Ok(IllegalImport(IllegalNames::Patterns(packages.chain(classes).collect::<Result<_, _>>()?)))
    }
}

impl Default for IllegalImport {
    fn default() -> Self {
        IllegalImport::exact(IllegalImportNames::default())
    }
}

impl IllegalImport {
    fn exact(names: IllegalImportNames) -> Self {
        IllegalImport(IllegalNames::Exact { packages: names.illegal_pkgs, classes: names.illegal_classes })
    }

    /// Whether an import of `name`, spelled as Checkstyle does (`a.b.C.member`, `a.b.*`), is illegal.
    pub fn is_illegal(&self, name: &str) -> bool {
        match &self.0 {
            IllegalNames::Exact { packages, classes } => {
                let in_class = |class: &String| name == class || is_in_package(name, class);
                packages.iter().any(|p| is_in_package(name, p)) || classes.iter().any(in_class)
            }
            IllegalNames::Patterns(patterns) => patterns.iter().any(|p| p.matches(name)),
        }
    }
}

/// Whether `name` is in `package` or one of its subpackages, as `sun.misc.Unsafe` is in `sun` and `sunny.Foo` is not.
fn is_in_package(name: &str, package: &str) -> bool {
    name.strip_prefix(package).is_some_and(|rest| rest.starts_with('.'))
}

/// Checkstyle AvoidStaticImport's `excludes`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct AvoidStaticImport {
    /// The members (`java.lang.Math.max`) and classes (`org.hamcrest.Matchers.*`) that may be imported statically.
    pub excludes: Vec<String>,
}

/// The exception types B020 reports, also when qualified with `java.lang`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct IllegalCatch {
    pub illegal_class_names: Vec<String>,
}

impl Default for IllegalCatch {
    fn default() -> Self {
        IllegalCatch { illegal_class_names: strings(&["Exception", "Error", "RuntimeException", "Throwable"]) }
    }
}

/// Checkstyle IllegalThrows's `illegalClassNames` and the option `ignore-parameter-types` of B021, named and matched
/// like A010's, which has no counterpart in Checkstyle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct IllegalThrows {
    /// The exception types reported in `throws` clauses, also when qualified with `java.lang`.
    pub illegal_class_names: Vec<String>,
    /// The types, by qualified name, of parameters that make a method's `throws` forced by an API, such as Mockito's
    /// `InvocationOnMock`, whose `callRealMethod()` declares `throws Throwable`. Empty by default, unlike A010's.
    pub ignore_parameter_types: Vec<String>,
}

impl Default for IllegalThrows {
    fn default() -> Self {
        IllegalThrows {
            illegal_class_names: strings(&["Error", "RuntimeException", "Throwable"]),
            ignore_parameter_types: Vec::new(),
        }
    }
}

/// The exception types B286 reports in `throw new` statements, also when qualified with `java.lang`; PMD
/// AvoidThrowingRawExceptionTypes's fixed list by default.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct RawExceptionThrown {
    pub illegal_class_names: Vec<String>,
}

impl Default for RawExceptionThrown {
    fn default() -> Self {
        RawExceptionThrown { illegal_class_names: strings(&["Error", "Exception", "RuntimeException", "Throwable"]) }
    }
}

/// The options `ignore-annotated` and `visibilities` of A065, which have no counterpart in IntelliJ SameReturnValue.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct SameReturnValue {
    /// The annotations, by qualified name, of methods to skip, such as those a framework calls for a fixed value.
    pub ignore_annotated: Vec<String>,
    /// The access modifiers of the methods checked.
    pub visibilities: Vec<AccessModifier>,
}

impl Default for SameReturnValue {
    fn default() -> Self {
        SameReturnValue {
            ignore_annotated: Vec::new(),
            visibilities: vec![AccessModifier::PackagePrivate, AccessModifier::Private],
        }
    }
}

/// The prefixes T007 reports at the start of test method names, case-sensitive; Error Prone
/// UnnecessaryTestMethodPrefix's `test` by default.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct TestMethodPrefix {
    pub prefixes: Vec<String>,
}

impl Default for TestMethodPrefix {
    fn default() -> Self {
        TestMethodPrefix { prefixes: strings(&["test"]) }
    }
}

/// Whether T068 allows the default display name for parameterized tests with a single argument, as GitHub issue #56
/// asks.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ParameterizedTestName {
    pub allow_default_for_single_argument: bool,
}

/// The option `ignore-annotated` of A002, which has no counterpart in Checkstyle FinalClass or PMD
/// ClassWithOnlyPrivateConstructorsShouldBeFinal.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct FinalClass {
    /// The annotations, by qualified name, of classes that frameworks subclass, such as JPA entities.
    pub ignore_annotated: Vec<String>,
}

/// Checkstyle VisibilityModifier's `ignoreAnnotationCanonicalNames`, `packageAllowed` and `protectedAllowed`, as
/// `ignore-annotated`, `package-private-allowed` and `protected-allowed` like the options of the other rules.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct VisibilityModifier {
    /// The annotations, by qualified name, that make a non-private field intended. A configured list replaces the
    /// default.
    pub ignore_annotated: Vec<String>,
    pub package_private_allowed: bool,
    pub protected_allowed: bool,
}

impl Default for VisibilityModifier {
    fn default() -> Self {
        VisibilityModifier {
            ignore_annotated: strings(&[
                "org.junit.Rule",
                "org.junit.ClassRule",
                "com.google.common.annotations.VisibleForTesting",
            ]),
            package_private_allowed: false,
            protected_allowed: false,
        }
    }
}

/// Checkstyle ConstantName's `applyToPublic`, `applyToProtected`, `applyToPackage` (as `apply-to-package-private`)
/// and `applyToPrivate`: whether constants with that access are checked.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ConstantName {
    pub apply_to_public: bool,
    pub apply_to_protected: bool,
    pub apply_to_package_private: bool,
    pub apply_to_private: bool,
}

impl Default for ConstantName {
    fn default() -> Self {
        ConstantName {
            apply_to_public: true,
            apply_to_protected: true,
            apply_to_package_private: true,
            apply_to_private: true,
        }
    }
}

impl ConstantName {
    /// Whether constants with the access modifier `access` are checked.
    pub fn applies_to(&self, access: AccessModifier) -> bool {
        match access {
            AccessModifier::Public => self.apply_to_public,
            AccessModifier::Protected => self.apply_to_protected,
            AccessModifier::PackagePrivate => self.apply_to_package_private,
            AccessModifier::Private => self.apply_to_private,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct AbbreviationInName {
    /// The longest abbreviation allowed, not counting the capital that starts the next word.
    pub allowed_abbreviation_length: u32,
}

impl Default for AbbreviationInName {
    fn default() -> Self {
        AbbreviationInName { allowed_abbreviation_length: 3 }
    }
}

/// The option `ignore-parameter-types` of A010, which has no counterpart in PMD SignatureDeclareThrowsException.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ThrowsException {
    /// The types, by qualified name, of parameters that make a method's `throws Exception` forced by an API, such as
    /// CDI's `InvocationContext`, whose `proceed()` declares it. A configured list replaces the default.
    pub ignore_parameter_types: Vec<String>,
}

impl Default for ThrowsException {
    fn default() -> Self {
        ThrowsException {
            ignore_parameter_types: strings(&[
                "jakarta.interceptor.InvocationContext",
                "javax.interceptor.InvocationContext",
            ]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct DeclarationUsageDistance {
    pub allowed_distance: u32,
}

impl Default for DeclarationUsageDistance {
    fn default() -> Self {
        DeclarationUsageDistance { allowed_distance: 3 }
    }
}

/// Checkstyle MagicNumber's `ignoreNumbers`, `ignoreAnnotation`, `ignoreHashCodeMethod` and `ignoreFieldDeclaration`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct MagicNumber {
    /// The numbers that are never magic.
    pub ignore_numbers: Vec<f64>,
    /// Whether numbers in annotations are allowed.
    pub ignore_annotation: bool,
    /// Whether numbers in `hashCode()` methods are allowed.
    pub ignore_hash_code_method: bool,
    /// Whether numbers in the declarations of fields of classes, records, anonymous classes and compact source files
    /// are allowed.
    pub ignore_field_declaration: bool,
}

impl Default for MagicNumber {
    fn default() -> Self {
        MagicNumber {
            ignore_numbers: vec![-1.0, 0.0, 1.0, 2.0],
            ignore_annotation: false,
            ignore_hash_code_method: false,
            ignore_field_declaration: false,
        }
    }
}

/// Checkstyle ParameterNumber's `max`, `ignoreAnnotatedBy` (as `ignore-annotated`, like the options of A002 and C011)
/// and `ignoreOverriddenMethods`, and the option `max-constructor` of C010, which has no counterpart in Checkstyle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ParameterNumber {
    /// The most parameters a method, and unless `max_constructor` is set a constructor, may have.
    pub max: u32,
    /// The most parameters a constructor may have, such as one that injects dependencies.
    pub max_constructor: Option<u32>,
    /// The annotations, by qualified name, of methods and constructors to skip, such as `jakarta.inject.Inject`.
    pub ignore_annotated: Vec<String>,
    /// Whether methods annotated with `@Override`, whose parameters a supertype fixes, are skipped.
    pub ignore_overridden_methods: bool,
}

impl Default for ParameterNumber {
    fn default() -> Self {
        ParameterNumber {
            max: 7,
            max_constructor: None,
            ignore_annotated: Vec::new(),
            ignore_overridden_methods: false,
        }
    }
}

/// Checkstyle RecordComponentNumber's `max` and `accessModifiers`, and the options `ignore-annotated`, named and
/// matched like A003's, and `ignore-name-patterns` of C011, which have no counterpart in Checkstyle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct RecordComponentNumber {
    /// The most components a record may have.
    pub max: u32,
    /// The annotations, by qualified name, of records to skip, such as records bound to JSON or templates.
    pub ignore_annotated: Vec<String>,
    /// The names of records to skip, such as `.*Request`, as regular expressions that match the whole simple name.
    pub ignore_name_patterns: Vec<NamePattern>,
    /// The access modifiers of the records checked.
    pub access_modifiers: Vec<AccessModifier>,
}

impl Default for RecordComponentNumber {
    fn default() -> Self {
        RecordComponentNumber {
            max: 8,
            ignore_annotated: Vec::new(),
            ignore_name_patterns: Vec::new(),
            access_modifiers: vec![
                AccessModifier::Public,
                AccessModifier::Protected,
                AccessModifier::PackagePrivate,
                AccessModifier::Private,
            ],
        }
    }
}

/// The access levels of Checkstyle's access modifier options, where `package-private` (Checkstyle's `package`) is the
/// access without modifier, spelt as in B285's `visibilities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessModifier {
    Public,
    Protected,
    PackagePrivate,
    Private,
}

/// A regular expression that a name matches as a whole, as `.*Request` matches `OrderRequest` but not
/// `OrderRequestRow`. Keeps the pattern as configured, for messages.
#[derive(Debug, Clone)]
pub struct NamePattern {
    whole: Regex,
    /// The pattern as configured, without the anchors and suffix added to match whole names.
    configured: String,
}

impl NamePattern {
    fn new(pattern: &str) -> Result<Self, String> {
        NamePattern::followed_by(pattern, "")
    }

    /// The `pattern` as configured followed by the regular expression `suffix`, with errors that show the pattern
    /// as configured.
    fn followed_by(pattern: &str, suffix: &str) -> Result<Self, String> {
        compile(pattern)?;
        match Regex::new(&format!("^(?:{pattern}){suffix}$")) {
            Ok(whole) => Ok(NamePattern { whole, configured: pattern.to_string() }),
            Err(e) => Err(format!("invalid pattern `{pattern}` as a whole name: {e}")),
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        self.whole.is_match(name)
    }

    /// The pattern as configured (without the suffix of [`NamePattern::followed_by`]), for messages.
    pub fn as_configured(&self) -> &str {
        &self.configured
    }
}

impl PartialEq for NamePattern {
    fn eq(&self, other: &Self) -> bool {
        self.whole.as_str() == other.whole.as_str()
    }
}

impl<'de> Deserialize<'de> for NamePattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NamePattern::new(&String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

/// A regular expression searched for in a name, as `Manager$` is found in `UserManager` and `^get[A-Z]` in `getName`:
/// unlike [`NamePattern`], it matches the whole name only if anchored with `^…$`.
#[derive(Debug, Clone)]
pub struct SearchPattern(Regex);

impl SearchPattern {
    pub fn is_found_in(&self, name: &str) -> bool {
        self.0.is_match(name)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl PartialEq for SearchPattern {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl<'de> Deserialize<'de> for SearchPattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let pattern = String::deserialize(deserializer)?;
        Ok(SearchPattern(compile(&pattern).map_err(de::Error::custom)?))
    }
}

/// The regular expression `pattern`, with an error that shows it as configured.
fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|e| format!("invalid pattern `{pattern}`: {e}"))
}

/// Checkstyle JavaNCSS's `methodMaximum`, `classMaximum`, `recordMaximum` and `fileMaximum`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct JavaNcss {
    pub method_maximum: u32,
    pub class_maximum: u32,
    pub record_maximum: u32,
    pub file_maximum: u32,
}

impl Default for JavaNcss {
    fn default() -> Self {
        JavaNcss { method_maximum: 50, class_maximum: 1500, record_maximum: 150, file_maximum: 2000 }
    }
}

/// PMD's `reportLevel`: methods whose complexity reaches it are reported.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct CognitiveComplexity {
    pub report_level: u32,
}

impl Default for CognitiveComplexity {
    fn default() -> Self {
        CognitiveComplexity { report_level: 15 }
    }
}

/// The time source B148's fix calls instead of adding `ZoneId.systemDefault()`, which has no counterpart in the tools
/// B148 follows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "DefaultTimeZoneFields")]
pub struct DefaultTimeZone {
    /// The expressions, such as `TimeSource.currentDate()`, that replace the `now()` call of a class, by its
    /// qualified name (`java.time.LocalDate`), one of those B148 reports.
    pub replacements: BTreeMap<String, String>,
    /// The class, by qualified name, that the fix imports with a replacement, such as `com.example.TimeSource`.
    pub import: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct DefaultTimeZoneFields {
    #[serde(deserialize_with = "time_classes")]
    replacements: BTreeMap<String, String>,
    #[serde(deserialize_with = "qualified_import")]
    import: Option<String>,
}

impl TryFrom<DefaultTimeZoneFields> for DefaultTimeZone {
    type Error = String;

    fn try_from(fields: DefaultTimeZoneFields) -> Result<Self, String> {
        if let Some(class) = &fields.import
            && fields.replacements.is_empty()
        {
            return Err(format!("`import = \"{class}\"` needs `replacements` that use it"));
        }
        Ok(DefaultTimeZone { replacements: fields.replacements, import: fields.import })
    }
}

fn time_classes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<String, String>, D::Error> {
    let replacements = BTreeMap::<String, String>::deserialize(deserializer)?;
    match replacements.keys().find(|class| !default_time_zone::CLASSES.contains(&class.as_str())) {
        Some(class) => Err(de::Error::custom(format!(
            "unknown type `{class}`, expected one of `{}`",
            default_time_zone::CLASSES.join("`, `")
        ))),
        None => Ok(replacements),
    }
}

fn qualified_import<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let class = String::deserialize(deserializer)?;
    if !class.contains('.') {
        return Err(de::Error::custom(format!("`import` must be a qualified class name, not `{class}`")));
    }
    Ok(Some(class))
}

/// Which methods B285 reports, and where else than in Java code the project uses methods.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct UnusedMethod {
    /// The visibilities of the methods reported.
    pub visibilities: Vec<Visibility>,
    /// Annotations (by simple name) that make the methods of the annotated class, or a method with an annotated
    /// parameter, entry points that frameworks call.
    pub entry_point_annotations: Vec<String>,
    /// Methods that are entry points, as `Class.method` with `*` for any characters, such as `*Dto.get*`.
    pub entry_point_patterns: Vec<String>,
    /// The files besides Java files, as globs relative to the directory of `jtk.toml`, whose words count as uses of
    /// methods of that name and, as in templates, of getters of that property.
    pub used_in: Vec<String>,
}

impl Default for UnusedMethod {
    /// The entry points of Jakarta EE and Quarkus that are not annotated methods, and the directories of their
    /// templates and resources.
    fn default() -> Self {
        UnusedMethod {
            visibilities: vec![Visibility::Public, Visibility::Protected, Visibility::PackagePrivate],
            entry_point_annotations: strings(&[
                // CDI: observer and disposer methods.
                "Observes",
                "ObservesAsync",
                "Disposes",
                // JAX-RS providers: exception mappers, filters, interceptors, message body readers and writers.
                "Provider",
                // JPA attribute converters, servlets, filters and listeners, interceptors, decorators, message-driven
                // beans, JSF converters and validators, WebSocket endpoints.
                "Converter",
                "WebServlet",
                "WebFilter",
                "WebListener",
                "Interceptor",
                "Decorator",
                "MessageDriven",
                "FacesConverter",
                "FacesValidator",
                "ServerEndpoint",
                // Quarkus: classes used by reflection, Qute template data, configuration mappings.
                "RegisterForReflection",
                "TemplateData",
                "ConfigMapping",
            ]),
            entry_point_patterns: Vec::new(),
            used_in: strings(&["**/src/main/resources/**", "**/src/main/webapp/**"]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Visibility {
    Public,
    Protected,
    PackagePrivate,
}

/// The names X005 forbids, and the annotations of declarations it skips.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ForbiddenName {
    pub forbidden: Vec<ForbiddenPattern>,
    /// Annotations (qualified) of declarations whose names are not checked.
    pub ignore_annotated: Vec<String>,
}

/// A forbidden name of one kind of declaration and access, and why it is forbidden.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForbiddenPattern {
    #[serde(default)]
    pub kind: DeclarationKind,
    pub pattern: SearchPattern,
    /// The access levels of the declarations checked, all if empty.
    #[serde(default)]
    pub visibility: Vec<AccessModifier>,
    /// The reason, or what to name the declaration instead, shown after the name.
    pub message: Option<String>,
}

impl ForbiddenPattern {
    /// Whether the entry forbids the name of a declaration of the kind and access.
    pub fn forbids(&self, kind: DeclarationKind, access: AccessModifier, name: &str) -> bool {
        self.kind == kind
            && (self.visibility.is_empty() || self.visibility.contains(&access))
            && self.pattern.is_found_in(name)
    }
}

/// The kinds of declarations whose names X005 checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeclarationKind {
    #[default]
    Method,
    /// Classes, interfaces, enums, records and annotation types.
    Type,
    Field,
}

impl DeclarationKind {
    /// The kind as messages name it, such as `Method` in "Method name 'x' is forbidden".
    pub fn label(self) -> &'static str {
        match self {
            DeclarationKind::Method => "Method",
            DeclarationKind::Type => "Type",
            DeclarationKind::Field => "Field",
        }
    }
}

/// The options of R002 and R003, which check REST names (query parameter names, path segments): the pattern names
/// must match as a whole, and the annotations (qualified) of types that are skipped with their nested types, by
/// default REST clients, which follow the conventions of the API they call. A missing option takes the rule's default,
/// as the rules' default patterns differ.
#[derive(Debug, Clone, PartialEq)]
pub struct RestNamePattern {
    pub pattern: NamePattern,
    pub ignore_annotated: Vec<String>,
}

/// R002's default pattern: lower camel case.
const QUERY_PARAM_NAME: &str = "[a-z][a-zA-Z0-9]*";

/// R003's default pattern: kebab-case.
const PATH_SEGMENT_NAME: &str = "[a-z0-9]+(-[a-z0-9]+)*";

impl RestNamePattern {
    /// The options with the pattern, skipping REST clients.
    fn new(pattern: &str) -> Self {
        RestNamePattern {
            pattern: NamePattern::new(pattern).expect("valid pattern"),
            ignore_annotated: strings(&[super::rest::REGISTER_REST_CLIENT]),
        }
    }

    /// The configured options, the missing ones taken from the defaults.
    fn deserialize_over<'de, D: Deserializer<'de>>(deserializer: D, defaults: Self) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "kebab-case")]
        struct Configured {
            pattern: Option<NamePattern>,
            ignore_annotated: Option<Vec<String>>,
        }
        let configured = Configured::deserialize(deserializer)?;
        Ok(RestNamePattern {
            pattern: configured.pattern.unwrap_or(defaults.pattern),
            ignore_annotated: configured.ignore_annotated.unwrap_or(defaults.ignore_annotated),
        })
    }
}

fn query_param_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<RestNamePattern, D::Error> {
    RestNamePattern::deserialize_over(deserializer, RestNamePattern::new(QUERY_PARAM_NAME))
}

fn path_segment_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<RestNamePattern, D::Error> {
    RestNamePattern::deserialize_over(deserializer, RestNamePattern::new(PATH_SEGMENT_NAME))
}

/// The options of R004, which prefers Quarkus REST's parameter annotations to Jakarta REST's.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct JaxRsParamAnnotation {
    /// Whether every file is checked, not only those that import from `org.jboss.resteasy.reactive`.
    pub quarkus_rest: bool,
    /// The annotations, by qualified name, of types skipped with their nested types, by default REST clients. A
    /// configured list replaces the default.
    pub ignore_annotated: Vec<String>,
}

impl Default for JaxRsParamAnnotation {
    fn default() -> Self {
        JaxRsParamAnnotation { quarkus_rest: false, ignore_annotated: strings(&[super::rest::REGISTER_REST_CLIENT]) }
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// The option `record-packages` of R005, the packages whose records' components are checked besides query
/// parameters.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ImplicitlyNullable {
    pub record_packages: PackagePatterns,
}

/// Globs of package names, segments separated by dots: `*` matches within a segment, and `**` any segments, so
/// `**.api` matches `api` and `com.acme.api`, and `com.acme.*` matches `com.acme.items` but not `com.acme.items.api`.
#[derive(Debug, Clone, Default)]
pub struct PackagePatterns {
    globs: globset::GlobSet,
    configured: Vec<String>,
}

impl PackagePatterns {
    pub fn matches(&self, package: &str) -> bool {
        !package.is_empty() && self.globs.is_match(package.replace('.', "/"))
    }
}

impl PartialEq for PackagePatterns {
    fn eq(&self, other: &Self) -> bool {
        self.configured == other.configured
    }
}

impl<'de> Deserialize<'de> for PackagePatterns {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let configured = Vec::<String>::deserialize(deserializer)?;
        let paths: Vec<String> = configured.iter().map(|pattern| pattern.replace('.', "/")).collect();
        let globs = crate::config::glob_set(&paths).map_err(de::Error::custom)?;
        Ok(PackagePatterns { globs, configured })
    }
}

/// The options of J002: the most visible access the no-arg constructor of an entity may have, by default `protected`
/// as the JPA specification requires, and whether public constructors are forbidden altogether.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct EntityConstructorVisibility {
    pub no_arg_visibility: AccessModifier,
    pub forbid_public: bool,
}

impl Default for EntityConstructorVisibility {
    fn default() -> Self {
        EntityConstructorVisibility { no_arg_visibility: AccessModifier::Protected, forbid_public: false }
    }
}

/// The package dependency rules of X011.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ImportControl {
    pub rules: Vec<DependencyRule>,
}

/// A rule on the packages that the files of the packages `from` may reference: none of `forbid`, or only those of
/// `allow-only`, except those of `except`, and only among the packages of `within`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "DependencyRuleFields")]
pub struct DependencyRule {
    pub from: PackageMatcher,
    pub forbid: Vec<PackageMatcher>,
    pub allow_only: Vec<PackageMatcher>,
    pub except: Vec<PackageMatcher>,
    /// The referenced packages the rule checks, all if empty.
    pub within: Vec<PackageMatcher>,
    /// Why the rule exists, appended to the message.
    pub because: Option<String>,
}

/// Why a [`DependencyRule`] forbids referencing a package.
pub enum DependencyViolation<'r> {
    /// The package matches this pattern of `forbid`.
    Forbidden(&'r PackageMatcher),
    /// The package matches none of `allow-only`.
    NotAllowed,
}

impl DependencyRule {
    /// Why the rule forbids referencing the package, if it does.
    pub fn forbids(&self, package: &str) -> Option<DependencyViolation<'_>> {
        let checked = self.within.is_empty() || first_match(&self.within, package).is_some();
        if !checked || first_match(&self.except, package).is_some() {
            return None;
        }
        match first_match(&self.forbid, package) {
            Some(forbidden) => Some(DependencyViolation::Forbidden(forbidden)),
            None if !self.allow_only.is_empty() && first_match(&self.allow_only, package).is_none() => {
                Some(DependencyViolation::NotAllowed)
            }
            None => None,
        }
    }
}

fn first_match<'p>(patterns: &'p [PackageMatcher], package: &str) -> Option<&'p PackageMatcher> {
    patterns.iter().find(|pattern| pattern.matches(package))
}

/// The fields of a [`DependencyRule`] as configured, before checking that it forbids something.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct DependencyRuleFields {
    from: PackageMatcher,
    #[serde(default)]
    forbid: OneOrMore,
    #[serde(default)]
    allow_only: OneOrMore,
    #[serde(default)]
    except: OneOrMore,
    within: Option<OneOrMore>,
    because: Option<String>,
}

impl TryFrom<DependencyRuleFields> for DependencyRule {
    type Error = String;

    fn try_from(fields: DependencyRuleFields) -> Result<Self, String> {
        let from = fields.from.as_configured();
        if fields.forbid.0.is_empty() && fields.allow_only.0.is_empty() {
            return Err(format!("the rule from `{from}` needs `forbid` or `allow-only`"));
        }
        let within = match fields.within {
            Some(OneOrMore(within)) if within.is_empty() => {
                return Err(format!("the rule from `{from}` has an empty `within`, which would check nothing"));
            }
            Some(OneOrMore(within)) => within,
            None => Vec::new(),
        };
        Ok(DependencyRule {
            from: fields.from,
            forbid: fields.forbid.0,
            allow_only: fields.allow_only.0,
            except: fields.except.0,
            within,
            because: fields.because,
        })
    }
}

/// Package patterns given as one string or a list of them.
#[derive(Default)]
struct OneOrMore(Vec<PackageMatcher>);

impl<'de> Deserialize<'de> for OneOrMore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = OneOrMore;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a package pattern or a list of them")
            }

            fn visit_str<E: de::Error>(self, pattern: &str) -> Result<OneOrMore, E> {
                Ok(OneOrMore(vec![PackageMatcher::new(pattern).map_err(E::custom)?]))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<OneOrMore, A::Error> {
                let mut patterns = Vec::new();
                while let Some(pattern) = seq.next_element()? {
                    patterns.push(pattern);
                }
                Ok(OneOrMore(patterns))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// A package name pattern in ArchUnit's syntax (as its `PackageMatcher`): segments separated by `.`, where `*` matches
/// one or more characters within a segment (`*.api` matches `orders.api`, `api*` matches `apiv2` but not `api`) and
/// `..` any number of whole segments, none included (`com.example..api..` matches `com.example.api`,
/// `com.example.orders.api` and `com.example.api.dto`; `..internal..` matches every package with a segment
/// `internal`). Without wildcards, it matches exactly that package, not its subpackages. Unlike the globs of
/// [`PackagePatterns`] (`**`), the syntax of ArchUnit rules, which X011's rules mirror.
#[derive(Debug, Clone)]
pub struct PackageMatcher {
    parts: Vec<PatternPart>,
    configured: String,
}

#[derive(Debug, Clone)]
enum PatternPart {
    /// One segment, as a regular expression matching the whole segment.
    Segment(Regex),
    /// Any number of segments.
    AnySegments,
}

impl PackageMatcher {
    fn new(pattern: &str) -> Result<Self, String> {
        let invalid = |reason: &str| format!("invalid package pattern `{pattern}`: {reason}");
        if let Some(c) = pattern.chars().find(|&c| !(c.is_alphanumeric() || matches!(c, '_' | '$' | '*' | '.'))) {
            return Err(invalid(&format!("unexpected `{c}`")));
        }
        if pattern.contains("...") {
            return Err(invalid("`...`"));
        }
        let mut parts = Vec::new();
        for (i, wildcard_separated) in pattern.split("..").enumerate() {
            if i > 0 {
                parts.push(PatternPart::AnySegments);
            }
            if wildcard_separated.is_empty() {
                continue;
            }
            for segment in wildcard_separated.split('.') {
                if segment.is_empty() {
                    return Err(invalid("empty segment"));
                }
                let regex = segment.split('*').map(regex::escape).collect::<Vec<_>>().join(r"[^.]+");
                parts.push(PatternPart::Segment(Regex::new(&format!("^{regex}$")).expect("escaped segment")));
            }
        }
        if parts.is_empty() {
            return Err(invalid("empty"));
        }
        Ok(PackageMatcher { parts, configured: pattern.to_string() })
    }

    /// Whether the package, `""` for the default package, matches the pattern.
    pub fn matches(&self, package: &str) -> bool {
        let segments: Vec<&str> = if package.is_empty() { Vec::new() } else { package.split('.').collect() };
        matches_parts(&self.parts, &segments)
    }

    /// The pattern as configured, for messages.
    pub fn as_configured(&self) -> &str {
        &self.configured
    }
}

fn matches_parts(parts: &[PatternPart], segments: &[&str]) -> bool {
    match parts.split_first() {
        None => segments.is_empty(),
        Some((PatternPart::AnySegments, rest)) => {
            (0..=segments.len()).any(|skip| matches_parts(rest, &segments[skip..]))
        }
        Some((PatternPart::Segment(regex), rest)) => {
            segments.split_first().is_some_and(|(first, others)| regex.is_match(first) && matches_parts(rest, others))
        }
    }
}

impl PartialEq for PackageMatcher {
    fn eq(&self, other: &Self) -> bool {
        self.configured == other.configured
    }
}

impl<'de> Deserialize<'de> for PackageMatcher {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        PackageMatcher::new(&String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}
