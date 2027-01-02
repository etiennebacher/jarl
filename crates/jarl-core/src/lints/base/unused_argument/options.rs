use std::collections::HashSet;

use crate::rule_options::resolve_with_extend;

/// Default functions that can read the arguments of the calling function
/// without naming them.
const DEFAULT_CAPTURING_FUNCTIONS: &[&str] = &[
    // The call or the function itself
    "match.call",
    "sys.call",
    "sys.function",
    "nargs",
    "call_match",
    "current_call",
    "current_fn",
    // The environment
    "environment",
    "sys.frame",
    "sys.frames",
    "current_env",
    // Dispatch to another function with the same arguments
    "UseMethod",
    "NextMethod",
    "standardGeneric",
    "callGeneric",
    "callNextMethod",
    "S7_dispatch",
    // Lookup by name
    "get",
    "get0",
    "mget",
    "dynGet",
    "exists",
    "ls",
    // Evaluation of code built elsewhere
    "eval",
    "eval.parent",
    "evalq",
    "eval_bare",
];

/// <!-- docs: start -->
/// Some functions can read the arguments of the function that calls them without
/// naming them, for example `match.call()` or `environment()`. If a function body
/// contains a call to one of them, Jarl can't know which arguments are used, so it
/// doesn't report any.
///
/// Use `capturing-functions` to fully replace the default list of such functions.
/// Use `extend-capturing-functions` to add to the default list. Specifying both is
/// an error.
///
/// Function names in `capturing-functions` or `extend-capturing-functions` also
/// match namespaced calls, e.g. `capturing-functions = ["current_env"]` will match
/// `current_env()` and `rlang::current_env()`.
///
/// `environment()` only counts when it has no arguments, because `environment(fn)`
/// returns the environment of another function.
///
/// ### Default values
///
/// ```toml
/// capturing-functions = [
///     # The call or the function itself
///     "match.call",
///     "sys.call",
///     "sys.function",
///     "nargs",
///     "call_match",       # from {rlang}
///     "current_call",     # from {rlang}
///     "current_fn",       # from {rlang}
///     # The environment
///     "environment",
///     "sys.frame",
///     "sys.frames",
///     "current_env",      # from {rlang}
///     # Dispatch to another function with the same arguments
///     "UseMethod",
///     "NextMethod",
///     "standardGeneric",
///     "callGeneric",
///     "callNextMethod",
///     "S7_dispatch",      # from {S7}
///     # Lookup by name
///     "get",
///     "get0",
///     "mget",
///     "dynGet",
///     "exists",
///     "ls",
///     # Evaluation of code built elsewhere
///     "eval",
///     "evalq",
///     "eval_bare"         # from {rlang}
/// ]
/// ```
///
/// ### TOML settings
///
/// ```toml
/// [lint]
/// ...
///
/// [lint.unused_argument]
/// # `capture_args()` is a custom function that reads the caller's environment.
/// extend-capturing-functions = ["capture_args"]
/// ```
/// <!-- docs: end -->
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct UnusedArgumentOptions {
    pub capturing_functions: Option<Vec<String>>,
    pub extend_capturing_functions: Option<Vec<String>>,
}

/// Resolved options for the `unused_argument` rule, ready for use during
/// linting.
#[derive(Clone, Debug)]
pub struct ResolvedUnusedArgumentOptions {
    pub capturing_functions: HashSet<String>,
}

impl ResolvedUnusedArgumentOptions {
    pub fn resolve(options: Option<&UnusedArgumentOptions>) -> anyhow::Result<Self> {
        let (base, extend) = match options {
            Some(opts) => (
                opts.capturing_functions.as_ref(),
                opts.extend_capturing_functions.as_ref(),
            ),
            None => (None, None),
        };

        let capturing_functions = resolve_with_extend(
            base,
            extend,
            DEFAULT_CAPTURING_FUNCTIONS,
            "unused_argument",
            "capturing-functions",
        )?;

        Ok(Self { capturing_functions })
    }
}
