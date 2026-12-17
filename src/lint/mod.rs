//! The linter: reports rule violations found in the syntax tree of the hand-written parser.
//!
//! Rules cover what the formatter does not: layout is left to `jtk` formatting (see `docs/regel-analyse.md`).

mod bugs;
mod class_reference;
mod complexity;
mod concurrency;
mod custom;
mod declarations;
mod design;
mod exceptions;
mod fix;
mod imports;
mod jpa;
mod logging;
mod modernization;
mod names;
mod naming;
mod options;
mod project;
mod rest;
mod security;
mod simplifications;
mod suppression;
mod testing;
mod tree;

use std::path::Path;
use std::sync::Arc;

use crate::formatter::FormatError;

/// Defines the rules with their code and the equivalent Checkstyle checks and PMD rules, whose suppressions also
/// apply to them. The PMD names are those of PMD 7.29, including the deprecated names PMD still accepts.
macro_rules! rules {
    ($($rule:ident $code:literal [$($checkstyle:literal),*] [$($pmd:literal),*],)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Rule {
            $($rule,)*
        }

        impl Rule {
            pub const ALL: &[Rule] = &[$(Rule::$rule,)*];

            pub fn code(self) -> &'static str {
                match self {
                    $(Rule::$rule => $code,)*
                }
            }

            fn checkstyle_names(self) -> &'static [&'static str] {
                match self {
                    $(Rule::$rule => &[$($checkstyle),*],)*
                }
            }

            fn pmd_names(self) -> &'static [&'static str] {
                match self {
                    $(Rule::$rule => &[$($pmd),*],)*
                }
            }
        }
    };
}

