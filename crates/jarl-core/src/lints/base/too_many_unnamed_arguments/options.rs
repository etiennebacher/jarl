use std::collections::HashSet;

use crate::rule_options::resolve_with_extend;

/// Default maximum number of unnamed arguments allowed in a call.
const DEFAULT_MAX_UNNAMED_ARGS: usize = 4;

/// Variadic functions whose unnamed arguments are idiomatic and therefore
/// allowed by default, e.g. `c(1, 2, 3)` or `paste("a", "b", "c")`.
const DEFAULT_SKIPPED_FUNCTIONS: &[&str] = &[
    // in base R
    "apply",
    "c",
    "cat",
    "cbind",
    "cbind.data.frame",
    "file.path",
    "gettextf",
    "gsub",
    "ifelse",
    "ISOdatetime",
    "lapply",
    "list",
    "message",
    "paste",
    "paste0",
    "rbind",
    "rm",
    "sprintf",
    "stop",
    "stopifnot",
    "switch",
    "vapply",
    "warning",
    // data.table
    "fifelse",
    // dplyr
    "arrange",
    "case_when",
    "filter",
    "filter_out",
    "group_by",
    "if_else",
    "join_by",
    "relocate",
    "select",
    "tribble",
];

/// <!-- docs: start -->
/// Use `max-unnamed-args` to control how many unnamed arguments
/// a call may have before it is reported.
///
/// Use `skipped-functions` to fully replace the default list of functions whose
/// unnamed arguments are allowed. Use `extend-skipped-functions` to add to
/// the default list. Specifying both is an error.
///
/// ### Default values
///
/// ```toml
/// max-unnamed-args = 4
/// skipped-functions = [
///     "apply",
///     "c",
///     "cat",
///     "cbind",
///     "cbind.data.frame",
///     "file.path",
///     "gettextf",
///     "gsub",
///     "ifelse",
///     "ISOdatetime",
///     "lapply",
///     "list",
///     "message",
///     "paste",
///     "paste0",
///     "rbind",
///     "rm",
///     "sprintf",
///     "stop",
///     "stopifnot",
///     "switch",
///     "vapply",
///     "warning",
///     // data.table
///     "fifelse",
///     // dplyr
///     "arrange",
///     "case_when",
///     "filter",
///     "filter_out",
///     "group_by",
///     "if_else",
///     "join_by",
///     "relocate",
///     "select",
///     "tribble",
/// ]
/// ```
///
/// ### TOML settings
///
/// ```toml
/// [lint]
/// ...
///
/// [lint.too_many_unnamed_arguments]
/// max-unnamed-args = 2
/// # Also allow any number of unnamed arguments in `my_fun()`.
/// extend-skipped-functions = ["my_fun"]
/// ```
/// <!-- docs: end -->
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct TooManyUnnamedArgumentsOptions {
    #[serde(default, deserialize_with = "deserialize_max_unnamed_args")]
    pub max_unnamed_args: Option<usize>,
    pub skipped_functions: Option<Vec<String>>,
    pub extend_skipped_functions: Option<Vec<String>>,
}

/// Deserialize `max-unnamed-args` while reporting a human-readable type in
/// error messages (`a non-negative integer`) instead of the Rust type `usize`.
fn deserialize_max_unnamed_args<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct MaxUnnamedArgsVisitor;

    impl serde::de::Visitor<'_> for MaxUnnamedArgsVisitor {
        type Value = Option<usize>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a non-negative integer")
        }

        fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(value as usize))
        }

        fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            usize::try_from(value).map(Some).map_err(|_| {
                E::custom(format!(
                    "invalid value: integer `{value}`, expected a non-negative integer"
                ))
            })
        }
    }

    deserializer.deserialize_any(MaxUnnamedArgsVisitor)
}

/// Resolved options for the `too_many_unnamed_arguments` rule, ready for use during
/// linting.
#[derive(Clone, Debug)]
pub struct ResolvedTooManyUnnamedArgumentsOptions {
    pub max_unnamed_args: usize,
    pub skipped_functions: HashSet<String>,
}

impl ResolvedTooManyUnnamedArgumentsOptions {
    pub fn resolve(options: Option<&TooManyUnnamedArgumentsOptions>) -> anyhow::Result<Self> {
        let max_unnamed_args = options
            .and_then(|opts| opts.max_unnamed_args)
            .unwrap_or(DEFAULT_MAX_UNNAMED_ARGS);

        let skipped_functions = resolve_with_extend(
            options.and_then(|opts| opts.skipped_functions.as_ref()),
            options.and_then(|opts| opts.extend_skipped_functions.as_ref()),
            DEFAULT_SKIPPED_FUNCTIONS,
            "too_many_unnamed_arguments",
            "skipped-functions",
        )?;

        Ok(Self { max_unnamed_args, skipped_functions })
    }
}
