use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::StatementsExt;
use crate::utils::{get_function_name, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: 0.0.19
///
/// ## What it does
///
/// Checks for usage of `if (is.null(x)) y else x` or
/// `if (!is.null(x)) x else y` and recommends using `x %||% y` instead.
///
/// ## Why is this bad?
///
/// Using the coalesce operator `%||%` is more concise and readable than
/// an if-else statement checking for null.
///
/// This rule is only enabled if the project uses R >= 4.4.0, since `%||%` was
/// introduced in this version.
///
/// This rule contains some automatic fixes, but only for cases where the
/// branches are on a single line. For instance,
/// ```r,ignore
/// if (is.null(x)) {
///   y
/// } else {
///   x
/// }
/// ```
/// would be simplified to `x %||% y`, but
/// ```r,ignore
/// if (is.null(x)) {
///   y <- 1
///   y
/// } else {
///   x
/// }
/// ```
/// wouldn't.
///
/// ## Example
///
/// ```r
/// x <- 1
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
/// x <- 1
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
    let condition = ast.condition()?;
    let consequence = ast.consequence()?;
    let alternative = if let Some(else_clause) = ast.else_clause() {
        else_clause.alternative()?
    } else {
        return Ok(None);
    };

    let mut msg = "".to_string();
    let mut fix_content = "".to_string();
    let mut skip_fix = false;
    let mut help = "Use `x %||% y` instead.";

    // Check if consequence or alternative have multiple expressions
    let consequence_has_multiple = has_multiple_expressions(&consequence);
    let alternative_has_multiple = has_multiple_expressions(&alternative);

    // If either has multiple expressions, we'll report but not fix
    if consequence_has_multiple || alternative_has_multiple {
        skip_fix = true;
    }

    // Case 1:
    // if (is.null(x)) y else x  => x %||% y
    if let Some(condition) = condition.as_r_call() {
        let function = condition.function()?;
        let fn_name = get_function_name(function);
        if fn_name != "is.null" {
            return Ok(None);
        }

        let fn_body = condition
            .arguments()?
            .items()
            .into_iter()
            .filter_map(Result::ok)
            .filter_map(|x| x.value())
            .collect::<Vec<AnyRExpression>>();

        if fn_body.len() != 1 {
            return Ok(None);
        }

        let fn_body = fn_body.first().unwrap();
        // `%||%` evaluates `x` once instead of twice, which may change the
        // behavior of calls with side effects.
        if fn_body
            .syntax()
            .descendants()
            .any(|node| RCall::can_cast(node.kind()))
        {
            skip_fix = true;
            help = "Use `x %||% y` instead. Note that `%||%` evaluates `x` only once.";
        }
        let alternative = extract_single_expression(&alternative);
        let consequence = extract_single_expression(&consequence);

        let inside_null_same_as_alternative =
            fn_body.to_trimmed_string() == alternative.to_trimmed_string();

        if !inside_null_same_as_alternative {
            return Ok(None);
        }

        msg = "`if (is.null(x)) y else x` can be simplified.".to_string();

        if !skip_fix {
            fix_content = coalesce_fix(ast, fn_body, &consequence);
        }
    }

    // Case 2:
    // if (!is.null(x)) x else y  => x %||% y
    if let Some(condition) = condition.as_r_unary_expression() {
        let operator = condition.operator()?;
        if operator.text_trimmed() != "!" {
            return Ok(None);
        }

        let function = condition.argument()?;
        let call = unwrap_or_return_none!(function.as_r_call());
        let function = call.function()?;

        let fn_name = get_function_name(function);
        if fn_name != "is.null" {
            return Ok(None);
        }

        let fn_body = call
            .arguments()?
            .items()
            .into_iter()
            .filter_map(Result::ok)
            .filter_map(|x| x.value())
            .collect::<Vec<AnyRExpression>>();

        if fn_body.len() != 1 {
            return Ok(None);
        }

        let fn_body = fn_body.first().unwrap();
        // `%||%` evaluates `x` once instead of twice, which may change the
        // behavior of calls with side effects.
        if fn_body
            .syntax()
            .descendants()
            .any(|node| RCall::can_cast(node.kind()))
        {
            skip_fix = true;
            help = "Use `x %||% y` instead. Note that `%||%` evaluates `x` only once.";
        }
        let consequence = extract_single_expression(&consequence);
        let alternative = extract_single_expression(&alternative);

        let inside_null_same_as_consequence =
            fn_body.to_trimmed_string() == consequence.to_trimmed_string();

        if !inside_null_same_as_consequence {
            return Ok(None);
        }

        msg = "`if (!is.null(x)) x else y` can be simplified.".to_string();

        if !skip_fix {
            fix_content = coalesce_fix(ast, fn_body, &alternative);
        }
    }

    if msg.is_empty() {
        return Ok(None);
    }

    let range = ast.syntax().text_trimmed_range();
    let diagnostic = Diagnostic::new(
        ViolationData::new(Rule::Coalesce, msg, Some(help.to_string())),
        range,
        Fix::new(
            range,
            fix_content.clone(),
            node_contains_comments(ast.syntax()) || skip_fix,
        ),
    );

    Ok(Some(diagnostic))
}

// Check if an expression has multiple statements
fn has_multiple_expressions(input: &AnyRExpression) -> bool {
    if let Some(braced) = input.as_r_braced_statements() {
        let expressions = braced.expressions();
        expressions.len() > 1
    } else {
        false
    }
}

// Extract single expression from braced expressions, or return the expression as-is
fn extract_single_expression(input: &AnyRExpression) -> AnyRExpression {
    if let Some(braced) = input.as_r_braced_statements() {
        let expressions: Vec<_> = braced.expressions().into_iter().collect();
        if expressions.len() == 1 {
            // Single expression in braces, extract it
            if let Some(expr) = expressions.first() {
                return expr.clone();
            }
        }
    }

    input.clone()
}

/// Build `x %||% y`. `%||%` binds more tightly than most operators, so add
/// parentheses around operands such as `a + b`, and around the result when the
/// `if` statement is an operand of `-`, `^`, `:`, or another `%%` operator.
fn coalesce_fix(ast: &RIfStatement, value: &AnyRExpression, default: &AnyRExpression) -> String {
    let fix = format!("{} %||% {}", operand(value), operand(default));

    // Add parentheses when the `if` statement is an operand of an operator
    // that binds at least as tightly as `%||%`: unary operators, `^`, `:`,
    // `%%` operators, and `|>`.
    let parent = ast.syntax().parent();
    let is_unary_operand = parent
        .as_ref()
        .is_some_and(|parent| RUnaryExpression::can_cast(parent.kind()));
    let is_tight_binary_operand = parent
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
    if is_unary_operand || is_tight_binary_operand {
        format!("({fix})")
    } else {
        fix
    }
}

/// Return the text of `expr`, with parentheses if it can't be an operand of
/// `%||%` as is.
fn operand(expr: &AnyRExpression) -> String {
    let needs_parentheses = match expr {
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
    };
    if needs_parentheses {
        format!("({})", expr.to_trimmed_string())
    } else {
        expr.to_trimmed_string()
    }
}