rules! {
    StarImport "I001" ["AvoidStarImport"] [],
    IllegalImport "I002" ["IllegalImport"] ["DontImportSun"],
    StaticImport "I003" ["AvoidStaticImport"] [],
    FullyQualifiedType "I005" ["UnnecessaryFullyQualifiedType"] ["UnnecessaryFullyQualifiedName"],
    EqualsHashCode "B001" ["EqualsHashCode"] ["OverrideBothEqualsAndHashcode"],
    CovariantEquals "B002" ["CovariantEquals"] [],
    EmptyCatch "B003" ["EmptyCatchBlock"] ["EmptyCatchBlock"],
    FallThrough "B004" ["FallThrough"] ["ImplicitSwitchFallThrough"],
    MissingSwitchDefault "B005" ["MissingSwitchDefault"] ["SwitchStmtsShouldHaveDefault", "NonExhaustiveSwitch"],
    DefaultComesLast "B006" ["DefaultComesLast"] ["DefaultLabelNotLastInSwitch"],
    StringLiteralEquality "B007" ["StringLiteralEquality"] ["UseEqualsToCompareStrings"],
    EqualsAvoidNull "B008" ["EqualsAvoidNull"] ["LiteralsFirstInComparisons"],
    EqualsNull "B009" [] ["EqualsNull"],
    FinallyExit "B010" [] ["ReturnFromFinallyBlock", "DoNotThrowExceptionInFinally"],
    IdenticalOperands "B011" [] [],
    InnerAssignment "B012" ["InnerAssignment"] ["AssignmentInOperand"],
    ParameterAssignment "B013" ["ParameterAssignment"] ["AvoidReassigningParameters"],
    ModifiedControlVariable "B014" ["ModifiedControlVariable"] ["AvoidReassigningLoopVariables"],
    JumbledIncrementer "B015" [] ["JumbledIncrementer"],
    NullCheck "B016" [] ["MisplacedNullCheck", "BrokenNullCheck"],
    BigDecimalDouble "B017" [] ["AvoidDecimalLiteralsInBigDecimalConstructor"],
    SuspiciousOctalEscape "B018" [] ["SuspiciousOctalEscape"],
    DoubleCheckedLocking "B019" [] ["DoubleCheckedLocking"],
    IllegalCatch "B020" ["IllegalCatch"] ["AvoidCatchingThrowable", "AvoidCatchingGenericException", "AvoidCatchingNPE"],
    IllegalThrows "B021" ["IllegalThrows"] [],
    PrintStackTrace "B022" [] ["AvoidPrintStackTrace", "SystemPrintln"],
    LostCause "B023" ["NoCauseGetMessageInExceptionConstructor"] ["PreserveStackTrace"],
    MissingSuperCall "B024" ["SuperClone", "SuperFinalize"] ["ProperCloneImplementation", "FinalizeDoesNotCallSuperFinalize"],
    DoubleBraceInitialization "B025" ["AvoidDoubleBraceInitialization"] ["DoubleBraceInitialization"],
    UnusedLocalVariable "B026" ["UnusedLocalVariable"] ["UnusedLocalVariable", "UnusedAssignment"],
    UnusedPrivateMember "B027" ["UnusedPrivateField"] ["UnusedPrivateField", "UnusedPrivateMethod"],
    UnusedParameter "B028" [] ["UnusedFormalParameter"],
    OperatorPrecedence "B030" [] [],
    PatternVariableAssignment "B031" ["PatternVariableAssignment"] [],
    MissingNullCase "B032" ["MissingNullCaseInSwitch"] [],
    Finalizer "B033" ["NoFinalizer"] [],
    Clone "B034" ["NoClone"] [],
    MissingBraces "S001" ["NeedBraces"] ["ControlStatementBraces"],
    SimplifyBooleanReturn "S002" ["SimplifyBooleanReturn"] ["SimplifyBooleanReturns"],
    SimplifyBooleanExpression "S003" ["SimplifyBooleanExpression"] ["SimplifyBooleanExpressions", "SimplifiedTernary"],
    CollapsibleIf "S004" [] ["CollapsibleIfStatements"],
    LocalBeforeReturn "S005" [] ["UnnecessaryLocalBeforeReturn"],
    UnnecessaryParentheses "S006" ["UnnecessaryParentheses"] ["UselessParentheses"],
    UnnecessarySemicolon "S007" [
        "EmptyStatement",
        "UnnecessarySemicolonAfterOuterTypeDeclaration",
        "UnnecessarySemicolonAfterTypeMemberDeclaration",
        "UnnecessarySemicolonInEnumeration",
        "UnnecessarySemicolonInTryWithResources"
    ] ["UnnecessarySemicolon", "EmptyControlStatement"],
    RedundantModifier "S008" ["RedundantModifier"] ["UnnecessaryModifier"],
    AnnotationAfterModifier "S009" ["ModifierOrder"] [],
    UnnecessaryReturn "S010" [] ["UnnecessaryReturn"],
    SuperConstructorCall "S011" ["AvoidNoArgumentSuperConstructorCall"] [],
    ExplicitInitialization "S012" ["ExplicitInitialization"] ["RedundantFieldInitializer"],
    MultipleDeclarations "S013" ["MultipleVariableDeclarations"] ["OneDeclarationPerLine"],
    ArrayTypeStyle "S014" ["ArrayTypeStyle"] [],
    LiteralCase "S015" ["UpperEll", "HexLiteralCase", "NumericalPrefixesInfixesSuffixesCharacterCase"] [],
    EmptyBlock "S017" ["EmptyBlock"] ["EmptyControlStatement", "UnconditionalIfStatement"],
    NestedBlock "S018" ["AvoidNestedBlocks"] [],
    UnnecessaryInstantiation "S019" [] ["StringInstantiation", "PrimitiveWrapperInstantiation"],
    NullCheckBeforeInstanceof "S020" ["UnnecessaryNullCheckWithInstanceOf"] ["SimplifyConditional"],
    ExpressionLambda "S021" ["ExpressionOverBlockLambda"] [],
    InstanceofPattern "M001" [] [],
    EnhancedSwitch "M002" ["UseEnhancedSwitch"] [],
    WhenGuard "M003" ["WhenShouldBeUsed"] [],
    DiamondOperator "M004" [] ["UseDiamondOperator"],
    RecordPatternTypeArguments "M005" ["UnnecessaryTypeArgumentsWithRecordPattern"] [],
    UseVar "M006" [] [],
    EnhancedFor "M007" [] ["ForLoopCanBeForeach"],
    UnnamedVariable "M008" [
        "UnusedCatchParameterShouldBeUnnamed",
        "UnusedLambdaParameterShouldBeUnnamed",
        "UnusedTryResourceShouldBeUnnamed"
    ] [],
    TextBlock "M009" [] [],
    IdenticalCatch "M010" [] ["IdenticalCatchBranches"],
    FinalParameters "M011" ["FinalParameters"] ["MethodArgumentCouldBeFinal"],
    FinalField "M012" [] ["ImmutableField"],
    MissingDeprecated "M013" ["MissingDeprecated"] [],
    SealedPermits "M014" ["SealedShouldHavePermitsList"] [],
    FinalLocalVariable "M015" ["FinalLocalVariable"] ["LocalVariableCouldBeFinal"],
    UnnecessaryPermits "M016" ["UnnecessaryPermitsClause"] [],
    TypeName "N001" ["TypeName"] ["ClassNamingConventions"],
    MethodName "N002" ["MethodName"] ["MethodNamingConventions"],
    MemberName "N003" ["MemberName"] ["FieldNamingConventions"],
    ConstantName "N004" ["ConstantName"] ["FieldNamingConventions"],
    StaticVariableName "N005" ["StaticVariableName"] ["FieldNamingConventions"],
    LocalVariableName "N006" ["LocalVariableName", "LocalFinalVariableName"] ["LocalVariableNamingConventions"],
    ParameterName "N007" ["ParameterName", "LambdaParameterName"] ["FormalParameterNamingConventions"],
    CatchParameterName "N008" ["CatchParameterName"] ["LocalVariableNamingConventions"],
    PatternVariableName "N009" ["PatternVariableName"] ["LocalVariableNamingConventions"],
    RecordComponentName "N010" ["RecordComponentName"] [],
    TypeParameterName "N011" [
        "ClassTypeParameterName",
        "MethodTypeParameterName",
        "InterfaceTypeParameterName",
        "RecordTypeParameterName"
    ] ["GenericsNaming"],
    PackageName "N012" ["PackageName"] ["PackageCase"],
    AbbreviationInName "N013" ["AbbreviationAsWordInName"] [],
    IllegalIdentifier "N014" ["IllegalIdentifierName"] [],
    UtilityClassConstructor "A001" ["HideUtilityClassConstructor"] ["InstantiableUtilityClass", "UseUtilityClass"],
    FinalClass "A002" ["FinalClass"] ["ClassWithOnlyPrivateConstructorsShouldBeFinal"],
    VisibilityModifier "A003" ["VisibilityModifier"] [],
    MutableException "A004" ["MutableException"] [],
    ConstantInterface "A005" ["InterfaceIsType"] ["ConstantsInInterface"],
    OneTopLevelClass "A006" ["OneTopLevelClass"] [],
    PackageDirectory "A007" ["PackageDeclaration"] [],
    OverloadOrder "A008" ["OverloadMethodsDeclarationOrder"] [],
    ConstructorGrouping "A109" ["ConstructorsDeclarationGrouping"] [],
    ThrowsException "A010" [] ["SignatureDeclareThrowsException"],
    AbstractWithoutAbstract "A011" [] ["AbstractClassWithoutAbstractMethod"],
    DeclarationUsageDistance "A014" ["VariableDeclarationUsageDistance"] [],
    MagicNumber "A015" ["MagicNumber"] [],
    OuterTypeFilename "A017" ["OuterTypeFilename"] [],
    CyclomaticComplexity "C001" ["CyclomaticComplexity"] ["CyclomaticComplexity"],
    BooleanExpressionComplexity "C003" ["BooleanExpressionComplexity"] [],
    JavaNcss "C004" ["JavaNCSS"] ["NcssCount"],
    ExecutableStatementCount "C005" ["ExecutableStatementCount"] [],
    MethodLength "C006" ["MethodLength"] [],
    FileLength "C007" ["FileLength"] [],
    LambdaBodyLength "C008" ["LambdaBodyLength"] [],
    AnonInnerLength "C009" ["AnonInnerLength"] [],
    ParameterNumber "C010" ["ParameterNumber"] ["ExcessiveParameterList"],
    RecordComponentNumber "C011" ["RecordComponentNumber"] [],
    OuterTypeNumber "C013" ["OuterTypeNumber"] [],
    NestedIfDepth "C014" ["NestedIfDepth"] ["AvoidDeeplyNestedIfStmts"],
    NestedForDepth "C015" ["NestedForDepth"] [],
    NestedTryDepth "C016" ["NestedTryDepth"] [],
    ThrowsCount "C021" ["ThrowsCount"] [],
    CognitiveComplexity "C022" [] ["CognitiveComplexity"],
    ProtectedInFinalClass "A044" [] ["ProtectedMemberInFinalClass", "AvoidProtectedFieldInFinalClass", "AvoidProtectedMethodInFinalClassNotExtending"],
    MutablePublicArray "A059" [] [],
    EqualsSelfCall "B035" [] [],
    CompareToConstant "B054" [] [],
    NanComparison "B078" [] ["ComparisonWithNaN"],
    ConstantBitmask "B086" [] [],
    ConstantComparison "B087" [] [],
    OddnessCheck "B090" [] [],
    ConstantOverflow "B093" [] [],
    DivisionByZero "B096" [] [],
    RandomCastToInt "B101" [] [],
    XorPower "B108" [] [],
    StringBuilderChar "B140" [] ["StringBufferInstantiationWithChar"],
    RegexDot "B142" [] [],
    InvalidRegex "B143" [] [],
    SuspiciousDatePattern "B150" [] [],
    CollectionWithItself "B168" [] [],
    LabelInSwitch "B205" [] ["NonCaseLabelInSwitch"],
    ExceptionNotThrown "B219" [] [],
    SerialVersionUid "B241" [] [],
    ThrowNull "B280" [] [],
    UnusedMethod "B285" [] [],
    RawExceptionThrown "B286" [] ["AvoidThrowingRawExceptionTypes"],
    ThreadRun "K001" [] ["DontCallThreadRun"],
    ThreadNotStarted "K002" [] [],
    ThreadStop "K006" [] [],
    InterruptedInCatch "K010" [] [],
    WaitNotInLoop "K016" [] [],
    WaitOnCondition "K023" [] [],
    LockWithoutTry "K024" [] [],
    SynchronizeOnNonFinal "K026" [] [],
    SynchronizeOnValueBased "K027" [] [],
    StaticFieldInstanceLock "K042" [] [],
    NonAtomicVolatile "K043" [] [],
    StaticFormatter "K047" [] ["UnsynchronizedStaticFormatter"],
    ZeroCorePool "K058" [] [],
    ForeignLoggerClass "L002" [] [],
    PlaceholderCount "L004" [] ["InvalidLogMessageFormat"],
    ThrowableNotLast "L006" [] [],
    LogGuardLevel "L009" [] [],
    StringFormatted "M038" [] [],
    PathOf "M043" [] [],
    MethodNamedLikeClass "N015" [] ["MethodWithSameNameAsEnclosingClass"],
    ExtendsObject "S028" [] ["ExtendsObject"],
    DuplicateThrows "S036" [] [],
    StaticViaInstance "S047" [] [],
    UnnecessaryBreak "S056" [] [],
    UnnecessaryContinue "S057" [] [],
    UnusedLabel "S059" [] ["UnusedLabel"],
    NegatedComparison "S070" [] ["LogicInversion"],
    CastToPatternVariable "S102" [] [],
    SizeEqualsZero "S113" [] ["UseCollectionIsEmpty"],
    IdentityConversion "S129" [] [],
    ArrayCreationInInitializer "S137" [] ["UseShortArrayInitializer"],
    TestWithoutAnnotation "T001" [] ["DetachedTestCase", "UnitTestShouldUseTestAnnotation"],
    NonStaticClassFixture "T004" [] [],
    MalformedTest "T005" [] ["JUnitJupiterTestNoPrivateModifier"],
    MixedJunitVersions "T009" [] ["WrongTestAnnotation"],
    SwallowedAssertion "T025" [] [],
    AssertArgumentOrder "T032" [] ["AssertEqualsArgumentOrder"],
    AssertEqualsOnArrays "T033" [] [],
    SelfAssertion "T035" [] [],
    SimplifiableAssertion "T037" [] ["SimplifiableTestAssertion"],
    AssertStatementInTest "T040" [] ["AssertStatementInTest"],
    AssertjMethodResult "T049" [] [],
    StaticMock "T060" [] [],
    IncompleteMockitoCall "T062" [] [],
    HardcodedCryptoKey "V008" [] ["HardCodedCryptoKey"],
    BidiCharacter "V014" [] [],
    DefaultTimeZone "B148" [] [],
    ReturnNullCollection "B174" [] ["ReturnEmptyCollectionRatherThanNull"],
    UnnecessaryConstructor "S030" [] ["UnnecessaryConstructor"],
    CollectorToList "S155" [] [],
    PublicConstructorInAbstractClass "A020" [] [],
    CommentedOutCode "A101" [] [],
    ConcatenatedLogMessage "L008" [] [],
    RedundantRecordAccessor "S188" [] [],
    UnnecessaryOptionalGet "S165" [] [],
    StreamOf "S189" [] [],
    ForbiddenName "X005" [] [],
    AnnotatedTypeName "X006" [] [],
    AnnotationConstraint "X007" [] [],
    AnnotationVisibility "X008" [] [],
    PackageTypeConstraint "X010" [] [],
    RedundantPathParamConstraint "R001" [] [],
    SameReturnValue "A065" [] [],
    TestMethodPrefix "T007" [] [],
    PathSegmentName "R003" [] [],
    QueryParamName "R002" [] [],
    JaxRsParamAnnotation "R004" [] [],
    ImplicitlyNullable "R005" [] [],
    UnescapedMessageFormatQuote "L012" [] [],
    OrdinalEnumAttribute "J001" [] [],
    EntityConstructorVisibility "J002" [] [],
    NoFinalParameters "M062" [] [],
    NoFinalLocalVariable "M063" [] [],
    NoFinalField "M064" [] [],
    RethrowingCatch "E007" [] ["AvoidRethrowingException"],
    WrappedInSameException "E008" [] ["AvoidThrowingNewInstanceOfSameException"],
    PublicTest "T006" [] ["JUnit5TestShouldBePackagePrivate"],
    ParameterizedTestName "T068" [] [],
    PublicMemberInNonPublicType "A043" [] ["PublicMemberInNonPublicType"],
    RestrictedCall "X001" [] [],
    RequiredSupertype "X009" [] [],
    ImportControl "X011" [] [],
    LegacyDateTime "M049" [] ["ReplaceJavaUtilDate", "ReplaceJavaUtilCalendar"],
    PrimitiveTimeValue "A056" [] [],
    FileApi "M044" [] [],
    ReadWriteString "M042" [] [],
    IoLibraryHelper "M055" [] [],
    CommonsHelper "M056" [] [],
    JoinRepeatHelper "M057" [] [],
    CollectionFactory "M036" [] [],
    AnonymousClassToLambda "M017" [] [],
    LambdaToMethodReference "S130" [] ["LambdaCanBeMethodReference"],
    IfChainToSwitch "M021" [] [],
    TryWithResources "M023" [] ["UseTryWithResources"],
    ClassCanBeRecord "M019" [] [],
    RawType "B236" [] [],
    NonFinalStaticField "A048" [] [],
    StaticCollection "A051" [] [],
}

