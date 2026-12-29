use crate::diagnostic::*;
use crate::rule_set::Rule;
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for `0` used as an index in `[` and `[[`, such as `x[0]` or `x[[0]]`.
///
/// It doesn't report `x[0, ]` and `x[, 0]`, which are common ways to keep the
/// columns or the rows of a data frame or a matrix without its content.
///
/// ## Why is this bad?
///
/// In R, the first element of an object has index 1. Using `0` is often a mistake
/// made by people used to languages where indexing starts at 0:
///
/// - `x[0]` doesn't fail but returns an empty object;
/// - `x[[0]]` is an error for vectors and lists.
///
/// This rule doesn't have an automatic fix because `x[0]` can be used on purpose,
/// for example to get an empty vector of the same type as `x`.
///
/// ## Example
///
/// ```r
/// x <- c("a", "b", "c")
/// x[0]
/// x[[0]]
/// ```
///
/// Use instead:
///
/// ```r
/// x <- c("a", "b", "c")
/// x[1]
/// x[[1]]
/// ```
///
/// ## References
///
/// See `?Extract`.
/// <!-- docs: end -->
pub fn zero_indexing(ast: &RSubset) -> anyhow::Result<Option<Diagnostic>> {
    if !has_zero_index(&ast.arguments()?.items())? {
        return Ok(None);
    }
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::ZeroIndexing,
            "Indexing starts at 1 in R, so `x[0]` returns an empty object.".to_string(),
            Some("Use `x[1]` to get the first element.".to_string()),
        ),
        ast.syntax().text_trimmed_range(),
        Fix::empty(),
    )))
}

/// Same as `zero_indexing()` but for `x[[0]]`.
pub fn zero_indexing_2(ast: &RSubset2) -> anyhow::Result<Option<Diagnostic>> {
    if !has_zero_index(&ast.arguments()?.items())? {
        return Ok(None);
    }
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::ZeroIndexing,
            "Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.".to_string(),
            Some("Use `x[[1]]` to get the first element.".to_string()),
        ),
        ast.syntax().text_trimmed_range(),
        Fix::empty(),
    )))
}

/// Check whether one of the indices is a literal zero and none of them is left
/// empty.
///
/// Named arguments, such as `drop = 0`, are not indices so they are ignored.
fn has_zero_index(args: &RArgumentList) -> anyhow::Result<bool> {
    let mut has_zero = false;
    for arg in args.iter() {
        let arg = arg?;
        if arg.name_clause().is_some() {
            continue;
        }
        let Some(index) = arg.value() else {
            return Ok(false);
        };
        has_zero |= is_zero(&index)?;
    }
    Ok(has_zero)
}

/// Check whether `expression` is a literal zero, such as `0`, `0L` or `0.0`.
fn is_zero(expression: &AnyRExpression) -> anyhow::Result<bool> {
    let token = match expression {
        AnyRExpression::AnyRValue(AnyRValue::RIntegerValue(value)) => value.value_token()?,
        AnyRExpression::AnyRValue(AnyRValue::RDoubleValue(value)) => value.value_token()?,
        _ => return Ok(false),
    };
    let number = token.text_trimmed().trim_end_matches('L').parse::<f64>();
    Ok(number.is_ok_and(|number| number == 0.0))
}
