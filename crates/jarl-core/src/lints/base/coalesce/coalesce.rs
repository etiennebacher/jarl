use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::StatementsExt;
use crate::utils::{get_function_name, get_function_namespace_prefix, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: 0.0.19
///
/// ## What it does
///
/// Checks for `if` statements that return a default value when an object is
/// `NULL`, such as `if (is.null(x)) y else x` or `if (!is.null(x)) x else y`,
/// and recommends `x %||% y` instead. It also reports
/// `if (is.null(x)) NULL else x`, which is the same as `x`.
///
/// ## Why is this bad?
///
/// `x %||% y` returns `y` if `x` is `NULL`, and `x` otherwise. It is shorter
/// than the `if` statement and doesn't repeat `x`.
///
/// This rule is only enabled if the project uses R >= 4.4.0, since `%||%` was
/// introduced in this version.
///
/// This rule has automatic fixes, except in two cases:
///
/// - The default value has several expressions, as in
///   `if (is.null(x)) { y <- 1; y } else x`.
/// - `x` contains a function call, as in `if (is.null(f())) y else f()`.
///   The `if` statement calls `f()` twice but `%||%` calls it once, which
///   changes the behavior of calls with side effects.
///
/// ## Example
///
/// ```r
/// x <- NULL
/// y <- 2
///
/// if (is.null(x)) y else x
///
/// if (!is.null(x)) {
///   x
/// } else {
///   y
/// }
/// ```
///
/// Use instead:
/// ```r
/// x <- NULL
/// y <- 2
///
/// x %||% y # (in both cases)
/// ```
///
/// ## References
///
/// See `?Control`
/// <!-- docs: end -->
pub fn coalesce(ast: &RIfStatement) -> anyhow::Result<Option<Diagnostic>> {
    let Some(else_clause) = ast.else_clause() else {
        return Ok(None);
    };
    let Some((tested, negated)) = is_null_test(&ast.condition()?)? else {
        return Ok(None);
    };

    // The value branch returns `x`, the default branch returns `y`.
    let (value, default) = if negated {
        (ast.consequence()?, else_clause.alternative()?)
    } else {
        (else_clause.alternative()?, ast.consequence()?)
    };
    let Some(value) = single_expression(&value) else {
        return Ok(None);
    };

    // In `if (is.null(s <- f())) y else s`, the value branch returns `s`.
    let assigned = assignment_target(&tested)?;
    if value.to_trimmed_string() != assigned.as_ref().unwrap_or(&tested).to_trimmed_string() {
        return Ok(None);
    }

    let default = single_expression(&default);
    let null_default = matches!(default, Some(AnyRExpression::RNullExpression(_)));
    let (msg, mut help) = match (negated, null_default) {
        (false, false) => (
            "`if (is.null(x)) y else x` can be written with `%||%`.",
            "Use `x %||% y` instead.",
        ),
        (true, false) => (
            "`if (!is.null(x)) x else y` can be written with `%||%`.",
            "Use `x %||% y` instead.",
        ),
        (false, true) => (
            "`if (is.null(x)) NULL else x` always returns `x`.",
            "Use `x` instead.",
        ),
        (true, true) => (
            "`if (!is.null(x)) x else NULL` always returns `x`.",
            "Use `x` instead.",
        ),
    };

    // `%||%` evaluates `x` once instead of twice, which may change the
    // behavior of calls with side effects. A default with several
    // expressions can't be moved either.
    let fix_content = if value
        .syntax()
        .descendants()
        .any(|node| RCall::can_cast(node.kind()))
    {
        help = "Use `x %||% y` instead. There is no automatic fix because `%||%` evaluates `x` only once.";
        None
    } else if null_default {
        let wrap = assigned.is_some() || (needs_parentheses(&tested) && is_operand(ast.syntax()));
        Some(parenthesize_if(wrap, tested.to_trimmed_string()))
    } else {
        default.map(|default| {
            let fix = format!("{} %||% {}", operand(&tested), operand(&default));
            // Add parentheses when the `if` statement is an operand of an
            // operator that binds at least as tightly as `%||%`: unary
            // operators, `^`, `:`, `%%` operators, and `|>`.
            let parent = ast.syntax().parent();
            let is_unary_operand = parent
                .as_ref()
                .is_some_and(|parent| RUnaryExpression::can_cast(parent.kind()));
            let is_tight_binary_operand =
                parent
                    .and_then(RBinaryExpression::cast)
                    .is_some_and(|binary| {
                        binary.operator().is_ok_and(|operator| {
                            matches!(
                                operator.kind(),
                                RSyntaxKind::EXPONENTIATE
                                    | RSyntaxKind::COLON
                                    | RSyntaxKind::SPECIAL
                                    | RSyntaxKind::PIPE
                            )
                        })
                    });
            parenthesize_if(is_unary_operand || is_tight_binary_operand, fix)
        })
    };

    let range = ast.syntax().text_trimmed_range();
    let skip_fix = fix_content.is_none() || node_contains_comments(ast.syntax());
    Ok(Some(Diagnostic::new(
        ViolationData::new(Rule::Coalesce, msg.to_string(), Some(help.to_string())),
        range,
        Fix::new(range, fix_content.unwrap_or_default(), skip_fix),
    )))
}

/// Return the argument of `is.null()` in `is.null(x)` or `!is.null(x)`,
/// possibly in parentheses, and whether it is negated.
fn is_null_test(condition: &AnyRExpression) -> anyhow::Result<Option<(AnyRExpression, bool)>> {
    let mut condition = skip_parentheses(condition.clone())?;
    let mut negated = false;
    if let AnyRExpression::RUnaryExpression(unary) = &condition
        && unary.operator()?.kind() == RSyntaxKind::BANG
    {
        condition = skip_parentheses(unary.argument()?)?;
        negated = true;
    }

    let AnyRExpression::RCall(call) = condition else {
        return Ok(None);
    };
    let function = call.function()?;
    let is_base_is_null = get_function_name(function.clone()) == "is.null"
        && get_function_namespace_prefix(function).is_none_or(|prefix| prefix == "base::");
    if !is_base_is_null {
        return Ok(None);
    }

    let mut arguments = call.arguments()?.items().iter();
    let (Some(Ok(argument)), None) = (arguments.next(), arguments.next()) else {
        return Ok(None);
    };
    Ok(argument.value().map(|value| (value, negated)))
}

fn skip_parentheses(mut expr: AnyRExpression) -> anyhow::Result<AnyRExpression> {
    while let AnyRExpression::RParenthesizedExpression(parenthesized) = expr {
        expr = parenthesized.body()?;
    }
    Ok(expr)
}

/// Return the expression of a branch: the branch itself, or the only
/// expression in braces. Return `None` for braces with several expressions.
fn single_expression(branch: &AnyRExpression) -> Option<AnyRExpression> {
    let AnyRExpression::RBracedStatements(braced) = branch else {
        return Some(branch.clone());
    };
    match braced.expressions().as_slice() {
        [expression] => Some(expression.clone()),
        _ => None,
    }
}

/// Return the variable assigned in `s <- f()` or `f() -> s`.
fn assignment_target(expr: &AnyRExpression) -> anyhow::Result<Option<AnyRExpression>> {
    let AnyRExpression::RBinaryExpression(binary) = expr else {
        return Ok(None);
    };
    Ok(match binary.operator()?.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN => Some(binary.left()?),
        RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => Some(binary.right()?),
        _ => None,
    })
}

