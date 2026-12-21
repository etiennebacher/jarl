use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{argument_name, get_function_name};
use air_r_syntax::*;
use biome_rowan::AstNode;

pub struct ImplicitDrop;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for subsetting with `x[, j]` or `x[i, j]` that doesn't set the
/// `drop` argument.
///
/// It doesn't report:
///
/// - `x[j]`, which always returns a data frame;
/// - `x[i, ]`, which doesn't select columns;
/// - `x[, j]` and `x[i, j]` where `j` surely selects more than one column,
///   such as `x[, c("a", "b")]` or `x[1, 1:3]`.
///
/// ## Why is this bad?
///
/// When `j` selects a single column, `x[, j]` and `x[i, j]` return a vector
/// if `x` is a `data.frame` but a one-column tibble if `x` is a `tbl_df`. Code
/// written for one may then silently break with the other. Setting
/// `drop = TRUE` or `drop = FALSE` makes the result the same for both.
///
/// This rule is disabled by default because `x[, j]` and `x[i, j]` are also
/// common with matrices and `data.table`, where they may be intended.
///
/// ## Example
///
/// ```r
/// df <- data.frame(a = 1:3, b = 4:6)
/// tbl <- tibble::as_tibble(df)
///
/// df[, "a"]  # vector
/// tbl[, "a"] # tibble
///
/// df[1, "a"]  # vector
/// tbl[1, "a"] # tibble
/// ```
///
/// Use instead:
/// ```r
/// df[, "a", drop = TRUE]  # vector
/// tbl[, "a", drop = TRUE] # vector
///
/// df[1, "a", drop = FALSE]  # data frame
/// tbl[1, "a", drop = FALSE] # tibble
/// ```
///
/// ## References
///
/// See `` ?`[.data.frame` `` and `?tibble::subsetting`.
/// <!-- docs: end -->
impl Violation for ImplicitDrop {
    fn rule(&self) -> Rule {
        Rule::ImplicitDrop
    }
    fn body(&self) -> String {
        "`x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles."
            .to_string()
    }
    fn suggestion(&self) -> Option<String> {
        Some("Set `drop = TRUE` or `drop = FALSE` explicitly.".to_string())
    }
}

/// Report `x[, j]` and `x[i, j]` calls that don't set `drop`.
pub fn implicit_drop(ast: &RSubset) -> anyhow::Result<Option<Diagnostic>> {
    let args: Vec<RArgument> = ast.arguments()?.items().into_iter().flatten().collect();

    // We only look at `x[, j]` and `x[i, j]`, so we skip `x[j]` and
    // `x[i, j, k]`.
    let [first, second] = args.as_slice() else {
        return Ok(None);
    };

    // Find `j` the way `[.data.frame` does: a named argument takes its slot,
    // and an unnamed one fills the slot left. For example, `x[j = "a", 1]`
    // selects column `"a"` in row 1. We skip calls with any other name, such
    // as `drop` or data.table's `by`, and calls that repeat a name.
    let j = match (
        argument_name(first).as_deref(),
        argument_name(second).as_deref(),
    ) {
        (None | Some("i"), None | Some("j")) => second,
        (Some("j"), None | Some("i")) | (None, Some("i")) => first,
        _ => return Ok(None),
    };
    let Some(j) = j.value() else {
        return Ok(None);
    };

    if is_data_table_j(&j) || min_known_length(&j) >= 2 {
        return Ok(None);
    }

    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(ImplicitDrop, range, Fix::empty())))
}

/// Return `true` if `j` only makes sense in a data.table, such as `.(a, b)`,
/// `list(a, b)` or `a := 1`.
fn is_data_table_j(j: &AnyRExpression) -> bool {
    match j {
        AnyRExpression::RBinaryExpression(bin) => bin
            .operator()
            .is_ok_and(|op| op.kind() == RSyntaxKind::WALRUS),
        AnyRExpression::RCall(call) => call
            .function()
            .is_ok_and(|f| matches!(get_function_name(f).as_str(), "." | "list" | "`:=`")),
        _ => false,
    }
}

/// Return the smallest number of columns that `expr` selects, if we can tell
/// it from the code alone. Return 0 when we can't tell.
///
/// We only trust indices that select one column each:
/// - a string, such as `"a"`;
/// - a number of at least 1, such as `2`.
///
/// Negative numbers, `0` and logicals can select fewer columns than there are
/// elements, so we don't trust them. For example, `x[, c(TRUE, FALSE)]` selects
/// one column.
fn min_known_length(expr: &AnyRExpression) -> usize {
    match expr {
        AnyRExpression::AnyRValue(value) => {
            if value.as_r_string_value().is_some() || numeric_value(value).is_some_and(|n| n >= 1.0)
            {
                1
            } else {
                0
            }
        }
        // `a:b` has `|b - a| + 1` elements, rounded down.
        AnyRExpression::RBinaryExpression(bin) => {
            let Ok(op) = bin.operator() else { return 0 };
            if op.kind() != RSyntaxKind::COLON {
                return 0;
            }
            let (Some(from), Some(to)) = (
                bin.left().ok().as_ref().and_then(as_numeric),
                bin.right().ok().as_ref().and_then(as_numeric),
            ) else {
                return 0;
            };
            if from < 1.0 || to < 1.0 {
                return 0;
            }
            (to - from).abs().floor() as usize + 1
        }
        // `c(...)` has as many elements as its arguments together, as long as
        // we can count each of them. We skip empty arguments: R fails on them
        // (`c("a", "b", )`), and that error isn't what this rule is about.
        AnyRExpression::RCall(call) => {
            if !call.function().is_ok_and(|f| get_function_name(f) == "c") {
                return 0;
            }
            let Ok(args) = call.arguments() else { return 0 };
            let mut total = 0;
            for arg in args.items().into_iter().flatten() {
                let Some(value) = arg.value() else {
                    continue;
                };
                let n = min_known_length(&value);
                if n == 0 {
                    return 0;
                }
                total += n;
            }
            total
        }
        _ => 0,
    }
}

/// Return the value of a numeric literal, such as `2` or `3L`.
fn as_numeric(expr: &AnyRExpression) -> Option<f64> {
    match expr {
        AnyRExpression::AnyRValue(value) => numeric_value(value),
        _ => None,
    }
}

fn numeric_value(value: &AnyRValue) -> Option<f64> {
    let token = if let Some(int) = value.as_r_integer_value() {
        int.value_token().ok()?
    } else {
        let double = value.as_r_double_value()?;
        double.value_token().ok()?
    };
    let text = token.text_trimmed();
    let text = text.strip_suffix('L').unwrap_or(text);
    let number: f64 = if text.starts_with('.') {
        format!("0{text}").parse().ok()?
    } else {
        text.parse().ok()?
    };
    (!number.is_nan()).then_some(number)
}
