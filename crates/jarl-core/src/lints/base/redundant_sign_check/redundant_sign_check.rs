use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_function_name, is_function_from};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// Functions that return a size or a count.
const SIZE_FUNCTIONS: &[&str] = &[
    "length", "lengths", "nchar", "ncol", "NCOL", "nlevels", "nrow", "NROW",
];

/// Mathematical functions that never return a negative value.
const MATH_FUNCTIONS: &[&str] = &["abs", "exp", "sqrt"];

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for comparisons with zero whose result is already known because of the
/// function used, such as `length(x) >= 0` or `abs(x) < 0`.
///
/// The following comparisons are reported, including when zero is on the left-hand
/// side:
///
/// - `>= 0` and `< 0` with `abs()`, `exp()`, `length()`, `lengths()`, `nchar()`,
///   `ncol()`, `NCOL()`, `nlevels()`, `nrow()`, `NROW()`, and `sqrt()`, which never
///   return a negative value;
/// - `> 0` and `<= 0` with `exp()`, which only returns positive values.
///
/// ## Why is this bad?
///
/// These comparisons don't check anything. They are often a typo, for example
/// `length(x) >= 0` instead of `length(x) > 0`, meaning that the case where `x` is
/// empty is not handled.
///
/// This rule doesn't have an automatic fix because the intended comparison is
/// unknown.
///
/// Note that these comparisons can still return `NA` if `x` contains missing values.
/// Also, `exp(x)` is rounded to 0 when `x` is a very large negative number, such as
/// `exp(-1000)`. If you want to detect this case, use `exp(x) == 0`.
///
/// ## Example
///
/// ```r
/// if (length(x) >= 0) {
///   print("x is not empty")
/// }
///
/// stopifnot(exp(x) > 0)
/// ```
///
/// Use instead:
///
/// ```r
/// if (length(x) > 0) {
///   print("x is not empty")
/// }
/// ```
/// <!-- docs: end -->
pub fn redundant_sign_check(ast: &RBinaryExpression) -> anyhow::Result<Option<Diagnostic>> {
    let RBinaryExpressionFields { left, operator, right } = ast.as_fields();
    let left = left?;
    let operator = operator?.kind();
    let right = right?;

    // Read `0 <= length(x)` as `length(x) >= 0`.
    let (call, operator) = if is_zero(&right)? {
        (left, operator)
    } else if is_zero(&left)? {
        let flipped = match operator {
            RSyntaxKind::GREATER_THAN => RSyntaxKind::LESS_THAN,
            RSyntaxKind::GREATER_THAN_OR_EQUAL_TO => RSyntaxKind::LESS_THAN_OR_EQUAL_TO,
            RSyntaxKind::LESS_THAN => RSyntaxKind::GREATER_THAN,
            RSyntaxKind::LESS_THAN_OR_EQUAL_TO => RSyntaxKind::GREATER_THAN_OR_EQUAL_TO,
            _ => return Ok(None),
        };
        (right, flipped)
    } else {
        return Ok(None);
    };

    let AnyRExpression::RCall(call) = call else {
        return Ok(None);
    };
    let fn_name = get_function_name(call.function()?);
    let is_size = SIZE_FUNCTIONS.contains(&fn_name.as_str());
    if !is_size && !MATH_FUNCTIONS.contains(&fn_name.as_str()) {
        return Ok(None);
    }
    if !is_function_from(&call, &fn_name, "base")? || call.arguments()?.items().is_empty() {
        return Ok(None);
    }

    let (reason, impossible_result) = match operator {
        RSyntaxKind::GREATER_THAN_OR_EQUAL_TO => ("never returns a negative value", "FALSE"),
        RSyntaxKind::LESS_THAN => ("never returns a negative value", "TRUE"),
        RSyntaxKind::GREATER_THAN if fn_name == "exp" => ("only returns positive values", "FALSE"),
        RSyntaxKind::LESS_THAN_OR_EQUAL_TO if fn_name == "exp" => {
            ("only returns positive values", "TRUE")
        }
        _ => return Ok(None),
    };

    let help = if !is_size {
        "Remove this comparison or check the input instead.".to_string()
    } else if operator == RSyntaxKind::LESS_THAN {
        format!("Did you mean `{fn_name}(x) == 0`?")
    } else {
        format!("Did you mean `{fn_name}(x) > 0`?")
    };

    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::RedundantSignCheck,
            format!("`{fn_name}()` {reason}, so this comparison is never `{impossible_result}`."),
            Some(help),
        ),
        ast.syntax().text_trimmed_range(),
        Fix::empty(),
    )))
}

/// Check whether `expression` is a literal zero, such as `0`, `0L` or `0.0`.
fn is_zero(expression: &AnyRExpression) -> anyhow::Result<bool> {
    let token = match expression {
        AnyRExpression::AnyRValue(AnyRValue::RIntegerValue(value)) => value.value_token()?,
        AnyRExpression::AnyRValue(AnyRValue::RDoubleValue(value)) => value.value_token()?,
        _ => return Ok(false),
    };
    let number = token.text_trimmed().trim_end_matches('L').parse::<f64>();
    Ok(number.is_ok_and(|number| number == 0.0))
}
