//! The `negative_index` rule: entry point and documentation.

use crate::diagnostic::{Diagnostic, Fix, ViolationData};
use crate::rule_set::Rule;
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

use super::index_value::{IndexStatus, classify};
use super::reference_status::Target;
use super::syntax::{call_name_and_package, only_argument, reference, unparenthesized};

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for negative indices in `[]` that may be empty or zero, such as
/// `x[-idx]` or `x[-which(x == 99)]`. It also reports negative indices known
/// to be zero or empty, such as `x[-0]` or `x[-integer(0)]`.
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
/// This may be unexpected, as one could think that removing elements that don't
/// exist in the input would return the input unchanged.
///
/// No automatic fix is provided. Handle empty or zero indices explicitly or use
/// a logical index when possible.
///
/// ## Details
///
/// There are many cases where `x[-y]` is safe, for instance if `y` is the
/// indexing variable of a `for` loop, if `x[-y]` is done within
/// an `if (length(y) > 0)` condition, among other cases.
///
/// This rule may very well report false positives because of all the ways one
/// can ensure that this negative subsetting is safe. However, this rule will
/// *not* report the following cases:
///
/// - non-zero and non-empty literals and constant expressions, such as
///   `x[-1]`, or `x[-(1:n)]`.
/// - uses of the subsetted object's own length or dimensions, such as
///   `x[-length(x)]`, or `m[, -ncol(m)]`.
/// - unmodified `for` loop variables, as in `for (i in 1:n) x[-i]`.
/// - an index corresponding to the first parameter passed to `seq_along()`,
///   `seq_len()`, or `which()`, within `lapply()`, `purrr::map()`, and variants,
///   as in `sapply(seq_along(x), function(i) x[-i])`.
/// - when the length of the object used to subset has already been checked and
///   not modified since, such as `if (length(idx) > 0) x[-idx]` or
///   `stopifnot(length(idx) > 0)`, or `idx <- c(1, 3); x[-idx]`.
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
/// if (length(idx) > 0) {
///   x <- x[-idx]
/// }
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

        // `dt[, -..cols]` keeps every column if `cols` is empty or zero.
        if position == 1
            && reference(&operand).is_some_and(|reference| reference.text.starts_with(".."))
        {
            continue;
        }

        // Exempt `.N` only after checking for an explicit zero assignment.
        let is_group_size = position == 0
            && index_count <= 2
            && reference(&operand).is_some_and(|reference| reference.text == ".N");
        let status = match Target::new(&unary, &operand)? {
            Some(target) => target.status(&unary, |value| {
                measured_object(ast, value, position, index_count)
            })?,
            None => classify(&operand)?.status(),
        };
        let (message, suggestion) = match status {
            IndexStatus::Safe => continue,
            IndexStatus::Unknown if is_group_size => continue,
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
    Ok(measured_object(subset, operand, position, index_count)?.is_some())
}

/// Return the subsetted object if `expression` is its extent along the indexed
/// dimension, such as `length(x)` for `x[-length(x)]`. Only match variables and
/// fields: repeated calls can return different objects.
fn measured_object(
    subset: &RSubset,
    expression: &AnyRExpression,
    position: usize,
    index_count: usize,
) -> anyhow::Result<Option<AnyRExpression>> {
    let AnyRExpression::RCall(call) = expression else {
        return Ok(None);
    };
    let Some((name, package)) = call_name_and_package(call)? else {
        return Ok(None);
    };
    if !matches!(package.as_deref(), None | Some("base"))
        || !matches!(
            (index_count, position, name.as_str()),
            (1, 0, "length" | "ncol" | "NCOL") | (2, 0, "nrow" | "NROW") | (2, 1, "ncol" | "NCOL")
        )
    {
        return Ok(None);
    }
    let object = subset.function()?;
    let (Some(subsetted), Some(measured)) = (
        reference(&object),
        only_argument(call)?.and_then(|argument| reference(&argument)),
    ) else {
        return Ok(None);
    };
    Ok((subsetted.text == measured.text).then_some(object))
}
