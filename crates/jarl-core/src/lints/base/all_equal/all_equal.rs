use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_function_name, get_function_namespace_prefix, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: 0.0.19
///
/// ## What it does
///
/// Checks for `all.equal()` results used as logical values, such as in `if`
/// and `while` conditions, and in operands of `!`, `&&`, `||`, `&`, and `|`.
/// It also reports `isFALSE(all.equal())`.
///
/// ## Why is this bad?
///
/// `all.equal()` returns `TRUE` when the objects are equal, but returns a
/// character string describing the differences when they are different, not
/// `FALSE`:
///
/// ```r
/// all.equal(1, 2)
/// #> [1] "Mean relative difference: 1"
/// ```
///
/// Using this result as a logical value fails when the objects differ, as in
/// `if (all.equal(a, b))` or `!all.equal(a, b)`. `isFALSE(all.equal(a, b))`
/// doesn't fail, but it is always `FALSE`, so it never detects differences.
///
/// `stopifnot(all.equal(a, b))` is not reported, because `stopifnot()` handles
/// the result of `all.equal()` and shows the differences.
///
/// This rule has unsafe automatic fixes. This is because the fixes may change
/// the behavior of code that failed or was always `FALSE`.
///
/// ## Example
///
/// ```r
/// a <- 1
/// b <- 1.1
///
/// if (all.equal(a, b)) message("equal")
/// if (!all.equal(a, b)) message("different")
/// if (isFALSE(all.equal(a, b))) message("different")
/// ```
///
/// Use instead:
///
/// ```r
/// a <- 1
/// b <- 1.1
///
/// if (isTRUE(all.equal(a, b))) message("equal")
/// if (!isTRUE(all.equal(a, b))) message("different")
/// ```
///
/// ## References
///
/// See `?all.equal`
/// <!-- docs: end -->
pub fn all_equal(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "all.equal" || !is_base_function(ast, "all.equal")? {
        return Ok(None);
    }

    // The value is the call itself, or the pipe that ends with it, as in
    // `a |> all.equal(b)`.
    let call = ast.syntax();
    let value = call
        .parent()
        .and_then(RBinaryExpression::cast)
        .filter(|binary| {
            is_pipe(binary) && binary.right().is_ok_and(|right| right.syntax() == call)
        })
        .map_or_else(|| call.clone(), |binary| binary.into_syntax());

    // Skip the parentheses around the value, as in `if ((all.equal(a, b)))`.
    let mut outer = value.clone();
    while let Some(parent) = outer.parent()
        && RParenthesizedExpression::can_cast(parent.kind())
    {
        outer = parent;
    }

    let (replaced, message, help, fix_content) = if let Some(is_false) = is_false_call(&outer)? {
        let negation = format!("!isTRUE({})", value.text_trimmed());
        let fix_content = if needs_parentheses(&is_false) {
            format!("({negation})")
        } else {
            negation
        };
        (
            is_false,
            "`isFALSE(all.equal())` is always `FALSE`.",
            "Use `!isTRUE(all.equal())` to check for differences.",
            fix_content,
        )
    } else if is_logical_operand(&outer) {
        // Replace only the value: a comment after `!` stays in place.
        let fix_content = format!("isTRUE({})", value.text_trimmed());
        (
            value,
            "When the objects differ, `all.equal()` will return a string, not `FALSE`.",
            "Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.",
            fix_content,
        )
    } else {
        return Ok(None);
    };

    let range = replaced.text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(Rule::AllEqual, message.to_string(), Some(help.to_string())),
        range,
        Fix::new(range, fix_content, node_contains_comments(&replaced)),
    )))
}

/// Accept an unqualified call to `name` or one qualified with `base::`.
fn is_base_function(call: &RCall, name: &str) -> anyhow::Result<bool> {
    let function = call.function()?;
    Ok(get_function_name(function.clone()) == name
        && get_function_namespace_prefix(function).is_none_or(|prefix| prefix == "base::"))
}

