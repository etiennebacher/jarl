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

    // `{}` returns `NULL` too.
    let empty_braces = matches!(
        &default,
        AnyRExpression::RBracedStatements(braced) if braced.expressions().is_empty()
    );
    let default = single_expression(&default);
    let null_default = empty_braces || matches!(default, Some(AnyRExpression::RNullExpression(_)));
    let pattern = match (negated, null_default) {
        (false, false) => "if (is.null(x)) y else x",
        (true, false) => "if (!is.null(x)) x else y",
        (false, true) => "if (is.null(x)) NULL else x",
        (true, true) => "if (!is.null(x)) x else NULL",
    };
    let (msg, suggestion) = if null_default {
        (format!("`{pattern}` always returns `x`."), "x")
    } else {
        (
            format!("`{pattern}` can be written with `%||%`."),
            "x %||% y",
        )
    };
    let mut help = format!("Use `{suggestion}` instead.");

    // The `if` statement evaluates `x` twice, which matters for calls with
    // side effects. A default with several expressions can't be moved either.
    let fix_content = if value
        .syntax()
        .descendants()
        .any(|node| RCall::can_cast(node.kind()))
    {
        help.push_str(" There is no automatic fix because the `if` statement evaluates `x` twice.");
        None
    } else if null_default {
        // Keep parentheses around an assignment so the value is still printed.
        let wrap = assigned.is_some() || (needs_parentheses(&tested) && is_operand(ast.syntax()));
        Some(parenthesize_if(wrap, tested.to_trimmed_string()))
    } else {
        default.map(|default| {
            let default_text = parenthesize_if(
                needs_parentheses(&default),
                dedented_default(ast.syntax(), &default),
            );
            let fix = format!("{} %||% {default_text}", operand(&tested));
            // Add parentheses when the `if` statement is an operand of an
            // operator that binds at least as tightly as `%||%`: unary
            // operators, `^`, `:`, `%%` operators, and `|>`.
            let wrap = parent_operator(ast.syntax()).is_some_and(|(kind, unary)| {
                unary
                    || matches!(
                        kind,
                        RSyntaxKind::EXPONENTIATE
                            | RSyntaxKind::COLON
                            | RSyntaxKind::SPECIAL
                            | RSyntaxKind::PIPE
                    )
            });
            parenthesize_if(wrap, fix)
        })
    };

    let range = ast.syntax().text_trimmed_range();
    let skip_fix = fix_content.is_none() || node_contains_comments(ast.syntax());
    Ok(Some(Diagnostic::new(
        ViolationData::new(Rule::Coalesce, msg, Some(help)),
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

/// Return the text of `default` for the fix. A default on its own lines, as
/// in `if (is.null(x)) {\n  f(\n    y\n  )\n} else x`, is indented more than
/// the `if` statement, so remove this extra indentation from its lines.
fn dedented_default(if_statement: &RSyntaxNode, default: &AnyRExpression) -> String {
    let text = default.to_trimmed_string();
    if contains_multiline_string(default) {
        return text;
    }
    let (Some(default_prefix), Some(if_prefix)) =
        (line_prefix(default.syntax()), line_prefix(if_statement))
    else {
        return text;
    };

    // Only dedent a default that starts its line, and remove the indentation
    // it has in addition to the line of the `if` statement.
    let if_indentation = &if_prefix[..if_prefix.len() - if_prefix.trim_start().len()];
    let Some(extra) = default_prefix.strip_prefix(if_indentation) else {
        return text;
    };
    if extra.is_empty() || !extra.trim().is_empty() {
        return text;
    }

    let Some((first_line, other_lines)) = text.split_once('\n') else {
        return text;
    };
    let mut dedented = first_line.to_string();
    for line in other_lines.split('\n') {
        let line = match line.strip_prefix(extra) {
            Some(line) => line,
            None if line.trim().is_empty() => "",
            None => return text,
        };
        dedented.push('\n');
        dedented.push_str(line);
    }
    dedented
}

/// Return the text between the start of the line and `node`.
fn line_prefix(node: &RSyntaxNode) -> Option<String> {
    let source = node.ancestors().last()?.to_string();
    let start = usize::from(node.text_trimmed_range().start());
    let before = source.get(..start)?;
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Some(before[line_start..].to_string())
}

/// Check whether `expr` contains a string over several lines, whose content
/// would change if its lines were dedented.
fn contains_multiline_string(expr: &AnyRExpression) -> bool {
    expr.syntax()
        .descendants()
        .any(|node| RStringValue::can_cast(node.kind()) && node.text_trimmed().contains_char('\n'))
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

/// Return the operator that takes `node` as an operand, and whether it is a
/// unary operator.
fn parent_operator(node: &RSyntaxNode) -> Option<(RSyntaxKind, bool)> {
    let parent = node.parent()?;
    if let Some(unary) = RUnaryExpression::cast_ref(&parent) {
        return Some((unary.operator().ok()?.kind(), true));
    }
    Some((
        RBinaryExpression::cast(parent)?.operator().ok()?.kind(),
        false,
    ))
}

/// Check whether `node` is an operand of an operator, other than the value of
/// an assignment.
fn is_operand(node: &RSyntaxNode) -> bool {
    parent_operator(node).is_some_and(|(kind, _)| {
        !matches!(
            kind,
            RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL
        )
    })
}
