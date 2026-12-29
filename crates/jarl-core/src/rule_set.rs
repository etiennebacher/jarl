use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Category of a linting rule
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Comments: violations related to suppression comments
    Comm,
    /// Correctness: code that is outright wrong or useless
    Corr,
    /// Suspicious: code that is most likely wrong or useless
    Susp,
    /// Performance: code that can be written to run faster
    Perf,
    /// Readability: code is correct but can be written more clearly
    Read,
    /// Testthat-specific rules
    Testthat,
    /// dplyr-specific rules (opt-in)
    Dplyr,
}

impl Category {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Comm => "COMM",
            Self::Corr => "CORR",
            Self::Susp => "SUSP",
            Self::Perf => "PERF",
            Self::Read => "READ",
            Self::Testthat => "TESTTHAT",
            Self::Dplyr => "DPLYR",
        }
    }

    pub const ALL: &'static [Category] = &[
        Category::Comm,
        Category::Corr,
        Category::Susp,
        Category::Perf,
        Category::Read,
        Category::Testthat,
        Category::Dplyr,
    ];

    /// Whether this category is package-specific (requires library path
    /// discovery and the `PackageCache` to be useful).
    ///
    /// `Testthat` is NOT package-specific: those rules only need to detect
    /// that the file is inside a `tests/testthat/` directory, not resolve
    /// function origins via installed packages.
    pub const fn is_package_specific(self) -> bool {
        !matches!(self, Self::Comm)
            && !matches!(self, Self::Corr)
            && !matches!(self, Self::Perf)
            && !matches!(self, Self::Read)
            && !matches!(self, Self::Susp)
            && !matches!(self, Self::Testthat)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for Category {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "COMM" => Ok(Self::Comm),
            "CORR" => Ok(Self::Corr),
            "SUSP" => Ok(Self::Susp),
            "PERF" => Ok(Self::Perf),
            "READ" => Ok(Self::Read),
            "TESTTHAT" => Ok(Self::Testthat),
            "DPLYR" => Ok(Self::Dplyr),
            _ => Err(format!("Unknown category: {}", s)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DefaultStatus {
    #[default]
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FixStatus {
    #[default]
    None,
    Safe,
    Unsafe,
}

/// Information about a deprecated rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeprecationInfo {
    pub version: &'static str,
    pub replacement: &'static str,
}

macro_rules! declare_rules {
    // Internal helper: expand deprecation info when present
    (@deprecation $ver:literal, $repl:literal) => {
        Some(DeprecationInfo { version: $ver, replacement: $repl })
    };
    // Internal helper: no deprecation info
    (@deprecation) => {
        None
    };

    (
        $(
            $(#[deprecated(version = $dep_ver:literal, replacement = $dep_repl:literal)])?
            $variant:ident => {
                name: $name:literal,
                categories: [$($category:ident),+ $(,)?],
                default: $default:ident,
                fix: $fix:ident,
                min_r_version: $min_version:expr,
            }
        ),* $(,)?
    ) => {
        /// Enum representing all available linting rules
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Rule {
            $($variant),*
        }

        impl Rule {
            /// Get the rule's string name
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),*
                }
            }

            /// Get the rule's categories
            pub const fn categories(self) -> &'static [Category] {
                match self {
                    $(Self::$variant => &[$(Category::$category),+]),*
                }
            }

            /// Get the rule's default status
            pub const fn default_status(self) -> DefaultStatus {
                match self {
                    $(Self::$variant => DefaultStatus::$default),*
                }
            }

            /// Get the rule's fix status
            pub const fn fix_status(self) -> FixStatus {
                match self {
                    $(Self::$variant => FixStatus::$fix),*
                }
            }

            /// Get the minimum R version required for this rule
            pub const fn minimum_r_version(self) -> Option<(u32, u32, u32)> {
                match self {
                    $(Self::$variant => $min_version),*
                }
            }

            /// Get deprecation info for this rule, if deprecated
            pub fn deprecation(self) -> Option<DeprecationInfo> {
                match self {
                    $(Self::$variant => declare_rules!(@deprecation $($dep_ver, $dep_repl)?),)*
                }
            }

            /// Check if this rule is deprecated
            pub fn is_deprecated(self) -> bool {
                self.deprecation().is_some()
            }

            /// Check if the rule has a safe fix
            pub const fn has_safe_fix(self) -> bool {
                matches!(self.fix_status(), FixStatus::Safe)
            }

            /// Check if the rule has an unsafe fix
            pub const fn has_unsafe_fix(self) -> bool {
                matches!(self.fix_status(), FixStatus::Unsafe)
            }

            /// Check if the rule has no fix
            pub const fn has_no_fix(self) -> bool {
                matches!(self.fix_status(), FixStatus::None)
            }

            /// Check if the rule is enabled by default
            pub const fn is_enabled_by_default(self) -> bool {
                matches!(self.default_status(), DefaultStatus::Enabled)
            }

            /// Check if the rule is disabled by default
            pub const fn is_disabled_by_default(self) -> bool {
                matches!(self.default_status(), DefaultStatus::Disabled)
            }

            /// Check if the rule belongs to a specific category
            pub fn has_category(self, category: Category) -> bool {
                self.categories().contains(&category)
            }

            /// Parse a rule from its string name
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }

            /// Get all rules as a slice
            pub const fn all() -> &'static [Rule] {
                ALL_RULES
            }
        }

        impl fmt::Display for Rule {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.name())
            }
        }

        /// Static array containing all rules
        pub const ALL_RULES: &[Rule] = &[
            $(Rule::$variant),*
        ];
    };
}

