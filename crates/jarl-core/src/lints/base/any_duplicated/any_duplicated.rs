use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_nested_functions_content, node_contains_comments};
use air_r_syntax::*;

pub struct AnyDuplicated;

/// <!-- docs: start -->
/// Version added: 0.0.8
///
/// ## What it does
///
/// Checks for usage of `any(duplicated(...))`.
///
/// ## Why is this bad?
///
/// `any(duplicated(...))` is valid code but requires the evaluation of
/// `duplicated()` on the entire input first.
///
/// There is a more efficient function in base R called `anyDuplicated()` that
/// is more efficient, both in speed and memory used. `anyDuplicated()` returns
/// the index of the first duplicated value, or 0 if there is none.
///
/// Therefore, we can replace `any(duplicated(...))` by `anyDuplicated(...) > 0`.
///
/// ## Example
///
/// ```r
/// x <- c(1:10000, 1, NA)
/// any(duplicated(x))
/// ```
///
/// Use instead:
/// ```r
/// x <- c(1:10000, 1, NA)
/// anyDuplicated(x) > 0
/// ```
///
/// ## References
///
/// See `?anyDuplicated`
/// <!-- docs: end -->
impl Violation for AnyDuplicated {
    fn rule(&self) -> Rule {
        Rule::AnyDuplicated
    }
    fn body(&self) -> String {
        "`any(duplicated(...))` is inefficient.".to_string()
    }
    fn suggestion(&self) -> Option<String> {
        Some("Use `anyDuplicated(...) > 0` instead.".to_string())
    }
}

pub fn any_duplicated(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    let (inner_content, outer_syntax) = unwrap_or_return_none!(get_nested_functions_content(
        ast,
        fn_name,
        "any",
        "base",
        "duplicated",
        "base"
    )?);

    let range = outer_syntax.text_trimmed_range();
    Ok(Some(Diagnostic::new(
        AnyDuplicated,
        range,
        Fix::new(
            range,
            format!("anyDuplicated({inner_content}) > 0"),
            node_contains_comments(&outer_syntax),
        ),
    )))
}