/// Return the `isFALSE()` call that takes `node`, the value with its
/// parentheses, as its only argument, directly or through a pipe. For a pipe,
/// return the whole pipe.
fn is_false_call(node: &RSyntaxNode) -> anyhow::Result<Option<RSyntaxNode>> {
    let Some(parent) = node.parent() else {
        return Ok(None);
    };

    // Check for a direct call: `isFALSE(all.equal())`.
    if RArgument::can_cast(parent.kind()) {
        let Some(call) = parent.ancestors().find_map(RCall::cast) else {
            return Ok(None);
        };
        let is_only_argument = call.arguments()?.items().len() == 1;
        return Ok(
            (is_only_argument && is_base_function(&call, "isFALSE")?).then(|| call.into_syntax())
        );
    }

    // Check for a pipe: `all.equal() |> isFALSE()`.
    let Some(binary) = RBinaryExpression::cast(parent) else {
        return Ok(None);
    };
    if !is_pipe(&binary) || binary.left()?.syntax() != node {
        return Ok(None);
    }
    let AnyRExpression::RCall(call) = binary.right()? else {
        return Ok(None);
    };
    let has_no_arguments = call.arguments()?.items().is_empty();
    Ok((has_no_arguments && is_base_function(&call, "isFALSE")?).then(|| binary.into_syntax()))
}

/// `!` binds more loosely than most operators: replacing `isFALSE(x) |> f()`
/// with `!isTRUE(x) |> f()` would negate `f()`, and `a + isFALSE(x) + b` with
/// `a + !isTRUE(x) + b` would negate `isTRUE(x) + b`. Keep parentheses when
/// the replaced code is an operand of such an operator.
fn needs_parentheses(node: &RSyntaxNode) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if let Some(binary) = RBinaryExpression::cast_ref(&parent) {
        return !binary.operator().is_ok_and(|operator| {
            matches!(
                operator.kind(),
                RSyntaxKind::AND
                    | RSyntaxKind::AND2
                    | RSyntaxKind::OR
                    | RSyntaxKind::OR2
                    | RSyntaxKind::ASSIGN
                    | RSyntaxKind::SUPER_ASSIGN
                    | RSyntaxKind::ASSIGN_RIGHT
                    | RSyntaxKind::SUPER_ASSIGN_RIGHT
                    | RSyntaxKind::EQUAL
            )
        });
    }
    matches!(
        parent.kind(),
        RSyntaxKind::R_CALL
            | RSyntaxKind::R_SUBSET
            | RSyntaxKind::R_SUBSET2
            | RSyntaxKind::R_EXTRACT_EXPRESSION
    )
}

/// Check whether `binary` is a pipe operator, either `|>` or `%>%`.
fn is_pipe(binary: &RBinaryExpression) -> bool {
    binary.operator().is_ok_and(|operator| {
        operator.kind() == RSyntaxKind::PIPE
            || (operator.kind() == RSyntaxKind::SPECIAL && operator.text_trimmed() == "%>%")
    })
}

/// Check whether `node` is used where R needs a logical value and fails on a
/// string: an `if` or `while` condition, or an operand of `!`, `&&`, `||`,
/// `&`, or `|`.
fn is_logical_operand(node: &RSyntaxNode) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if let Some(statement) = RIfStatement::cast_ref(&parent) {
        return statement
            .condition()
            .is_ok_and(|condition| condition.syntax() == node);
    }
    if let Some(statement) = RWhileStatement::cast_ref(&parent) {
        return statement
            .condition()
            .is_ok_and(|condition| condition.syntax() == node);
    }
    if let Some(unary) = RUnaryExpression::cast_ref(&parent) {
        let is_bang = |unary: &RUnaryExpression| {
            unary
                .operator()
                .is_ok_and(|operator| operator.kind() == RSyntaxKind::BANG)
        };

        // `!!` is skipped because it is usually rlang injection.
        let is_bang_bang = parent
            .parent()
            .and_then(RUnaryExpression::cast)
            .is_some_and(|outer| is_bang(&outer));
        return is_bang(&unary) && !is_bang_bang;
    }
    RBinaryExpression::cast_ref(&parent).is_some_and(|binary| {
        binary.operator().is_ok_and(|operator| {
            matches!(
                operator.kind(),
                RSyntaxKind::AND | RSyntaxKind::AND2 | RSyntaxKind::OR | RSyntaxKind::OR2
            )
        })
    })
}
