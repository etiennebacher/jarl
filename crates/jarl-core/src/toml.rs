//
// Adapted from Ark
// https://github.com/posit-dev/air/blob/affa92cd514525c4bab6c8c2ca251ea19414b89f/crates/workspace/src/toml.rs
// and
// https://github.com/posit-dev/air/blob/affa92cd514525c4bab6c8c2ca251ea19414b89f/crates/workspace/src/toml_options.rs
//
// MIT License - Posit PBC

use std::collections::HashMap;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use crate::config::resolve_rule_names;
use crate::lints::base::assignment::options::AssignmentOptions;
use crate::lints::base::cyclomatic_complexity::options::CyclomaticComplexityOptions;
use crate::lints::base::duplicated_arguments::options::DuplicatedArgumentsOptions;
use crate::lints::base::function_return::options::FunctionReturnOptions;
use crate::lints::base::if_not_else::options::IfNotElseOptions;
use crate::lints::base::if_switch::options::IfSwitchOptions;
use crate::lints::base::implicit_assignment::options::ImplicitAssignmentOptions;
use crate::lints::base::missing_argument::options::MissingArgumentOptions;
use crate::lints::base::nested_pipe::options::NestedPipeOptions;
use crate::lints::base::pipe_consistency::options::PipeConsistencyOptions;
use crate::lints::base::quotes::options::QuotesOptions;
use crate::lints::base::too_many_unnamed_arguments::options::TooManyUnnamedArgumentsOptions;
use crate::lints::base::true_false_symbol::options::TrueFalseSymbolOptions;
use crate::lints::base::undesirable_function::options::UndesirableFunctionOptions;
use crate::lints::base::undesirable_operator::options::UndesirableOperatorOptions;
use crate::lints::base::unreachable_code::options::UnreachableCodeOptions;
use crate::lints::base::unused_argument::options::UnusedArgumentOptions;
use crate::lints::base::unused_function::options::UnusedFunctionOptions;
use crate::lints::base::unused_object::options::UnusedObjectOptions;
use crate::per_file_ignores::PerFileIgnores;
use crate::rule_options::ResolvedRuleOptions;
use crate::settings::LinterSettings;
use crate::settings::Settings;

#[derive(Debug)]
pub enum ParseTomlError {
    Read(PathBuf, io::Error),
    Deserialize(PathBuf, toml::de::Error),
    Invalid(PathBuf, String),
}

impl std::error::Error for ParseTomlError {}

impl Display for ParseTomlError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            // It's nicer if we don't make these paths relative, so we can quickly
            // jump to the TOML file to see what is wrong
            Self::Read(path, err) => {
                write!(f, "Failed to read {path}:\n{err}", path = path.display())
            }
            Self::Deserialize(path, err) => {
                write!(f, "Failed to parse {path}:\n{err}", path = path.display())
            }
            Self::Invalid(path, err) => {
                write!(
                    f,
                    "Invalid configuration in {path}:\n{err}",
                    path = path.display()
                )
            }
        }
    }
}

/// Parse the `jarl.toml` at `path`, with the `--config` `overrides` taking
/// precedence over its options.
pub fn parse_jarl_toml(
    path: &Path,
    overrides: &[toml::Table],
) -> Result<TomlOptions, ParseTomlError> {
    let contents =
        fs::read_to_string(path).map_err(|err| ParseTomlError::Read(path.to_path_buf(), err))?;
    parse_jarl_toml_contents(&contents, path, overrides)
}

/// Build [Settings] from `contents`, a `jarl.toml` that only exists as
/// `--config` values, with `overrides` taking precedence over its options.
pub fn parse_config_overrides(
    contents: &str,
    overrides: &[toml::Table],
    root: &Path,
) -> anyhow::Result<Settings> {
    parse_jarl_toml_contents(contents, Path::new("--config"), overrides)?.into_settings(root)
}