impl Rule {
    /// The Java version the code a rule suggests needs.
    fn java_version(self) -> u32 {
        match self {
            Rule::InstanceofPattern => 16,
            Rule::ClassCanBeRecord => 16,
            Rule::PathOf => 11,
            Rule::CollectorToList => 16,
            Rule::ReturnNullCollection => 9,
            Rule::DiamondOperator => 7,
            Rule::EnhancedSwitch => 14,
            Rule::UseVar => 10,
            Rule::TextBlock | Rule::StringFormatted => 15,
            Rule::IdenticalCatch => 7,
            Rule::EnhancedFor => 5,
            Rule::SealedPermits | Rule::UnnecessaryPermits => 17,
            Rule::WhenGuard | Rule::RecordPatternTypeArguments => 21,
            Rule::UnnamedVariable => 22,
            Rule::LegacyDateTime | Rule::PrimitiveTimeValue => 8,
            Rule::FileApi | Rule::ReadWriteString => 11,
            Rule::IoLibraryHelper | Rule::CommonsHelper => 7,
            Rule::JoinRepeatHelper => 8,
            Rule::CollectionFactory => 9,
            Rule::AnonymousClassToLambda | Rule::LambdaToMethodReference => 8,
            Rule::IfChainToSwitch => 21,
            Rule::TryWithResources => 7,
            _ => 1,
        }
    }

