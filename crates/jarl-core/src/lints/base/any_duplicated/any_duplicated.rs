use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{
    argument_name, get_named_args, get_nested_functions_content, get_unnamed_args,
    is_function_from, node_contains_comments,
};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

pub struct AnyDuplicated;

/// <!-- docs: start -->
/// Version added: 0.0.8
///
/// ## What it does
///
/// Checks for usage of `any(duplicated(...))`, including
/// `any(duplicated(x), duplicated(y))`.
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
/// y <- 1:10
/// any(duplicated(x))
/// any(duplicated(x), duplicated(y))
/// ```
///
/// Use instead:
/// ```r
/// x <- c(1:10000, 1, NA)
/// y <- 1:10
/// anyDuplicated(x) > 0
/// anyDuplicated(x) > 0 || anyDuplicated(y) > 0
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

/// Assignment operators bind more loosely than `||` and `>`.
const ASSIGNMENTS: &[RSyntaxKind] = &[
    RSyntaxKind::ASSIGN,
    RSyntaxKind::SUPER_ASSIGN,
    RSyntaxKind::ASSIGN_RIGHT,
    RSyntaxKind::SUPER_ASSIGN_RIGHT,
    RSyntaxKind::EQUAL,
];

/// Operators that bind more loosely than `>`, except `!`.
const LOOSER_THAN_COMPARISON: &[RSyntaxKind] = &[
    RSyntaxKind::AND,
    RSyntaxKind::AND2,
    RSyntaxKind::OR,
    RSyntaxKind::OR2,
    RSyntaxKind::TILDE,
    RSyntaxKind::ASSIGN,
    RSyntaxKind::SUPER_ASSIGN,
    RSyntaxKind::ASSIGN_RIGHT,
    RSyntaxKind::SUPER_ASSIGN_RIGHT,
    RSyntaxKind::EQUAL,
];

/// Check `any(duplicated(x))`, also in pipes, and
/// `any(duplicated(x), duplicated(y))`.
pub fn any_duplicated(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "any" {
        return Ok(None);
    }

    // `any()` is a primitive, so only an exact `na.rm` is an argument. Other
    // named arguments are values in `...`, as in `any(duplicated(x), y = TRUE)`.
    let arguments = ast.arguments()?.items();
    if get_named_args(&arguments)
        .iter()
        .any(|argument| argument_name(argument).as_deref() != Some("na.rm"))
    {
        return Ok(None);
    }

    if let Some((inner_content, outer_syntax)) =
        get_nested_functions_content(ast, fn_name, "any", "base", "duplicated", "base")?
    {
        // `>` binds more loosely than arithmetic and other operators, so the
        // fix needs parentheses as their operand:
        // `n + any(duplicated(x))` => `n + (anyDuplicated(x) > 0)`
        // `!` doesn't need them, but they make the fix easier to read:
        // `!any(duplicated(x))` => `!(anyDuplicated(x) > 0)`
        let mut fix = format!("anyDuplicated({inner_content}) > 0");
        if is_operand_of_other_operator(&outer_syntax, LOOSER_THAN_COMPARISON) {
            fix = format!("({fix})");
        }

        let range = outer_syntax.text_trimmed_range();
        return Ok(Some(Diagnostic::new(
            AnyDuplicated,
            range,
            Fix::new(range, fix, node_contains_comments(&outer_syntax)),
        )));
    }

    // `any(duplicated(x), duplicated(y))` => `anyDuplicated(x) > 0 || anyDuplicated(y) > 0`
    let contents = unwrap_or_return_none!(get_multiple_duplicated_content(ast)?);
    let mut fix = contents
        .iter()
        .map(|content| format!("anyDuplicated({content}) > 0"))
        .collect::<Vec<_>>()
        .join(" || ");

    // `||` binds more loosely than all operators except assignments:
    // `!any(duplicated(x), duplicated(y))` => `!(anyDuplicated(x) > 0 || anyDuplicated(y) > 0)`
    if is_operand_of_other_operator(ast.syntax(), ASSIGNMENTS) {
        fix = format!("({fix})");
    }

    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::AnyDuplicated,
            "`any(duplicated(...), duplicated(...))` is inefficient.".to_string(),
            Some("Use `anyDuplicated(...) > 0 || anyDuplicated(...) > 0` instead.".to_string()),
        ),
        range,
        Fix::new(range, fix, node_contains_comments(ast.syntax())),
    )))
}

/// Return the arguments of each `duplicated()` call in
/// `any(duplicated(x), duplicated(y))`, or `None` if `any()` has other unnamed
/// arguments.
fn get_multiple_duplicated_content(ast: &RCall) -> anyhow::Result<Option<Vec<String>>> {
    // On the right side of a pipe, the left side is the first argument of
    // `any()`, as in `x |> any(duplicated(y), duplicated(z))`.
    if ast
        .syntax()
        .parent()
        .and_then(RBinaryExpression::cast)
        .is_some_and(|binary| {
            binary
                .right()
                .is_ok_and(|right| right.syntax() == ast.syntax())
                && binary.operator().is_ok_and(|operator| {
                    operator.kind() == RSyntaxKind::PIPE
                        || (operator.kind() == RSyntaxKind::SPECIAL
                            && operator.text_trimmed() == "%>%")
                })
        })
    {
        return Ok(None);
    }

    let unnamed_args = get_unnamed_args(&ast.arguments()?.items());
    if unnamed_args.len() < 2 {
        return Ok(None);
    }

    let mut contents = Vec::with_capacity(unnamed_args.len());
    for argument in unnamed_args {
        let value = unwrap_or_return_none!(argument.value());
        let inner_call = unwrap_or_return_none!(value.as_r_call());
        if !is_function_from(inner_call, "duplicated", "base")? {
            return Ok(None);
        }

        // `anyDuplicated()` has the same arguments as `duplicated()`, so all
        // of them are kept.
        let inner_arguments = inner_call.arguments()?.items();
        if inner_arguments.is_empty() {
            return Ok(None);
        }
        contents.push(inner_arguments.syntax().text_trimmed().to_string());
    }

    Ok(Some(contents))
}

/// Whether `node` is the operand of an operator that isn't in `operators`.
fn is_operand_of_other_operator(node: &RSyntaxNode, operators: &[RSyntaxKind]) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let operator = if let Some(unary) = RUnaryExpression::cast_ref(&parent) {
        unary.operator()
    } else if let Some(binary) = RBinaryExpression::cast(parent) {
        binary.operator()
    } else {
        return false;
    };
    !operator.is_ok_and(|operator| operators.contains(&operator.kind()))
}