fn parse_jarl_toml_contents(
    contents: &str,
    path: &Path,
    overrides: &[toml::Table],
) -> Result<TomlOptions, ParseTomlError> {
    let toml = merge_overrides(contents, overrides);

    // Rule options are sub-tables (`[lint.assignment]`), so a `[lint]` key set
    // to anything else can only be an unknown option. Catch those before
    // deserializing, otherwise a known rule name (`assignment = "<-"`) reports
    // a type mismatch instead of the "Unknown field" message every other
    // unknown option gets. A malformed file is left to the deserializer, which
    // reports the syntax error with its position.
    if let Ok(table) = toml.parse::<toml::Table>()
        && let Some(field) = unknown_lint_field(&table)
    {
        return Err(ParseTomlError::Invalid(
            path.to_path_buf(),
            unknown_lint_field_message(field),
        ));
    }

    let options = toml::from_str(&toml)
        .map_err(|err| ParseTomlError::Deserialize(path.to_path_buf(), err))?;

    // We need to run this here because then serde loses the information on
    // whether a key was quoted. Merging overrides loses it too, so check the
    // original text: overrides are checked on their own when parsing the CLI.
    if let Ok(document) = contents.parse::<toml_edit::DocumentMut>()
        && let Some(message) = unquoted_key(&document)
    {
        return Err(ParseTomlError::Invalid(path.to_path_buf(), message));
    }

    Ok(options)
}

/// Merge `overrides` into `contents`, in order, so that the last one wins.
/// Only the options they set are replaced: `lint.select = [...]` keeps the
/// other `[lint]` options. A malformed `contents` is returned as is so that the
/// deserializer reports the syntax error with its position.
fn merge_overrides(contents: &str, overrides: &[toml::Table]) -> String {
    if overrides.is_empty() {
        return contents.to_string();
    }
    let Ok(mut table) = contents.parse::<toml::Table>() else {
        return contents.to_string();
    };
    for override_table in overrides {
        merge_tables(&mut table, override_table);
    }
    table.to_string()
}

