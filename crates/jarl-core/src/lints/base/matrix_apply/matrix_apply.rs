use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{
    Formals, get_arg, get_arg_by_name, is_inside_definition_of, node_contains_comments,
};
use air_r_syntax::*;
use biome_rowan::AstNode;
use biome_rowan::AstSeparatedList;

/// Omits `simplify`, which follows `...`.
const FORMALS_APPLY: Formals = &["X", "MARGIN", "FUN"];

/// <!-- docs: start -->
/// Version added: 0.0.16
///
/// ## What it does
///
/// Checks for usage of `apply(x, 1/2, mean/sum)`.
///
/// ## Why is this bad?
///
/// `apply()` with `FUN = sum` or `FUN = mean` are inefficient when `MARGIN` is
/// 1 or 2. `colSums()`, `rowSums()`, `colMeans()`, `rowMeans()` are both easier
/// to read and much more efficient.
///
/// This rule provides an automated fix, except when extra arguments (outside
/// of `na.rm`) are provided. In other words, this would be marked as lint and
/// could be automatically replaced:
/// ```r
/// dat <- data.frame(x = 1:3, y = 4:6)
/// apply(dat, 1, mean, na.rm = TRUE)
/// ```
/// but this wouldn't:
/// ```r
/// dat <- data.frame(x = 1:3, y = 4:6)
/// apply(dat, 1, mean, trim = 0.2)
/// ```
///
/// ## Example
///
/// ```r
/// dat <- data.frame(x = 1:3, y = 4:6)
/// apply(dat, 1, sum)
/// apply(dat, 2, sum)
/// apply(dat, 1, mean)
/// apply(dat, 2, mean)
/// apply(dat, 2, mean, na.rm = TRUE)
/// ```
///
/// Use instead:
/// ```r
/// dat <- data.frame(x = 1:3, y = 4:6)
/// rowSums(dat)
/// colSums(dat)
/// rowMeans(dat)
/// colMeans(dat)
/// colMeans(dat, na.rm = TRUE)
/// ```
///
/// ## References
///
/// See `?colSums`
/// <!-- docs: end -->
pub fn matrix_apply(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "apply" {
        return Ok(None);
    }

    let args = ast.arguments()?.items();
    let x = get_arg(ast, FORMALS_APPLY, "X");
    let margin = get_arg(ast, FORMALS_APPLY, "MARGIN");
    let fun = get_arg(ast, FORMALS_APPLY, "FUN");

    // We allow having `na.rm` as additional argument but it must be named anyway.
    // If it is present and we still have more than 4 args, it means that there
    // are extra args that we don't know how to handle so we just exit early.
    let na_rm = get_arg_by_name(&args, "na.rm");
    let is_na_rm_present = na_rm.is_some();
    if (is_na_rm_present && args.iter().count() > 4)
        || (!is_na_rm_present && args.iter().count() > 3)
    {
        return Ok(None);
    }

    let x_value = unwrap_or_return_none!(x.and_then(|arg| arg.value()));
    let x = x_value.to_trimmed_string();

    let fun_value = unwrap_or_return_none!(fun.and_then(|arg| arg.value()));
    let fun = fun_value.to_trimmed_string();

    if fun != "mean" && fun != "sum" {
        return Ok(None);
    }

    // MARGIN could be c(1, 2), in which case we don't know what to do.
    let margin_value = unwrap_or_return_none!(margin.and_then(|arg| arg.value()));

    let margin_text = margin_value.to_trimmed_string();
    let margin = if margin_text == "1" || margin_text == "1L" {
        "1"
    } else if margin_text == "2" || margin_text == "2L" {
        "2"
    } else {
        return Ok(None);
    };

    let fun = fun.as_str();
    let range = ast.syntax().text_trimmed_range();
    let (msg, suggestion) = match (fun, margin) {
        ("mean", "1") => (
            "`apply(x, 1, mean)` is inefficient.",
            "Use `rowMeans(x)` instead.",
        ),
        ("mean", "2") => (
            "`apply(x, 2, mean)` is inefficient.",
            "Use `colMeans(x)` instead.",
        ),
        ("sum", "1") => (
            "`apply(x, 1, sum)` is inefficient.",
            "Use `rowSums(x)` instead.",
        ),
        ("sum", "2") => (
            "`apply(x, 2, sum)` is inefficient.",
            "Use `colSums(x)` instead.",
        ),
        _ => unreachable!(),
    };

    let fix_na_rm = if is_na_rm_present {
        [", ", &na_rm.unwrap().to_trimmed_string()].join("")
    } else {
        "".to_string()
    };

    let callee = match (fun, margin) {
        ("mean", "1") => "rowMeans",
        ("mean", "2") => "colMeans",
        ("sum", "1") => "rowSums",
        ("sum", "2") => "colSums",
        _ => unreachable!(),
    };
    // The fix would call `callee` inside its own definition, as in
    // `rowSums <- function(x) apply(x, 1, sum)`.
    if is_inside_definition_of(ast.syntax(), callee) {
        return Ok(None);
    }
    let fix = format!("{callee}({x}{fix_na_rm})");

    let diagnostic = Diagnostic::new(
        ViolationData::new(
            Rule::MatrixApply,
            msg.to_string(),
            Some(suggestion.to_string()),
        ),
        range,
        Fix::new(range, fix, node_contains_comments(ast.syntax())),
    );

    Ok(Some(diagnostic))
}