// Declare all rules with their metadata
declare_rules! {

    //
    // ------------- BASE -------------
    //
    AllEqual => {
        name: "all_equal",
        categories: [Susp],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    AnyDuplicated => {
        name: "any_duplicated",
        categories: [Perf],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    AnyIsNa => {
        name: "any_is_na",
        categories: [Perf],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    ApplyPaste => {
        name: "apply_paste",
        categories: [Perf],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    Assignment => {
        name: "assignment",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    AssignmentOnIfNoElse => {
        name: "assignment_on_if_no_else",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    ClassEquals => {
        name: "class_equals",
        categories: [Susp],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    Coalesce => {
        name: "coalesce",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: Some((4, 4, 0)),
    },
    ComparisonNegation => {
        name: "comparison_negation",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    ConditionCall => {
        name: "condition_call",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    ConditionMessage => {
        name: "condition_message",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    ConsecutiveSigns => {
        name: "consecutive_signs",
        categories: [Read, Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    CyclomaticComplexity => {
        name: "cyclomatic_complexity",
        categories: [Read],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    DollarExtraction => {
        name: "dollar_extraction",
        categories: [Susp],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    DownloadFile => {
        name: "download_file",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    DuplicatedArguments => {
        name: "duplicated_arguments",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    DuplicatedFunctionDefinition => {
        name: "duplicated_function_definition",
        categories: [Corr],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    EmptyAssignment => {
        name: "empty_assignment",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    EmptyFile => {
        name: "empty_file",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    EmptyList => {
        name: "null_list",
        categories: [Perf],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    EqualsNa => {
        name: "equals_na",
        categories: [Corr],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    EqualsNaN => {
        name: "equals_nan",
        categories: [Corr],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    EqualsNull => {
        name: "equals_null",
        categories: [Corr],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    FixedRegex => {
        name: "fixed_regex",
        categories: [Perf],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    ForLoopDupIndex => {
        name: "for_loop_dup_index",
        categories: [Corr, Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    ForLoopIndex => {
        name: "for_loop_index",
        categories: [Read],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    FunctionReturn => {
        name: "function_return",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    Glue => {
        name: "glue",
        categories: [Corr, Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    Grepv => {
        name: "grepv",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: Some((4, 5, 0)),
    },
    IfAlwaysTrue => {
        name: "if_always_true",
        categories: [Read, Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    IfNotElse => {
        name: "if_not_else",
        categories: [Read],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    IfSwitch => {
        name: "if_switch",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    ImplicitAssignment => {
        name: "implicit_assignment",
        categories: [Read],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    ImplicitDrop => {
        name: "implicit_drop",
        categories: [Susp],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    #[deprecated(version = "0.7.0", replacement = "undesirable_operator")]
    InternalFunction => {
        name: "internal_function",
        categories: [Susp],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    IsNumeric => {
        name: "is_numeric",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    KeywordQuote => {
        name: "keyword_quote",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    LengthLevels => {
        name: "length_levels",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    LengthTest => {
        name: "length_test",
        categories: [Corr],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    Lengths => {
        name: "lengths",
        categories: [Perf, Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    LibraryCall => {
        name: "library_call",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    List2df => {
        name: "list2df",
        categories: [Perf, Read],
        default: Enabled,
        fix: Safe,
        min_r_version: Some((4, 0, 0)),
    },
    ListComparison => {
        name: "list_comparison",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    LiteralCoercion => {
        name: "literal_coercion",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    MatrixApply => {
        name: "matrix_apply",
        categories: [Perf],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    MissingArgument => {
        name: "missing_argument",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    NegativeIndex => {
        name: "negative_index",
        categories: [Susp],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    NestedPipe => {
        name: "nested_pipe",
        categories: [Read],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    NotIn => {
        name: "notin",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: Some((4, 6, 0)),
    },
    NumericLeadingZero => {
        name: "numeric_leading_zero",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    NzChar => {
        name: "nzchar",
        categories: [Perf],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    OuterNegation => {
        name: "outer_negation",
        categories: [Perf, Read],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    PipeCall => {
        name: "pipe_call",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    PipeConsistency => {
        name: "pipe_consistency",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: Some((4, 2, 0)),
    },
    PipeReturn => {
        name: "pipe_return",
        categories: [Corr],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    OneCallPipe => {
        name: "one_call_pipe",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    Quotes => {
        name: "quotes",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    RedundantEquals => {
        name: "redundant_equals",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    RedundantIfelse => {
        name: "redundant_ifelse",
        categories: [Corr, Perf, Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    RedundantSignCheck => {
        name: "redundant_sign_check",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    RepTimesIgnored => {
        name: "rep_times_ignored",
        categories: [Susp],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    Repeat => {
        name: "repeat",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    SampleInt => {
        name: "sample_int",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    Seq => {
        name: "seq",
        categories: [Susp],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    Seq2 => {
        name: "seq2",
        categories: [Read, Susp],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    Sort => {
        name: "sort",
        categories: [Perf, Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    Sprintf => {
        name: "sprintf",
        categories: [Corr, Susp],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    StopifnotAll => {
        name: "stopifnot_all",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    StringBoundary => {
        name: "string_boundary",
        categories: [Perf, Read],
        default: Enabled,
        fix: Unsafe,
        min_r_version: None,
    },
    StringsAsFactors => {
        name: "strings_as_factors",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    SystemFile => {
        name: "system_file",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    TerminalClose => {
        name: "terminal_close",
        categories: [Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    TodoComment => {
        name: "todo_comment",
        categories: [Read],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    TooManyUnnamedArguments => {
        name: "too_many_unnamed_arguments",
        categories: [Read, Susp],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    TrueFalseSymbol => {
        name: "true_false_symbol",
        categories: [Read],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UndesirableFunction => {
        name: "undesirable_function",
        categories: [Corr],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UndesirableOperator => {
        name: "undesirable_operator",
        categories: [Corr],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UnnecessaryAnonymousFunction => {
        name: "unnecessary_anonymous_function",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },
    UnnecessaryNesting => {
        name: "unnecessary_nesting",
        categories: [Read],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    UnnecessaryParentheses => {
        name: "unnecessary_parentheses",
        categories: [Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    UnreachableCode => {
        name: "unreachable_code",
        categories: [Read, Susp],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UnusedArgument => {
        name: "unused_argument",
        categories: [Corr],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    UnusedFunction => {
        name: "unused_function",
        categories: [Corr],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UnusedObject => {
        name: "unused_object",
        categories: [Corr],
        default: Disabled,
        fix: None,
        min_r_version: None,
    },
    VectorLogic => {
        name: "vector_logic",
        categories: [Perf],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    WhichGrepl => {
        name: "which_grepl",
        categories: [Perf, Read],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },

    YodaCondition => {
        name: "yoda_condition",
        categories: [Read],
        default: Disabled,
        fix: Unsafe,
        min_r_version: None,
    },

    //
    // ------------- COMMENTS -------------
    //
    BlanketSuppression => {
        name: "blanket_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    InvalidChunkSuppression => {
        name: "invalid_chunk_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    MisplacedFileSuppression => {
        name: "misplaced_file_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    MisplacedSuppression => {
        name: "misplaced_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    MisnamedSuppression => {
        name: "misnamed_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    OutdatedSuppression => {
        name: "outdated_suppression",
        categories: [Comm],
        default: Enabled,
        fix: Safe,
        min_r_version: None,
    },
    UnexplainedSuppression => {
        name: "unexplained_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },
    UnmatchedRangeSuppression => {
        name: "unmatched_range_suppression",
        categories: [Comm],
        default: Enabled,
        fix: None,
        min_r_version: None,
    },

    //
    // ------------- DPLYR -------------
    //
    DplyrFilterOut => {
        name: "dplyr_filter_out",
        categories: [Dplyr],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    DplyrGroupByUngroup => {
        name: "dplyr_group_by_ungroup",
        categories: [Dplyr],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },

    //
    // ------------- TESTTHAT -------------
    //
    TestthatExpectLength => {
        name: "expect_length",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectMatch => {
        name: "expect_match",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectNamed => {
        name: "expect_named",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectNoMatch => {
        name: "expect_no_match",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectNot => {
        name: "expect_not",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectNull => {
        name: "expect_null",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectS3Class => {
        name: "expect_s3_class",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectS4Class => {
        name: "expect_s4_class",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectTrueFalse => {
        name: "expect_true_false",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },
    TestthatExpectType => {
        name: "expect_type",
        categories: [Testthat],
        default: Disabled,
        fix: Safe,
        min_r_version: None,
    },

}

/// Serialized as the rule's string name, so a `Diagnostic` round-trips through
/// the same identifier users write in `jarl.toml`.
impl Serialize for Rule {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Rule {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Rule::from_name(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown rule: {name}")))
    }
}

/// A collection of rules
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSet {
    rules: Vec<Rule>,
}

impl RuleSet {
    /// Create an empty rule set
    pub fn empty() -> Self {
        Self { rules: Vec::new() }
    }

    /// Create a rule set from a vector of rules
    pub fn from_rules(rules: Vec<Rule>) -> Self {
        Self { rules }
    }

    /// Create a rule set containing all rules
    pub fn all() -> Self {
        Self { rules: ALL_RULES.to_vec() }
    }

    /// Get an iterator over the rules
    pub fn iter(&self) -> impl Iterator<Item = &Rule> {
        self.rules.iter()
    }

    /// Check if the rule set contains a specific rule
    pub fn contains(&self, rule: &Rule) -> bool {
        self.rules.contains(rule)
    }

    /// Check if the rule set contains a rule by name
    pub fn contains_name(&self, name: &str) -> bool {
        self.rules.iter().any(|r| r.name() == name)
    }

    /// Get the number of rules in the set
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Check if the rule set is empty
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Check if any rule in the set belongs to a package-specific category.
    ///
    /// Used to decide whether to discover R library paths and build a
    /// `PackageCache` — an expensive operation that should be skipped
    /// when no package-specific rules are enabled.
    pub fn has_package_specific_rules(&self) -> bool {
        self.rules
            .iter()
            .any(|r| r.categories().iter().any(|c| c.is_package_specific()))
    }

    /// Return the distinct package-specific categories present in this rule set.
    pub fn package_specific_categories(&self) -> Vec<Category> {
        let mut cats = Vec::new();
        for rule in &self.rules {
            for cat in rule.categories() {
                if cat.is_package_specific() && !cats.contains(cat) {
                    cats.push(*cat);
                }
            }
        }
        cats
    }

    /// Return the R package names targeted by the package-specific rules in
    /// this set (e.g. `["dplyr"]`).
    pub fn pkg_names_from_category(&self) -> Vec<&'static str> {
        let mut pkgs = Vec::new();
        for cat in self.package_specific_categories() {
            let pkg = match cat {
                Category::Dplyr => "dplyr",
                _ => continue,
            };
            if !pkgs.contains(&pkg) {
                pkgs.push(pkg);
            }
        }
        pkgs
    }

    /// Filter rules by a predicate
    pub fn filter<F>(self, predicate: F) -> Self
    where
        F: FnMut(&Rule) -> bool,
    {
        Self {
            rules: self.rules.into_iter().filter(predicate).collect(),
        }
    }
}

impl FromIterator<Rule> for RuleSet {
    fn from_iter<I: IntoIterator<Item = Rule>>(iter: I) -> Self {
        Self { rules: iter.into_iter().collect() }
    }
}

impl<'a> FromIterator<&'a Rule> for RuleSet {
    fn from_iter<I: IntoIterator<Item = &'a Rule>>(iter: I) -> Self {
        Self { rules: iter.into_iter().copied().collect() }
    }
}

/// Helper functions for working with rules
impl Rule {
    /// Get all rules with a specific fix status
    pub fn by_fix_status(status: FixStatus) -> impl Iterator<Item = Rule> {
        ALL_RULES
            .iter()
            .copied()
            .filter(move |r| r.fix_status() == status)
    }

    /// Get all rules in a specific category
    pub fn by_category(category: Category) -> impl Iterator<Item = Rule> {
        ALL_RULES
            .iter()
            .copied()
            .filter(move |r| r.has_category(category))
    }

    /// Get all rules enabled by default
    pub fn enabled_by_default() -> impl Iterator<Item = Rule> {
        ALL_RULES
            .iter()
            .copied()
            .filter(|r| r.is_enabled_by_default())
    }

    /// Get all rules disabled by default
    pub fn disabled_by_default() -> impl Iterator<Item = Rule> {
        ALL_RULES
            .iter()
            .copied()
            .filter(|r| r.is_disabled_by_default())
    }
}
