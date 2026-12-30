use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{
    argument_name, get_named_args, get_nested_functions_content, get_unnamed_args,
    is_function_from, is_inside_definition_of, node_contains_comments,
};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: 0.0.8
///
/// ## What it does
///
/// Checks for usage of `any(is.na(x))`, `NA %in% x`, and `NA %notin% x`.
///
/// ## Why is this bad?
///
/// `anyNA(x)` is faster and uses less memory than `any(is.na(x))` and
/// `NA %in% x`. This is because `anyNA(x)` doesn't need to build a new
/// logical vector as long as `x`, and it stops at the first missing value.
///
/// Jarl doesn't fix `NA %in% x` and `NA %notin% x` because they can give a
/// different result from `anyNA(x)`. `%in%` compares `NA` to whole columns
/// when `x` is a data frame, and doesn't match `NaN`.
///
/// ## Example
///
/// ```r
/// x <- c(1:10000, NA)
/// y <- c(1:10000)
///
/// any(is.na(x))
/// any(is.na(x), is.na(y))
///
/// NA %in% x
/// NA %notin% x
/// ```
///
/// Use instead:
/// ```r
/// x <- c(1:10000, NA)
/// y <- c(1:10000)
///
/// anyNA(x)
/// anyNA(x) || anyNA(y)
///
/// anyNA(x)
/// !anyNA(x)
/// ```
///
/// ## References
///
/// See `?anyNA`
/// <!-- docs: end -->
///
/// Check `any(is.na(x))`, also in pipes, and `any(is.na(x), is.na(y))`.
pub fn any_is_na(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "any" {
        return Ok(None);
    }
    if is_inside_definition_of(ast.syntax(), "anyNA") {
        return Ok(None);
    }

    // `any()` is a primitive, so only an exact `na.rm` is an argument. Other
    // named arguments are values in `...`, as in `any(is.na(x), y = TRUE)`.
    let arguments = ast.arguments()?.items();
    if get_named_args(&arguments)
        .iter()
        .any(|argument| argument_name(argument).as_deref() != Some("na.rm"))
    {
        return Ok(None);
    }

    // `any(is.na(x))` => `anyNA(x)`
    if let Some((inner_content, outer_syntax)) =
        get_nested_functions_content(ast, fn_name, "any", "base", "is.na", "base")?
    {
        let range = outer_syntax.text_trimmed_range();
        return Ok(Some(Diagnostic::new(
            ViolationData::new(
                Rule::AnyIsNa,
                "`any(is.na(x))` is inefficient.".to_string(),
                Some("Use `anyNA(x)` instead.".to_string()),
            ),
            range,
            Fix::new(
                range,
                format!("anyNA({inner_content})"),
                node_contains_comments(&outer_syntax),
            ),
        )));
    }

    // `any(is.na(x), is.na(y))` => `anyNA(x) || anyNA(y)`
    let contents = unwrap_or_return_none!(get_multiple_is_na_content(ast)?);
    let mut fix = contents
        .iter()
        .map(|content| format!("anyNA({content})"))
        .collect::<Vec<_>>()
        .join(" || ");

    // `||` binds more loosely than all operators except assignments, so the
    // fix needs parentheses as an operand of another operator, or before `[`,
    // `[[`, `$` and `@`:
    // - `!any(is.na(x), is.na(y))` => `!(anyNA(x) || anyNA(y))`
    // - `any(is.na(x), is.na(y))[1]` => `(anyNA(x) || anyNA(y))[1]`
    let needs_parentheses = ast.syntax().parent().is_some_and(|parent| {
        RUnaryExpression::can_cast(parent.kind())
            || RSubset::can_cast(parent.kind())
            || RSubset2::can_cast(parent.kind())
            || RExtractExpression::can_cast(parent.kind())
            || RBinaryExpression::cast(parent).is_some_and(|binary| {
                !binary.operator().is_ok_and(|operator| {
                    matches!(
                        operator.kind(),
                        RSyntaxKind::ASSIGN
                            | RSyntaxKind::SUPER_ASSIGN
                            | RSyntaxKind::ASSIGN_RIGHT
                            | RSyntaxKind::SUPER_ASSIGN_RIGHT
                            | RSyntaxKind::EQUAL
                    )
                })
            })
    });
    if needs_parentheses {
        fix = format!("({fix})");
    }

    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::AnyIsNa,
            "`any(is.na(x), is.na(y))` is inefficient.".to_string(),
            Some("Use `anyNA(x) || anyNA(y)` instead.".to_string()),
        ),
        range,
        Fix::new(range, fix, node_contains_comments(ast.syntax())),
    )))
}

