use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_nested_functions_content, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: 0.0.19
///
/// ## What it does
///
/// Checks for dangerous usage of `all.equal(...)`, for instance in `if()`
/// conditions or `while()` loops.
///
/// ## Why is this bad?
///
/// `all.equal()` returns `TRUE` in the absence of differences but returns a
/// character string (not `FALSE`) in the presence of differences. Usage of
/// `all.equal()` without wrapping it in `isTRUE()` are thus likely to generate
/// unexpected errors if the compared objects have differences. An alternative
/// is to use `identical()` to compare vector of strings or when exact equality
/// is expected.
///
/// This rule has automated fixes that are marked unsafe and therefore require
/// passing `--unsafe-fixes`. This is because automatically fixing those cases
/// can change the runtime behavior if some code relied on the behaviour of
/// `all.equal()` (likely by mistake).
///
/// ## Example
///
/// ```r
/// a <- 1
/// b <- 1
///
/// if (all.equal(a, b, tolerance = 1e-3)) message('equal')
/// if (all.equal(a, b)) message('equal')
/// !all.equal(a, b)
/// isFALSE(all.equal(a, b))
///
/// ```
///
/// Use instead:
/// ```r
/// a <- 1
/// b <- 1
///
/// if (isTRUE(all.equal(a, b, tolerance = 1e-3))) message('equal')
/// if (isTRUE(all.equal(a, b))) message('equal')
/// !isTRUE(all.equal(a, b))
/// !isTRUE(all.equal(a, b))
/// ```
///
/// ## References
///
/// See `?all.equal`
/// <!-- docs: end -->
pub fn all_equal(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    // 1) Check for isFALSE(all.equal(...))
    if let Some((inner_content, outer_syntax)) =
        get_nested_functions_content(ast, fn_name, "isFALSE", "all.equal")?
    {
        let range = outer_syntax.text_trimmed_range();
        return Ok(Some(Diagnostic::new(
            ViolationData::new(
                Rule::AllEqual,
                "`isFALSE(all.equal())` always returns `FALSE`".to_string(),
                Some("Use `!isTRUE()` to check for differences instead.".to_string()),
            ),
            range,
            Fix::new(
                range,
                format!("!isTRUE(all.equal({inner_content}))"),
                node_contains_comments(&outer_syntax),
            ),
        )));
    }

    // 2) Check for uses as a logical value: `if (all.equal())`, `!all.equal()`, etc.
    if fn_name != "all.equal" {
        return Ok(None);
    }
    let value = piped_value(ast.syntax());
    if !is_logical_operand(&value) {
        return Ok(None);
    }

    let msg = "If `all.equal()` is false, it will return a string and not `FALSE`.".to_string();
    // Replace only the value: a comment after `!` stays in place.
    let range = value.text_trimmed_range();
    let fix_content = format!("isTRUE({})", value.text_trimmed());

    let diagnostic = Diagnostic::new(
        ViolationData::new(
            Rule::AllEqual,
            msg,
            Some("Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.".to_string()),
        ),
        range,
        Fix::new(range, fix_content, node_contains_comments(&value)),
    );

    Ok(Some(diagnostic))
}

/// Return the expression whose value is the result of `call`: the call itself,
/// or the pipe that ends with it, as in `a |> all.equal(b)`.
fn piped_value(call: &RSyntaxNode) -> RSyntaxNode {
    call.parent()
        .and_then(RBinaryExpression::cast)
        .filter(|binary| {
            is_pipe(binary) && binary.right().is_ok_and(|right| right.syntax() == call)
        })
        .map_or_else(|| call.clone(), |binary| binary.into_syntax())
}

fn is_pipe(binary: &RBinaryExpression) -> bool {
    binary.operator().is_ok_and(|operator| {
        operator.kind() == RSyntaxKind::PIPE
            || (operator.kind() == RSyntaxKind::SPECIAL && operator.text_trimmed() == "%>%")
    })
}

/// Check whether `node`, possibly in parentheses, is used where R needs a
/// logical value and fails on a string: an `if` or `while` condition, or an
/// operand of `!`, `&&`, `||`, `&`, or `|`. `!!` is skipped because it is
/// usually rlang injection.
fn is_logical_operand(node: &RSyntaxNode) -> bool {
    let mut node = node.clone();
    while let Some(parent) = node.parent()
        && RParenthesizedExpression::can_cast(parent.kind())
    {
        node = parent;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    if let Some(statement) = RIfStatement::cast_ref(&parent) {
        return statement
            .condition()
            .is_ok_and(|condition| condition.syntax() == &node);
    }
    if let Some(statement) = RWhileStatement::cast_ref(&parent) {
        return statement
            .condition()
            .is_ok_and(|condition| condition.syntax() == &node);
    }
    if let Some(unary) = RUnaryExpression::cast_ref(&parent) {
        let is_bang = |unary: &RUnaryExpression| {
            unary
                .operator()
                .is_ok_and(|operator| operator.kind() == RSyntaxKind::BANG)
        };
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