    /// Whether the rule is checked when no rules are selected: rules with few false alarms that every project can
    /// follow (see `docs/regel-analyse.md`).
    pub fn is_default(self) -> bool {
        const DEFAULT: &[&str] = &[
            "B001", "B002", "B003", "B004", "B007", "B009", "B010", "B011", "B014", "B015", "B016", "B017", "B019",
            "B026", "B027", "B030", "S001", "S002", "S003", "S006", "S007", "S008", "M001", "M002", "M004", "M006",
            "M007", "M009", "M010", // From further tools (docs/regel-erweiterung.md).
            "A044", "A059", "B035", "B054", "B078", "B086", "B087", "B090", "B093", "B096", "B101", "B108", "B140",
            "B142", "B143", "B150", "B168", "B205", "B219", "B241", "B280", "B286", "K001", "K002", "K006", "K010",
            "K016", "K023", "K024", "K026", "K027", "K042", "K043", "K047", "K058", "L002", "L004", "L006", "L009",
            "M043", "N015", "S028", "S036", "S047", "S056", "S057", "S059", "S070", "S102", "S113", "S129", "S137",
            "T001", "T004", "T005", "T009", "T025", "T032", "T033", "T035", "T037", "T040", "T049", "T060", "T062",
            "V008", "V014", // Rules that SonarQube's default profile also reports.
            "A020", "A101", "B148", "B174", "L008", "S030", "S155", // Rules asked for in GitHub issues.
            "S188", "S165", "S189", "R001", "A065", "M038", "R004", "L012", "J001", "E007", "E008", "T006", "M049",
            "M044", "M042", "M055", "M056", "M057", "M036", "M017", "S130", "M021", "M023", "M019", "B236", "A048",
            "A051", "A043",
        ];
        DEFAULT.contains(&self.code()) || self.code().starts_with('N') && self.code() <= "N012"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub rule: Rule,
    /// Byte offset in the source.
    pub offset: usize,
    pub message: String,
    /// The edits that fix the violation; empty if there is no automatic fix.
    pub fix: Vec<Edit>,
    /// Whether the fix may change the code's behaviour in edge cases: it is only applied when asked for.
    pub unsafe_fix: bool,
}

impl Diagnostic {
    fn new(rule: Rule, offset: usize, message: impl Into<String>) -> Diagnostic {
        Diagnostic { rule, offset, message: message.into(), fix: Vec::new(), unsafe_fix: false }
    }

