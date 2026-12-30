use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{
    Formals, get_arg, get_arg_by_position, is_inside_definition_of, node_contains_comments,
};
use air_r_syntax::*;
use biome_rowan::AstNode;

const FORMALS_DO_CALL: Formals = &["what", "args", "quote", "envir"];

pub struct List2Df;

/// <!-- docs: start -->
/// Version added: 0.1.2
///
/// ## What it does
///
/// Checks for usage of `do.call(cbind.data.frame, x)`.
///
/// ## Why is this bad?
///
/// The goal of `do.call(cbind.data.frame, x)` is to concatenate multiple lists
/// elements of the same length into a `data.frame`. Since R 4.0.0, it is
/// possible to do this with `list2DF(x)`, which is more efficient and easier
/// to read than `do.call(cbind.data.frame, x)`.
///
/// This rule comes with a safe fix but is only enabled if the project
/// explicitly uses R >= 4.0.0 (or if the argument `--min-r-version` is passed
/// with a version >= 4.0.0).
///
/// ## Example
///
/// ```r
/// x <- list(a = 1:10, b = 11:20)
/// do.call(cbind.data.frame, x)
/// ```
///
/// Use instead:
/// ```r
/// x <- list(a = 1:10, b = 11:20)
/// list2DF(x)
/// ```
///
/// ## References
///
/// See `?list2DF`
/// <!-- docs: end -->
impl Violation for List2Df {
    fn rule(&self) -> Rule {
        Rule::List2df
    }
    fn body(&self) -> String {
        "`do.call(cbind.data.frame, x)` is inefficient and can be hard to read.".to_string()
    }
    fn suggestion(&self) -> Option<String> {
        Some("Use `list2DF(x)` instead.".to_string())
    }
}

pub fn list2df(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "do.call" {
        return Ok(None);
    }
    if is_inside_definition_of(ast.syntax(), "list2DF") {
        return Ok(None);
    }

    let arguments = ast.arguments()?.items();

    let what = unwrap_or_return_none!(get_arg(ast, FORMALS_DO_CALL, "what"));
    let args = unwrap_or_return_none!(get_arg(ast, FORMALS_DO_CALL, "args"));

    // Ensure there's not more than two arguments, don't know how to handle
    // `quote` and `envir` in `do.call()`.
    if get_arg_by_position(&arguments, 3).is_some() {
        return Ok(None);
    }

    let what_value = unwrap_or_return_none!(what.value());
    let txt = what_value.to_trimmed_text();
    // `do.call()` accepts quoted function names.
    if txt != "cbind.data.frame" && txt != "\"cbind.data.frame\"" && txt != "\'cbind.data.frame\'" {
        return Ok(None);
    }

    let args_value = unwrap_or_return_none!(args.value());
    let fix_content = args_value;

    let range = ast.syntax().text_trimmed_range();
    let diagnostic = Diagnostic::new(
        List2Df,
        range,
        Fix::new(
            range,
            format!("list2DF({})", fix_content.to_trimmed_text()),
            node_contains_comments(ast.syntax()),
        ),
    );

    Ok(Some(diagnostic))
}