fn parenthesize_if(condition: bool, text: String) -> String {
    if condition { format!("({text})") } else { text }
}

/// Return the text of `expr`, with parentheses if it can't be an operand of
/// `%||%` as is.
fn operand(expr: &AnyRExpression) -> String {
    parenthesize_if(needs_parentheses(expr), expr.to_trimmed_string())
}

/// Check whether `expr` needs parentheses as an operand of `%||%`. Only `^`,
/// `:`, unary `-` and `+`, calls, subsets, and constants bind more tightly.
fn needs_parentheses(expr: &AnyRExpression) -> bool {
    match expr {
        AnyRExpression::RBinaryExpression(binary) => !binary.operator().is_ok_and(|operator| {
            matches!(
                operator.kind(),
                RSyntaxKind::EXPONENTIATE | RSyntaxKind::COLON
            )
        }),
        AnyRExpression::RUnaryExpression(unary) => !unary.operator().is_ok_and(|operator| {
            matches!(operator.kind(), RSyntaxKind::MINUS | RSyntaxKind::PLUS)
        }),
        AnyRExpression::RFunctionDefinition(_)
        | AnyRExpression::RIfStatement(_)
        | AnyRExpression::RForStatement(_)
        | AnyRExpression::RWhileStatement(_)
        | AnyRExpression::RRepeatStatement(_) => true,
        _ => false,
    }
}

/// Check whether `node` is an operand of a unary or binary operator, other
/// than the value of an assignment.
fn is_operand(node: &RSyntaxNode) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if RUnaryExpression::can_cast(parent.kind()) {
        return true;
    }
    RBinaryExpression::cast(parent).is_some_and(|binary| {
        !binary.operator().is_ok_and(|operator| {
            matches!(
                operator.kind(),
                RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL
            )
        })
    })
}