fn merge_tables(base: &mut toml::Table, overrides: &toml::Table) {
    for (key, value) in overrides {
        match (base.get_mut(key), value) {
            (Some(toml::Value::Table(base)), toml::Value::Table(value)) => {
                merge_tables(base, value)
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

/// `[lint.<rule>]` options holding inline tables whose keys must be quoted,
/// as `(rule, options)` pairs.
const QUOTED_KEY_OPTIONS: &[(&str, &[&str])] = &[
    ("undesirable_function", &["functions", "extend-functions"]),
    ("undesirable_operator", &["operators", "extend-operators"]),
];

/// Find an unquoted key in an inline table listed in [QUOTED_KEY_OPTIONS] and
/// return the error message for it.
fn unquoted_key(document: &toml_edit::DocumentMut) -> Option<String> {
    let lint = document.get("lint")?;

    for (rule, options) in QUOTED_KEY_OPTIONS {
        let Some(rule_options) = lint.get(rule) else {
            continue;
        };
        for option in *options {
            let Some(entries) = rule_options.get(option).and_then(toml_edit::Item::as_array) else {
                continue;
            };
            for table in entries.iter().filter_map(toml_edit::Value::as_inline_table) {
                for (key, _) in table {
                    let quoted = table
                        .key(key)
                        .and_then(toml_edit::Key::as_repr)
                        .and_then(|repr| repr.as_raw().as_str())
                        .is_some_and(|repr| repr.starts_with(['"', '\'']));
                    if !quoted {
                        return Some(format!(
                            "Key `{key}` in `{option}` of `[lint.{rule}]` must be quoted. Use `\"{key}\"` instead."
                        ));
                    }
                }
            }
        }
    }

    None
}

/// The primary `[lint]` options, i.e. everything but the per-rule sub-tables.
const LINT_OPTIONS: &[&str] = &[
    "select",
    "extend-select",
    "ignore",
    "fixable",
    "unfixable",
    "exclude",
    "default-exclude",
    "include",
    "per-file-ignores",
    "check-roxygen",
    "fix-roxygen",
    "ignore-roxygen",
];

/// Find a `[lint]` key that holds a non-table value but isn't a primary option.
fn unknown_lint_field(table: &toml::Table) -> Option<&str> {
    let lint = table.get("lint")?.as_table()?;
    lint.iter().find_map(|(key, value)| {
        (!value.is_table() && !LINT_OPTIONS.contains(&key.as_str())).then_some(key.as_str())
    })
}

fn unknown_lint_field_message(field: &str) -> String {
    format!(
        "Unknown field `{field}` in `[lint]`. Expected one of: {options}.",
        options = LINT_OPTIONS
            .iter()
            .map(|option| format!("`{option}`"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct TomlOptions {
    #[serde(flatten)]
    pub global: GlobalTomlOptions,
    pub lint: Option<LinterTomlOptions>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct GlobalTomlOptions {}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub struct LinterTomlOptions {
    /// # Rules to select
    ///
    /// If this is empty, then all rules that are provided by `jarl` are used,
    /// with one limitation related to the minimum R version used in the project.
    /// By default, if this minimum R version is unknown, then all rules that
    /// have a version restriction are deactivated. This is for example the case
    /// of `grepv` since the eponymous function was introduced in R 4.5.0.
    ///
    /// There are three ways to inform `jarl` about the minimum version used in
    /// the project:
    /// 1. pass the argument `--min-r-version` in the CLI, e.g.,
    ///    `jarl --min-r-version 4.3`;
    /// 2. if the project is an R package, then `jarl` looks for mentions of a
    ///    minimum R version in the `Depends` field sometimes present in the
    ///    `DESCRIPTION` file.
    /// 3. specify `min-r-version` in `jarl.toml`.
    pub select: Option<Vec<String>>,

    /// # Additional rules to select
    ///
    /// This is a list of rule names to add on top of the existing selection.
    /// This is useful in the case where you want to use the default set of
    /// rules *and* some additional opt-in rules. In this scenario, you only
    /// need to add `extend-select = ["OPT_IN_RULE"]` instead of writing all
    /// default rule names.
    ///
    /// This has the same constraints as `select`.
    pub extend_select: Option<Vec<String>>,

    /// # Rules to ignore
    ///
    /// If this is empty, then no rules are excluded. This field has higher
    /// importance than `select`, so if a rule name appears by mistake in both
    /// `select` and `ignore`, it is ignored.
    pub ignore: Option<Vec<String>>,

    /// # Rule violations to always fix
    ///
    /// A list of rules for which violations will be fixed if possible. By
    /// default, all rules are considered fixable.
    /// This only matters if you pass `--fix` in the CLI.
    pub fixable: Option<Vec<String>>,

    /// # Rule violations to never fix
    ///
    /// A list of rules that are never fixed. This only matters if you pass
    /// `--fix` in the CLI.
    pub unfixable: Option<Vec<String>>,

    /// # Patterns to include in checking
    ///
    /// By default, jarl checks all files with a `.R`, `.qmd`, `.Rmd`, or `.rmd`
    /// extension discovered in the provided paths. Use this option to restrict
    /// checking to files that match at least one of the supplied patterns. An
    /// empty list or a missing option means no restriction, i.e. all discovered
    /// files are checked.
    ///
    /// Include patterns follow the same format as `exclude` patterns (gitignore
    /// style, resolved relative to the `jarl.toml` directory). For example:
    ///
    /// - `R/` only checks files inside the `R/` directory.
    ///
    /// - `test-*.R` only checks files whose name matches `test-*.R`.
    ///
    /// - `**/*.{Rmd,qmd}` only checks Rmd and qmd files.
    ///
    /// When both `include` and `exclude` are specified, a file is checked only
    /// if it matches at least one `include` pattern and does not match any
    /// `exclude` pattern.
    pub include: Option<Vec<String>>,

    /// # Patterns to exclude from checking
    ///
    /// By default, jarl will refuse to check files matched by patterns listed in
    /// `default-exclude`. Use this option to supply an additional list of exclude
    /// patterns.
    ///
    /// Exclude patterns are modeled after what you can provide in a
    /// [.gitignore](https://git-scm.com/docs/gitignore), and are resolved relative to the
    /// parent directory that your `jarl.toml` is contained within. For example, if your
    /// `jarl.toml` was located at `root/jarl.toml`, then:
    ///
    /// - `file.R` excludes a file named `file.R` located anywhere below `root/`. This is
    ///   equivalent to `**/file.R`.
    ///
    /// - `folder/` excludes a directory named `folder` (and all of its children) located
    ///   anywhere below `root/`. You can also just use `folder`, but this would
    ///   technically also match a file named `folder`, so the trailing slash is preferred
    ///   when targeting directories. This is equivalent to `**/folder/`.
    ///
    /// - `/file.R` excludes a file named `file.R` located at `root/file.R`.
    ///
    /// - `/folder/` excludes a directory named `folder` (and all of its children) located
    ///   at `root/folder/`.
    ///
    /// - `file-*.R` excludes R files named like `file-this.R` and `file-that.R` located
    ///   anywhere below `root/`.
    ///
    /// - `folder/*.R` excludes all R files located at `root/folder/`. Note that R files
    ///   in directories under `folder/` are not excluded in this case (such as
    ///   `root/folder/subfolder/file.R`).
    ///
    /// - `folder/**/*.R` excludes all R files located anywhere below `root/folder/`.
    ///
    /// - `**/folder/*.R` excludes all R files located directly inside a `folder/`
    ///   directory, where the `folder/` directory itself can appear anywhere.
    ///
    /// See the full [.gitignore](https://git-scm.com/docs/gitignore) documentation for
    /// all of the patterns you can provide.
    pub exclude: Option<Vec<String>>,

    /// # Whether or not to use default exclude patterns
    ///
    /// Jarl automatically excludes a default set of folders and files. If this option is
    /// set to `false`, these files will be formatted as well.
    ///
    /// The default set of excluded patterns are:
    /// - `.git/`
    /// - `renv/`
    /// - `revdep/`
    /// - `cpp11.R`
    /// - `RcppExports.R`
    /// - `extendr-wrappers.R`
    /// - `import-standalone-*.R`
    pub default_exclude: Option<bool>,

    /// # Per-file rule ignores
    ///
    /// A mapping of glob patterns to lists of rules that should be ignored in
    /// the files matching each pattern. Patterns are gitignore-style and
    /// resolved relative to the directory containing `jarl.toml` (the same
    /// format used by `include` and `exclude`). Rule names and rule groups
    /// (e.g. `PERF`) are both accepted.
    ///
    /// A pattern can be negated with a leading `!`, in which case its rules are
    /// ignored in every file that does *not* match the pattern. When several
    /// patterns match a file, the rules from all of them are ignored.
    ///
    /// For example:
    ///
    /// ```toml
    /// [lint.per-file-ignores]
    /// "foo.R" = ["true_false_symbol"]
    /// # ignore everywhere but in the R folder
    /// "!R/**.R" = ["any_is_na"]
    /// ```
    pub per_file_ignores: Option<HashMap<String, Vec<String>>>,

    /// # Whether to lint R code in roxygen `@examples` and `@examplesIf` sections
    ///
    /// When enabled, Jarl parses and checks R code found in roxygen2
    /// `@examples` and `@examplesIf` documentation sections. Only applies to
    /// files inside an R package (i.e. in the `R/` directory with a
    /// `DESCRIPTION` file in the parent).
    ///
    /// Defaults to `true`.
    pub check_roxygen: Option<bool>,

    /// # Whether to apply autofixes to roxygen examples
    ///
    /// When enabled, Jarl will attempt to apply fixes to R code inside
    /// roxygen2 `@examples` and `@examplesIf` sections. Since Air does not
    /// currently support formatting roxygen examples, this is opt-in.
    ///
    /// Defaults to `false`.
    pub fix_roxygen: Option<bool>,

    /// # Rules to ignore in roxygen examples
    ///
    /// A list of rules (or rule groups) that are not checked in R code found in
    /// roxygen2 `@examples` and `@examplesIf` sections. These rules are still
    /// checked in the rest of the file.
    ///
    /// For example:
    ///
    /// ```toml
    /// [lint]
    /// ignore-roxygen = ["unused_object"]
    /// ```
    pub ignore_roxygen: Option<Vec<String>>,
    /// # Options for the `assignment` rule
    ///
    /// Use `operator` to specify which assignment operator to enforce.
    /// Valid values are `"<-"` (the default) and `"="`.
    pub assignment: Option<AssignmentOptions>,

    /// # Options for the `cyclomatic_complexity` rule
    ///
    /// Use `max-complexity` to set the highest score a function (or the
    /// top-level code of a file) is allowed to reach before it is reported.
    #[serde(rename = "cyclomatic_complexity")]
    pub cyclomatic_complexity: Option<CyclomaticComplexityOptions>,

    /// # Options for the `duplicated_arguments` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of functions
    /// that are allowed to have duplicated arguments. Use
    /// `extend-skipped-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "duplicated_arguments")]
    pub duplicated_arguments: Option<DuplicatedArgumentsOptions>,

    /// # Options for the `function_return` rule
    ///
    /// Use `mode` to choose the preferred return style in functions. Valid
    /// values are `"implicit"` (default) and `"explicit"`.
    #[serde(rename = "function_return")]
    pub function_return: Option<FunctionReturnOptions>,

    /// # Options for the `if_not_else` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of functions
    /// whose negated calls are allowed as an `if`/`ifelse()` condition. Use
    /// `extend-skipped-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "if_not_else")]
    pub if_not_else: Option<IfNotElseOptions>,

    /// # Options for the `if_switch` rule
    ///
    /// Use `max-branches` to set the number of equality branches from which an
    /// `if`/`else` chain is reported.
    #[serde(rename = "if_switch")]
    pub if_switch: Option<IfSwitchOptions>,

    /// # Options for the `implicit_assignment` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of functions
    /// that are allowed to contain implicit assignment. Use
    /// `extend-skipped-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "implicit_assignment")]
    pub implicit_assignment: Option<ImplicitAssignmentOptions>,

    /// # Options for the `missing_argument` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of functions
    /// whose empty arguments are allowed. Use `extend-skipped-functions` to
    /// add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "missing_argument")]
    pub missing_argument: Option<MissingArgumentOptions>,

    /// # Options for the `nested_pipe` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of outer calls
    /// whose nested pipes are allowed. Use `extend-skipped-functions` to add to
    /// the default list.
    /// Specifying both is an error.
    #[serde(rename = "nested_pipe")]
    pub nested_pipe: Option<NestedPipeOptions>,

    /// # Options for the `pipe_consistency` rule
    ///
    /// Use `preferred` to choose the preferred pipe operator. Valid values
    /// are `"|>"` (default) and `"%>%"`.
    #[serde(rename = "pipe_consistency")]
    pub pipe_consistency: Option<PipeConsistencyOptions>,

    /// # Options for the `quotes` rule
    ///
    /// Use `quote` to choose the preferred quote delimiter for string
    /// literals. Valid values are `"double"` (default) and `"single"`.
    #[serde(rename = "quotes")]
    pub quotes: Option<QuotesOptions>,

    /// # Options for the `too_many_unnamed_arguments` rule
    ///
    /// Use `max-unnamed-args` to control how many unnamed
    /// arguments a call may have before it is reported. Use `skipped-functions`
    /// to fully replace the default list of functions whose unnamed
    /// arguments are allowed. Use `extend-skipped-functions` to add to the
    /// default list. Specifying both is an error.
    #[serde(rename = "too_many_unnamed_arguments")]
    pub too_many_unnamed_arguments: Option<TooManyUnnamedArgumentsOptions>,

    /// # Options for the `true_false_symbol` rule
    ///
    /// Use `skipped-functions` to list functions whose arguments are allowed to
    /// contain the `T` and `F` symbols. This list is empty by default.
    #[serde(rename = "true_false_symbol")]
    pub true_false_symbol: Option<TrueFalseSymbolOptions>,

    /// # Options for the `undesirable_function` rule
    ///
    /// Use `functions` to fully replace the default list of undesirable functions.
    /// Use `extend-functions` to add to the default list.
    /// Entries in `functions` and `extend-functions` can be strings or inline
    /// tables mapping a function to a custom suggestion.
    /// Specifying both is an error.
    #[serde(rename = "undesirable_function")]
    pub undesirable_function: Option<UndesirableFunctionOptions>,

    /// # Options for the `undesirable_operator` rule
    ///
    /// Use `operators` to fully replace the default list of undesirable operators.
    /// Use `extend-operators` to add to the default list.
    /// Entries in `operators` and `extend-operators` can be strings or inline
    /// tables mapping an operator to a custom message.
    /// Specifying both is an error.
    #[serde(rename = "undesirable_operator")]
    pub undesirable_operator: Option<UndesirableOperatorOptions>,

    /// # Options for the `unreachable_code` rule
    ///
    /// Use `stopping-functions` to fully replace the default list of functions
    /// that are considered to stop execution (never return). Use
    /// `extend-stopping-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "unreachable_code")]
    pub unreachable_code: Option<UnreachableCodeOptions>,

    /// # Options for the `unused_argument` rule
    ///
    /// Use `capturing-functions` to fully replace the default list of functions
    /// that can read the arguments of their caller without naming them. Use
    /// `extend-capturing-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "unused_argument")]
    pub unused_argument: Option<UnusedArgumentOptions>,

    /// # Options for the `unused_function` rule
    ///
    /// Use `threshold-ignore` to control how many `unused_function`
    /// violations are allowed before they are all hidden (likely false
    /// positives).
    ///
    /// Use `skipped-functions` to determine which functions won't be reported
    /// even if Jarl considers them unused.
    #[serde(rename = "unused_function")]
    pub unused_function: Option<UnusedFunctionOptions>,

    /// # Options for the `unused_object` rule
    ///
    /// Use `skipped-functions` to fully replace the default list of calls whose
    /// directly-assigned arguments are allowed to be unused. Use
    /// `extend-skipped-functions` to add to the default list.
    /// Specifying both is an error.
    #[serde(rename = "unused_object")]
    pub unused_object: Option<UnusedObjectOptions>,

    /// Catch any unknown fields so we can produce a clean error message that
    /// only lists the primary `[lint]` options (not every rule sub-table).
    #[serde(flatten)]
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub(crate) unknown_fields: HashMap<String, toml::Value>,
}

/// Return the path to the `jarl.toml` or `.jarl.toml` file in a given directory.
///
/// The two names are interchangeable, so a directory holding both is ambiguous
/// and is reported as an error rather than silently resolved: picking one would
/// leave the user editing a file that has no effect.
pub fn find_jarl_toml_in_directory<P: AsRef<Path>>(path: P) -> anyhow::Result<Option<PathBuf>> {
    let directory = path.as_ref();
    let visible = directory.join("jarl.toml");
    let hidden = directory.join(".jarl.toml");

    match (visible.is_file(), hidden.is_file()) {
        (true, true) => Err(anyhow::anyhow!(
            "Found two configuration files: '{}' and '{}'. Use only one of them.",
            visible.display(),
            hidden.display()
        )),
        (true, false) => Ok(Some(visible)),
        (false, true) => Ok(Some(hidden)),
        (false, false) => Ok(None),
    }
}

impl TomlOptions {
    pub fn into_settings(self, root: &Path) -> anyhow::Result<Settings> {
        let linter = self.lint.unwrap_or_default();

        // Reject unknown fields in `[lint]` with a clean error message that
        // only lists the primary options (not every rule sub-table name).
        if let Some(field) = linter.unknown_fields.keys().next() {
            return Err(anyhow::anyhow!(unknown_lint_field_message(field)));
        }

        let per_file_ignores = resolve_per_file_ignores(linter.per_file_ignores.as_ref(), root)?;

        let rule_options = ResolvedRuleOptions::resolve(&linter)?;

        let linter = LinterSettings {
            select: linter.select,
            extend_select: linter.extend_select,
            ignore: linter.ignore,
            include: linter.include,
            exclude: linter.exclude,
            default_exclude: linter.default_exclude,
            check_roxygen: linter.check_roxygen,
            fix_roxygen: linter.fix_roxygen,
            ignore_roxygen: linter.ignore_roxygen,
            fixable: linter.fixable,
            unfixable: linter.unfixable,
            rule_options,
            per_file_ignores,
        };

        Ok(Settings { linter })
    }
}

/// Validate and compile the `[lint.per-file-ignores]` map into a
/// [PerFileIgnores], expanding rule groups and checking rule names just like
/// `select`/`ignore`.
fn resolve_per_file_ignores(
    per_file_ignores: Option<&HashMap<String, Vec<String>>>,
    root: &Path,
) -> anyhow::Result<PerFileIgnores> {
    let Some(per_file_ignores) = per_file_ignores else {
        return Ok(PerFileIgnores::default());
    };

    let mut entries = Vec::with_capacity(per_file_ignores.len());

    for (pattern, rule_names) in per_file_ignores {
        let rules = resolve_rule_names(
            rule_names.iter().map(String::as_str),
            &format!("`per-file-ignores` for pattern '{pattern}'"),
        )?;
        entries.push((pattern.clone(), rules));
    }

    PerFileIgnores::new(root, entries)
}
