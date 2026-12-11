use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::StatementsExt;
use crate::utils::{get_function_name, get_function_namespace_prefix, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList, Direction};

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
/// and clearer than the `if` statement and doesn't repeat `x`.
///
/// This rule is only enabled if the project uses R >= 4.4.0, since `%||%` was
/// introduced in this version.
///
/// This rule has automatic fixes, except in two cases:
///
/// - The default value has several expressions, as in
///   `if (is.null(x)) { y <- 1; y } else x`.
/// - `x` contains a function call, as in `if (is.null(f())) y else f()`.
///   The `if` statement calls `f()` twice but `%||%` calls it once, which may
///   change the behavior of calls with side effects.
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

    // Only report simple `if`-`else` statements. Replacing part of an
    // `if`-`else if` chain with `%||%` makes it harder to read.
    if is_else_branch(ast.syntax())
        || matches!(
            single_expression(&default),
            Some(AnyRExpression::RIfStatement(_))
        )
    {
        return Ok(None);
    }

    let Some(mut value) = single_expression(&value) else {
        return Ok(None);
    };
    // Skip parentheses around the value, as in `if (is.null(x)) y else (x)`.
    while let AnyRExpression::RParenthesizedExpression(parenthesized) = &value {
        value = parenthesized.body()?;
    }

    // In `if (is.null(s <- f())) y else s`, the value branch returns `s`.
    let assigned = match &tested {
        AnyRExpression::RBinaryExpression(binary) => match binary.operator()?.kind() {
            RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN => Some(binary.left()?),
            RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => Some(binary.right()?),
            _ => None,
        },
        _ => None,
    };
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

    // Build the message and help.
    let pattern = match (negated, null_default) {
        (false, false) => "if (is.null(x)) y else x",
        (true, false) => "if (!is.null(x)) x else y",
        (false, true) => "if (is.null(x)) NULL else x",
        (true, true) => "if (!is.null(x)) x else NULL",
    };
    let (msg, mut help) = if null_default {
        (
            format!("`{pattern}` always returns `x`."),
            "Use `x` instead.".to_string(),
        )
    } else {
        (
            format!("`{pattern}` can be simplified with `%||%`."),
            "Use `x %||% y` instead.".to_string(),
        )
    };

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
        // `x %||% NULL` is `x`, so the `if` statement is replaced with `x`.
        // `x` needs parentheses in two cases.
        let text = tested.to_trimmed_string();

        // 1. `x` is an assignment. Without parentheses, the value wouldn't be
        //    printed at the top level anymore:
        //    `if (is.null(s <- f())) NULL else s` => `(s <- f())`
        let is_assignment = assigned.is_some();

        // 2. `x` contains an operator and the `if` statement is an operand of
        //    another operator, which could apply to only part of `x`. This
        //    doesn't depend on `%||%`, so even `a:b`, which binds more tightly
        //    than `%||%`, needs parentheses:
        //    `z - if (is.null(a + b)) NULL else a + b` => `z - (a + b)`
        //    `-if (is.null(a:b)) NULL else a:b` => `-(a:b)`
        //    The value of an assignment doesn't need parentheses:
        //    `z <- if (is.null(a + b)) NULL else a + b` => `z <- a + b`
        let has_operator = needs_parentheses(&tested)
            || matches!(
                tested,
                AnyRExpression::RBinaryExpression(_) | AnyRExpression::RUnaryExpression(_)
            );
        let is_split_by_operator = has_operator
            && parent_operator(ast.syntax()).is_some_and(|(kind, _)| {
                !matches!(
                    kind,
                    RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL
                )
            });

        if is_assignment || is_split_by_operator {
            Some(format!("({text})"))
        } else {
            Some(text)
        }
    } else {
        // The `if` statement is replaced with `x %||% y`.
        default.map(|default| {
            // 1. `x` and `y` need parentheses if they bind more loosely than
            //    `%||%`, otherwise `%||%` would take only part of them.
            let mut x_text = tested.to_trimmed_string();
            if needs_parentheses(&tested) {
                x_text = format!("({x_text})");
            }
            let mut y_text = default_on_one_line(&default);
            if needs_parentheses(&default) {
                y_text = format!("({y_text})");
            }
            let fix = format!("{x_text} %||% {y_text}");

            // 2. The whole `x %||% y` needs parentheses if the `if` statement
            //    is an operand of an operator that binds at least as tightly
            //    as `%||%`:
            //    `-if (is.null(x)) y else x` => `-(x %||% y)`
            //    `a ^ if (is.null(x)) y else x` => `a ^ (x %||% y)`
            let is_split_by_operator =
                parent_operator(ast.syntax()).is_some_and(|(kind, unary)| {
                    unary
                        || matches!(
                            kind,
                            RSyntaxKind::EXPONENTIATE
                                | RSyntaxKind::COLON
                                | RSyntaxKind::SPECIAL
                                | RSyntaxKind::PIPE
                        )
                });

            if is_split_by_operator {
                format!("({fix})")
            } else {
                fix
            }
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
    // Skip parentheses and at most one `!`, as in `(!(is.null(x)))`.
    let mut condition = condition.clone();
    let mut negated = false;
    loop {
        match condition {
            AnyRExpression::RParenthesizedExpression(parenthesized) => {
                condition = parenthesized.body()?;
            }
            AnyRExpression::RUnaryExpression(unary)
                if !negated && unary.operator()?.kind() == RSyntaxKind::BANG =>
            {
                condition = unary.argument()?;
                negated = true;
            }
            _ => break,
        }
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

    // `is.null()` takes exactly one argument, `x`.
    let arguments = call.arguments()?.items();
    if arguments.len() != 1 {
        return Ok(None);
    }
    let argument = unwrap_or_return_none!(arguments.first().and_then(Result::ok));
    let x = unwrap_or_return_none!(argument.value());
    Ok(Some((x, negated)))
}

/// Return the expression of a branch: the branch itself, or the only
/// expression in braces. Return `None` for braces with several expressions,
/// e.g. `{ y <- 1; y }`.
fn single_expression(branch: &AnyRExpression) -> Option<AnyRExpression> {
    let AnyRExpression::RBracedStatements(braced) = branch else {
        return Some(branch.clone());
    };
    match braced.expressions().as_slice() {
        [expression] => Some(expression.clone()),
        _ => None,
    }
}

/// Check whether `node` is the `else` branch of another `if` statement, or the
/// only expression in braces of this branch, as in `else { if (...) ... }`.
fn is_else_branch(node: &RSyntaxNode) -> bool {
    // In braces, the `if` statement is in an expression statement, in a
    // statement list.
    let mut node = node.clone();
    if let Some(braced) = node
        .parent()
        .filter(|statement| statement.kind() == RSyntaxKind::R_EXPRESSION_STATEMENT)
        .and_then(|statement| statement.grand_parent())
        .and_then(RBracedStatements::cast)
        .filter(|braced| braced.expressions().len() == 1)
    {
        node = braced.into_syntax();
    }
    node.parent()
        .is_some_and(|parent| RElseClause::can_cast(parent.kind()))
}

/// Return the text of `default` on one line, so that it reads well after
/// `x %||% `: `foo(\n    y\n  )` becomes `foo(y)`.
///
/// Line breaks inside one expression don't matter in R, except in braces,
/// and in strings and backtick-quoted names. Keep the text as is in these cases.
fn default_on_one_line(default: &AnyRExpression) -> String {
    let text = default.to_trimmed_string();
    let has_braces = default
        .syntax()
        .descendants()
        .any(|node| RBracedStatements::can_cast(node.kind()));
    let has_multiline_token = default
        .syntax()
        .descendants_tokens(Direction::Next)
        .any(|token| token.text_trimmed().contains('\n'));
    if has_braces || has_multiline_token {
        return text;
    }

    // Join the lines with a space, except after an opening bracket and before
    // a closing bracket or a comma.
    let mut one_line = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if !one_line.is_empty()
            && !one_line.ends_with(['(', '['])
            && !line.starts_with([')', ']', ','])
        {
            one_line.push(' ');
        }
        one_line.push_str(line);
    }
    one_line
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
