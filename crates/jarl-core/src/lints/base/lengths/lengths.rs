use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{Formals, get_arg, is_inside_definition_of, node_contains_comments};
use air_r_syntax::*;
use anyhow::Context;
use biome_rowan::AstNode;

/// Omits `simplify` and `USE.NAMES`, which follow `...`.
const FORMALS_SAPPLY: Formals = &["X", "FUN"];
/// Omits `USE.NAMES`, which follows `...`.
const FORMALS_VAPPLY: Formals = &["X", "FUN", "FUN.VALUE"];
/// Omits `.progress`, which follows `...`.
const FORMALS_MAP_DBL: Formals = &[".x", ".f"];

pub struct Lengths;

/// <!-- docs: start -->
/// Version added: 0.0.8
///
/// ## What it does
///
/// Checks for usage of `length()` in several functions that apply it to each
/// element of a list, such as `lapply()`, `vapply()`, `purrr::map()`, etc.,
/// and replaces it with `lengths()`.
///
/// ## Why is this bad?
///
/// `lengths()` is faster and more memory-efficient than applying `length()`
/// on each element of the list.
///
/// ## Example
///
/// ```r
/// x <- list(a = 1, b = 2:3, c = 1:10)
/// sapply(x, length)
/// ```
///
/// Use instead:
/// ```r
/// x <- list(a = 1, b = 2:3, c = 1:10)
/// lengths(x)
/// ```
///
/// ## References
///
/// See `?lengths`
/// <!-- docs: end -->
impl Violation for Lengths {
    fn rule(&self) -> Rule {
        Rule::Lengths
    }
    fn body(&self) -> String {
        "Using `length()` on each element of a list is inefficient.".to_string()
    }
    fn suggestion(&self) -> Option<String> {
        Some("Use `lengths()` instead.".to_string())
    }
}

pub fn lengths(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    let funs_to_watch = ["sapply", "vapply", "map_dbl", "map_int"];
    if !funs_to_watch.contains(&fn_name) {
        return Ok(None);
    }
    if is_inside_definition_of(ast.syntax(), "lengths") {
        return Ok(None);
    }

    let formals = match fn_name {
        "map_dbl" | "map_int" => FORMALS_MAP_DBL,
        "vapply" => FORMALS_VAPPLY,
        _ => FORMALS_SAPPLY,
    };
    let arg_x = get_arg(ast, formals, formals[0]);
    let arg_fun = get_arg(ast, formals, formals[1]);

    if let Some(arg_fun) = arg_fun
        && arg_fun
            .value()
            .context("Found named argument without any value")?
            .into_syntax()
            .text_trimmed()
            == "length"
    {
        let arg_x = unwrap_or_return_none!(arg_x.and_then(|arg| arg.value()));
        let range = ast.syntax().text_trimmed_range();
        let diagnostic = Diagnostic::new(
            Lengths,
            range,
            Fix::new(
                range,
                format!("lengths({})", arg_x.into_syntax().text_trimmed()),
                node_contains_comments(ast.syntax()),
            ),
        );
        return Ok(Some(diagnostic));
    };

    Ok(None)
}