    fn with_fix(mut self, edits: Vec<Edit>) -> Diagnostic {
        self.fix = edits;
        self
    }

    /// A fix that may change the behaviour, for example where types would tell whether it is correct.
    fn with_unsafe_fix(mut self, edits: Vec<Edit>) -> Diagnostic {
        self.fix = edits;
        self.unsafe_fix = true;
        self
    }
}

impl Edit {
    fn new(range: std::ops::Range<usize>, replacement: impl Into<String>) -> Edit {
        Edit { range, replacement: replacement.into() }
    }
}

/// Replaces a byte range of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub range: std::ops::Range<usize>,
    pub replacement: String,
}

pub use fix::{apply_fix, fix, fix_with};
pub use options::RuleOptions;
pub use project::ProjectIndex;

/// The enabled rules: those matching a `select` prefix (the default rules if there are none, all rules for `ALL`) or
/// an `extend` prefix and no `ignore` prefix, and whose suggestions the project's Java version supports (all if it is
/// not given). Of two opposite rules (`Rule::OPPOSITES`), only one is enabled.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    select: Vec<String>,
    extend: Vec<String>,
    ignore: Vec<String>,
    java_version: Option<u32>,
}

impl Selection {
    /// Fails on a code prefix that matches no rule, which is most likely a typo, and on opposite rules that are both
    /// named by their full code and not ignored.
    pub fn new(select: Vec<String>, ignore: Vec<String>) -> Result<Selection, String> {
        check_prefixes(select.iter().chain(&ignore))?;
        Selection { select, extend: Vec::new(), ignore, java_version: None }.checked()
    }

