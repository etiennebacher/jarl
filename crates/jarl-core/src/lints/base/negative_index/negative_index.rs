use crate::diagnostic::{Diagnostic, Fix, ViolationData};
use crate::rule_set::Rule;
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

use super::index_value::{IndexStatus, IndexValue, classify};
use super::reference_status::reference_status;
use super::syntax::{
    call_name_and_package, has_single_reference_argument, reference, unparenthesized,
};
use super::variable_positions::VariablePositions;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for `[]` subsetting with non-literal negative indices, such as
/// variables, fields, or calls (`x[-idx]`, `x[-obj$idx]`,
/// `x[-which(x == 99)]`), as well as negated indices known to be zero or empty
/// (`x[-0]`, `x[-integer(0)]`, or `x[-idx]` after `idx <- 0`).
///
/// This rule does not report:
///
/// - Named arguments in `[]` (e.g., `dt[x, roll = -tol]`).
/// - Non-zero literals, constant arithmetic, non-zero `:` sequences, and `c()`
///   calls with a positive subscript (e.g., `x[-1]`, `x[-(1:n)]`,
///   `x[-c(idx, 1)]`).
/// - The subsetted object's own length or dimensions (e.g., `x[-length(x)]`,
///   `df[-nrow(df), ]`), or group size helpers (`x[-n()]`, `dt[-.N]`).
/// - Unmodified `for` loop variables iterating over `seq_along()`, `seq_len()`,
///   `which()`, or a positive integer range (e.g., `1:10`), and the first
///   parameter of a function applied to such a sequence with `lapply()`,
///   `sapply()`, `vapply()`, or `purrr::map()` and its variants (e.g.,
///   `sapply(seq_along(x), function(i) x[-i])`).
/// - Variables and fields guarded against being empty by an `if`/`while`
///   condition, `&&`/`||`, an early exit, or `stopifnot()` (e.g.,
///   `if (length(idx) > 0) x[-idx]`).
/// - Variables previously assigned a non-zero constant, non-zero `:` sequence,
///   or positive `c()` call (e.g., `idx <- c(1, 3); x[-idx]`).
///
/// ## Why is this bad?
///
/// If `idx` is empty or `0`, `x[-idx]` selects no elements instead of keeping
/// all of `x`. For example, trying to remove a value that is not present
/// returns an empty vector:
///
/// ```r
/// x <- 1:10
/// x[-which(x == 99)]
/// #> integer(0)
/// ```
///
/// Since `99` is not in `x`, the intended result is the unchanged vector `1:10`
/// rather than an empty vector.
///
/// No automatic fix is provided. Handle empty or zero indices explicitly or use
/// a logical index when possible.
///
/// ## Example
///
/// ```r
/// x <- 1:10
/// x[-which(x == 99)]
/// ```
///
/// Use instead:
///
/// ```r
/// x <- 1:10
/// x[x != 99]
///
/// # Or handle empty indices explicitly when you already have an index vector:
/// idx <- which(x == 99)
/// if (length(idx) > 0) x[-idx] else x
/// ```
/// <!-- docs: end -->
pub fn negative_index(ast: &RSubset) -> anyhow::Result<Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let arguments = ast.arguments()?.items();
    let positional_arguments = || {
        arguments
            .iter()
            .filter(|arg| !arg.as_ref().is_ok_and(|arg| arg.name_clause().is_some()))
    };
    let index_count = positional_arguments().count();
    for (position, arg) in positional_arguments().enumerate() {
        let arg = arg?;
        let Some(index) = arg.value() else {
            continue;
        };

        let AnyRExpression::RUnaryExpression(unary) = unparenthesized(index.clone())? else {
            continue;
        };
        if unary.operator()?.kind() != RSyntaxKind::MINUS {
            continue;
        }

        let operand = unparenthesized(unary.argument()?)?;
        if is_subset_extent(ast, &operand, position, index_count)? {
            continue;
        }

        let status = match reference(&operand) {
            Some(reference) => {
                let is_group_size = position == 0 && index_count <= 2 && reference.text == ".N";
                let variables = VariablePositions::for_node(ast.syntax());
                match reference_status(&unary, reference, &variables)? {
                    IndexStatus::Safe => continue,
                    // Exempt `.N` only after checking for an explicit zero assignment.
                    IndexStatus::Unknown if is_group_size => continue,
                    status => status,
                }
            }
            None => match classify(&operand)? {
                IndexValue::Zero => IndexStatus::Zero,
                IndexValue::Empty => IndexStatus::Empty,
                IndexValue::Unknown => IndexStatus::Unknown,
                IndexValue::Positive | IndexValue::NonZero | IndexValue::Other => continue,
            },
        };
        let (message, suggestion) = match status {
            IndexStatus::Zero => (
                "This index is zero, so negating it drops every element instead of none.",
                "Use a logical index, or handle a zero index explicitly.",
            ),
            IndexStatus::Empty => (
                "This index is empty, so negating it drops every element instead of none.",
                "Use a logical index, or handle an empty index explicitly.",
            ),
            _ => (
                "If this index is empty or zero, negating it drops every element instead of none.",
                "Use a logical index, or check that the index is nonempty and nonzero first.",
            ),
        };
        diagnostics.push(Diagnostic::new(
            ViolationData::new(
                Rule::NegativeIndex,
                message.to_string(),
                Some(suggestion.to_string()),
            ),
            index.syntax().text_trimmed_range(),
            Fix::empty(),
        ));
    }
    Ok(diagnostics)
}

/// Match a group size or the extent of the object along the indexed dimension.
/// Restrict extent checks to variables: repeated calls can return different objects.
fn is_subset_extent(
    subset: &RSubset,
    operand: &AnyRExpression,
    position: usize,
    index_count: usize,
) -> anyhow::Result<bool> {
    let AnyRExpression::RCall(call) = operand else {
        return Ok(false);
    };
    let Some((name, package)) = call_name_and_package(call)? else {
        return Ok(false);
    };
    if name == "n" && index_count == 1 && matches!(package.as_deref(), None | Some("dplyr")) {
        return Ok(call.arguments()?.items().is_empty());
    }
    if !matches!(package.as_deref(), None | Some("base"))
        || !matches!(
            (index_count, position, name.as_str()),
            (1, 0, "length" | "ncol" | "NCOL") | (2, 0, "nrow" | "NROW") | (2, 1, "ncol" | "NCOL")
        )
    {
        return Ok(false);
    }
    let Some(object) = reference(&subset.function()?) else {
        return Ok(false);
    };
    has_single_reference_argument(call, &object.text)
}