/// Return the argument of each `is.na()` call in `any(is.na(x), is.na(y))`, or
/// `None` if `any()` has other unnamed arguments.
fn get_multiple_is_na_content(ast: &RCall) -> anyhow::Result<Option<Vec<String>>> {
    // On the right side of a pipe, the left side is the first argument of
    // `any()`, as in `x |> any(is.na(y), is.na(z))`.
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
    // At least two `is.na()` calls are needed to use `||` in the fix.
    if unnamed_args.len() < 2 {
        return Ok(None);
    }

    let mut contents = Vec::with_capacity(unnamed_args.len());
    for argument in unnamed_args {
        let value = unwrap_or_return_none!(argument.value());
        let inner_call = unwrap_or_return_none!(value.as_r_call());
        if !is_function_from(inner_call, "is.na", "base")? {
            return Ok(None);
        }

        // `is.na()` takes a single argument `x`.
        let mut inner_arguments = inner_call.arguments()?.items().iter();
        let (Some(Ok(inner_argument)), None) = (inner_arguments.next(), inner_arguments.next())
        else {
            return Ok(None);
        };
        if !matches!(argument_name(&inner_argument).as_deref(), None | Some("x")) {
            return Ok(None);
        }
        let inner_value = unwrap_or_return_none!(inner_argument.value());
        contents.push(inner_value.to_trimmed_string());
    }

    Ok(Some(contents))
}

/// Check `NA %in% x` and `NA %notin% x`.
pub fn any_is_na_2(ast: &RBinaryExpression) -> anyhow::Result<Option<Diagnostic>> {
    let RBinaryExpressionFields { left, operator, right } = ast.as_fields();

    let left = left?;
    let operator = operator?;
    let right = right?;

    let operator_is_in =
        operator.kind() == RSyntaxKind::SPECIAL && operator.text_trimmed() == "%in%";
    let operator_is_notin =
        operator.kind() == RSyntaxKind::SPECIAL && operator.text_trimmed() == "%notin%";

    if !operator_is_in && !operator_is_notin {
        return Ok(None);
    };

    let left_is_na = left.as_r_na_expression().is_some();
    let right_is_na = right.as_r_na_expression().is_some();

    // `x %in% NA` is not equivalent to anyNA(x)
    // `x %notin% NA` is not equivalent to !anyNA(x)
    if (operator_is_in || operator_is_notin) && right_is_na {
        return Ok(None);
    }

    // If NA is quoted in text, then quotation marks are escaped and this
    // is false.
    if (left_is_na && right_is_na) || (!left_is_na && !right_is_na) {
        return Ok(None);
    }
    let range = ast.syntax().text_trimmed_range();

    let (body, suggestion) = if operator_is_notin {
        ("`NA %notin% x` is inefficient.", "Use `!anyNA(x)` instead.")
    } else {
        ("`NA %in% x` is inefficient.", "Use `anyNA(x)` instead.")
    };

    // No fix: `NA %in% x` and `anyNA(x)` differ when `x` is a data frame or
    // contains `NaN` but no `NA`.
    let diagnostic = Diagnostic::new(
        ViolationData::new(
            Rule::AnyIsNa,
            body.to_string(),
            Some(suggestion.to_string()),
        ),
        range,
        Fix::empty(),
    );

    Ok(Some(diagnostic))
}
