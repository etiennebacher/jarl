use crate::checker::Checker;
use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::get_unnamed_args;
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Reports function calls that use more than a configurable number of unnamed
/// arguments.
///
/// ## Why is this bad?
///
/// Relying on argument position forces the reader to remember the function
/// definition to understand what each value means. It also makes calls
/// fragile to changes in the argument order, for instance if the function is
/// updated in the future. Explicitly naming arguments in the function call
/// improves both readability and robustness of code.
///
/// This rule does not have an automatic fix.
///
/// ## Example
///
/// ```r
/// sub("a", "b", x, TRUE, FALSE)
/// ```
///
/// Use instead:
///
/// ```r
/// sub("a", "b", x, ignore.case = TRUE, perl = FALSE)
/// ```
/// <!-- docs: end -->
pub fn too_many_unnamed_arguments(
    ast: &RCall,
    fn_name: &str,
    checker: &Checker,
) -> anyhow::Result<Option<Diagnostic>> {
    let options = &checker.rule_options.too_many_unnamed_arguments;

    if options.skipped_functions.contains(fn_name) {
        return Ok(None);
    }

    // Count unnamed arguments, but not empty ones (nothing to name) nor the
    // `...` forwarding argument: it stands for arguments passed from the
    // enclosing function, which cannot be named here.
    let args = ast.arguments()?.items();
    let n_unnamed = get_unnamed_args(&args)
        .iter()
        .filter(|arg| {
            arg.value()
                .is_some_and(|value| !matches!(value, AnyRExpression::RDots(_)))
        })
        .count();

    if n_unnamed <= options.max_unnamed_args {
        return Ok(None);
    }

    let plural = if n_unnamed > 1 {
        "arguments"
    } else {
        "argument"
    };
    let range = ast.syntax().text_trimmed_range();
    let diagnostic = Diagnostic::new(
        ViolationData::new(
            Rule::TooManyUnnamedArguments,
            format!(
                "Calling a function with {n_unnamed} unnamed {plural} can be hard to read and is prone to mistakes."
            ),
            Some("Name the arguments to clarify what each value refers to.".to_string()),
        ),
        range,
        Fix::empty(),
    );

    Ok(Some(diagnostic))
}