    /// Also enables the rules matching the prefixes, in addition to the selected or default ones.
    pub fn extended(self, extend: Vec<String>) -> Result<Selection, String> {
        check_prefixes(&extend)?;
        Selection { extend, ..self }.checked()
    }

    pub fn with_java_version(self, java_version: u32) -> Selection {
        Selection { java_version: Some(java_version), ..self }
    }

    fn includes(&self, rule: Rule) -> bool {
        self.enables(rule) && !self.yields_to_opposite(rule)
    }

    /// Whether the rule is selected, supported and not ignored, regardless of its opposite.
    fn enables(&self, rule: Rule) -> bool {
        let matches = |prefix: &String| rule.matches(prefix);
        let selected = if self.select.is_empty() { rule.is_default() } else { self.select.iter().any(matches) };
        let selected = selected || self.extend.iter().any(matches);
        let supported = self.java_version.is_none_or(|v| rule.java_version() <= v);
        selected && supported && !self.ignore.iter().any(matches)
    }

    /// Whether the rule's opposite is enabled too and takes precedence: the one named by its full code, else the
    /// established one.
    fn yields_to_opposite(&self, rule: Rule) -> bool {
        let Some((established, opposite)) = Rule::OPPOSITES.iter().find(|(a, b)| *a == rule || *b == rule) else {
            return false;
        };
        let other = if *established == rule { *opposite } else { *established };
        self.enables(other) && !self.names_exactly(rule) && (self.names_exactly(other) || rule == *opposite)
    }

    /// Whether `select` or `extend` names the rule by its full code rather than a prefix.
    fn names_exactly(&self, rule: Rule) -> bool {
        self.select.iter().chain(&self.extend).any(|code| code == rule.code())
    }

    /// Fails if both rules of an opposite pair are named and enabled.
    fn checked(self) -> Result<Selection, String> {
        let named = |rule: Rule| self.names_exactly(rule) && self.enables(rule);
        match Rule::OPPOSITES.iter().find(|(a, b)| named(*a) && named(*b)) {
            Some((a, b)) => {
                Err(format!("rules {} and {} contradict each other: select only one of them", a.code(), b.code()))
            }
            None => Ok(self),
        }
    }
}

/// Fails on a code prefix that matches no rule, which is most likely a typo.
fn check_prefixes<'a>(prefixes: impl IntoIterator<Item = &'a String>) -> Result<(), String> {
    let unknown = prefixes
        .into_iter()
        .find(|prefix| *prefix != "ALL" && !Rule::ALL.iter().any(|r| r.code().starts_with(prefix.as_str())));
    match unknown {
        Some(prefix) => Err(format!("no rule matches '{prefix}'")),
        None => Ok(()),
    }
}

impl Rule {
    /// Pairs of rules that demand the opposite of each other, the established rule first. Selecting both by their
    /// full code is an error; otherwise the one named by its full code wins, else the established one.
    const OPPOSITES: &[(Rule, Rule)] = &[
        (Rule::FinalParameters, Rule::NoFinalParameters),
        (Rule::FinalLocalVariable, Rule::NoFinalLocalVariable),
        (Rule::FinalField, Rule::NoFinalField),
        // M016 removes the `permits` clause that M014 asks for when the subtypes are declared in the same file.
        (Rule::SealedPermits, Rule::UnnecessaryPermits),
    ];

    /// Whether the rule's code starts with the prefix, or the prefix is `ALL`.
    fn matches(self, prefix: &str) -> bool {
        prefix == "ALL" || self.code().starts_with(prefix)
    }
}

/// Which fixes may be applied, as in ruff: the violations of `unfixable` rules are reported without their fixes,
/// and the unsafe fixes of `safe` rules count as safe, so that `--fix` applies them without `--unsafe-fixes`.
#[derive(Debug, Clone, Default)]
pub struct FixPolicy {
    unfixable: Vec<String>,
    safe: Vec<String>,
}

impl FixPolicy {
    /// Fails on a code prefix that matches no rule.
    pub fn new(unfixable: Vec<String>, safe: Vec<String>) -> Result<FixPolicy, String> {
        check_prefixes(unfixable.iter().chain(&safe))?;
        Ok(FixPolicy { unfixable, safe })
    }

    fn apply(&self, diagnostic: &mut Diagnostic) {
        let rule = diagnostic.rule;
        if self.unfixable.iter().any(|prefix| rule.matches(prefix)) {
            diagnostic.fix.clear();
            diagnostic.unsafe_fix = false;
        } else if self.safe.iter().any(|prefix| rule.matches(prefix)) {
            diagnostic.unsafe_fix = false;
        }
    }
}

/// The selected rules, their parameters and which of their fixes may be applied.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub selection: Selection,
    pub options: RuleOptions,
    pub fixes: FixPolicy,
    /// The names used in the whole project, for the rules that need them; they are not checked without it.
    pub project: Option<Arc<ProjectIndex>>,
}

impl Settings {
    /// Whether a selected rule needs the names used in the whole project to check the file's text: J001 only for
    /// files that may declare JPA entities, X009 only for files that mention an annotation of its rules, M017 only for
    /// files that may create anonymous classes, so that linting a single file need not read the whole project.
    /// files that may declare JPA entities, X009 only for files that mention an annotation of its rules, so that
    /// linting a single file need not read the whole project. B236 needs it for the generic types of the project,
    /// which any file may use; the default set reads the project for T006 anyway.
    pub fn needs_project(&self, text: &str) -> bool {
        self.selection.includes(Rule::UnusedMethod)
            || self.selection.includes(Rule::PublicTest)
            || self.selection.includes(Rule::OrdinalEnumAttribute) && jpa::may_declare_persistent_types(text)
            || self.selection.includes(Rule::RequiredSupertype) && custom::may_need_supertypes(&self.options, text)
            || self.selection.includes(Rule::AnonymousClassToLambda) && text.contains("new ")
            || self.selection.includes(Rule::RawType)
    }
}

impl From<Selection> for Settings {
    fn from(selection: Selection) -> Settings {
        Settings { selection, ..Settings::default() }
    }
}

/// Returns the violations of the selected rules (with their default parameters) in a compilation unit that are not
/// suppressed, ordered by position.
pub fn lint(text: &str, selection: &Selection) -> Result<Vec<Diagnostic>, FormatError> {
    lint_file(text, None, &Settings::from(selection.clone()))
}

/// Like [`lint`] with the given rule parameters, and also checks the rules about the file's path (if known), such
/// as whether its name matches the type it declares.
pub fn lint_file(text: &str, path: Option<&Path>, settings: &Settings) -> Result<Vec<Diagnostic>, FormatError> {
    // Deeply nested code needs more stack than callers such as the language server's threads have.
    crate::formatter::with_large_stack(|| lint_on_current_thread(text, path, settings))
}

fn lint_on_current_thread(
    text: &str,
    path: Option<&Path>,
    settings: &Settings,
) -> Result<Vec<Diagnostic>, FormatError> {
    let unit = jtk_parser::parser::parse_cached(text)
        .map_err(|error| FormatError::at_offset(text, error.offset, "syntax error"))?;
    let mut diagnostics = Vec::new();
    let mut context = tree::Context::new(text, &settings.options, path, settings.project.as_deref());
    context.java_version = settings.selection.java_version;
    tree::check(&unit, &mut context, &settings.selection, &mut diagnostics);
    let suppressions = suppression::Suppressions::find(&unit, text, context.tokens());
    diagnostics.retain(|d| !suppressions.suppresses(d));
    diagnostics.iter_mut().for_each(|d| settings.fixes.apply(d));
    diagnostics.sort_by_key(|d| d.offset);
    Ok(diagnostics)
}
