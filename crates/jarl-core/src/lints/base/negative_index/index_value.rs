//! Classify what a negated expression contains. This covers literals, constant
//! arithmetic, `:` sequences and `c()` calls. It never evaluates variables.

use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

use super::syntax::{call_name_and_package, unparenthesized};
use crate::utils::{get_arg_by_name, get_arg_by_position};

/// What a negated expression is known to contain. R truncates subscripts
/// toward zero, so `-0.5` removes nothing, just like `-0`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IndexValue {
    /// Contains a value of at least one, so negating it removes an element.
    Positive,
    /// Every value truncates to zero, so negating it selects nothing.
    Zero,
    /// Has no values, so negating it selects nothing.
    Empty,
    /// A nonempty number or sequence that isn't known to be positive or zero,
    /// such as `-1` or `i:j`. We don't report `i:j`, although it can be `0:0`.
    NonZero,
    /// Another value that we don't report, such as:
    /// - `TRUE`, because negating it removes the first element;
    /// - `NA`, because negating it gives `NA`;
    /// - `"a"` or `NULL`, because negating them fails.
    Other,
    /// Nothing is known.
    Unknown,
}

/// What is known about a negated index where it is used.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IndexStatus {
    /// Not worth reporting: the index is known to be nonempty, or negating it
    /// fails or gives `NA` instead of silently selecting nothing. A length
    /// check only proves that the index is nonempty: it may still contain
    /// zero.
    Safe,
    /// The index is zero.
    Zero,
    /// The index is empty.
    Empty,
    /// Nothing is known.
    Unknown,
}

impl IndexValue {
    /// Return the status of an index with this value. Only zero and empty
    /// values silently select nothing, so the other known values are safe.
    pub(super) fn status(self) -> IndexStatus {
        match self {
            IndexValue::Zero => IndexStatus::Zero,
            IndexValue::Empty => IndexStatus::Empty,
            IndexValue::Unknown => IndexStatus::Unknown,
            IndexValue::Positive | IndexValue::NonZero | IndexValue::Other => IndexStatus::Safe,
        }
    }
}

/// Classify a negated expression without evaluating any variables.
pub(super) fn classify(expression: &AnyRExpression) -> anyhow::Result<IndexValue> {
    if let Some(value) = constant_value(expression) {
        return Ok(classify_number(value));
    }
    Ok(match unparenthesized(expression.clone())? {
        AnyRExpression::RFalseExpression(_) => IndexValue::Zero,
        AnyRExpression::AnyRValue(_)
        | AnyRExpression::RNaExpression(_)
        | AnyRExpression::RNullExpression(_)
        | AnyRExpression::RTrueExpression(_)
        | AnyRExpression::RInfExpression(_)
        | AnyRExpression::RNanExpression(_) => IndexValue::Other,
        AnyRExpression::RUnaryExpression(unary) => match unary.operator()?.kind() {
            RSyntaxKind::PLUS => classify(&unary.argument()?)?,
            // Negating a positive subscript gives a negative one.
            RSyntaxKind::MINUS => match classify(&unary.argument()?)? {
                IndexValue::Positive => IndexValue::NonZero,
                value => value,
            },
            _ => IndexValue::Unknown,
        },
        AnyRExpression::RBinaryExpression(binary)
            if binary.operator()?.kind() == RSyntaxKind::COLON =>
        {
            classify_sequence(&binary)?
        }
        AnyRExpression::RCall(call) => classify_call(&call)?,
        _ => IndexValue::Unknown,
    })
}

fn classify_number(value: f64) -> IndexValue {
    if value.is_nan() {
        IndexValue::Other
    } else if value >= 1.0 {
        IndexValue::Positive
    } else if value > -1.0 {
        IndexValue::Zero
    } else {
        IndexValue::NonZero
    }
}

/// Classify a `:` sequence, which is never empty. With constant ends, check
/// every value it contains. For example, `0.5:1` contains only `0.5`, which
/// truncates to zero.
fn classify_sequence(binary: &RBinaryExpression) -> anyhow::Result<IndexValue> {
    let start = constant_value(&binary.left()?);
    let end = constant_value(&binary.right()?);
    Ok(match (start, end) {
        (Some(start), Some(end)) if start.is_finite() && end.is_finite() => {
            let last = start + (end - start).signum() * (end - start).abs().floor();
            let (low, high) = (start.min(last), start.max(last));
            if high >= 1.0 {
                IndexValue::Positive
            } else if low > -1.0 {
                IndexValue::Zero
            } else {
                IndexValue::NonZero
            }
        }
        // The start is always included. An end of at least two means the
        // sequence reaches at least one, whatever the start.
        (Some(start), _) if start >= 1.0 => IndexValue::Positive,
        (_, Some(end)) if end >= 2.0 => IndexValue::Positive,
        _ => IndexValue::NonZero,
    })
}

fn classify_call(call: &RCall) -> anyhow::Result<IndexValue> {
    let Some((name, package)) = call_name_and_package(call)? else {
        return Ok(IndexValue::Unknown);
    };
    if !matches!(package.as_deref(), None | Some("base")) {
        return Ok(IndexValue::Unknown);
    }
    let arguments = call.arguments()?.items();
    match name.as_str() {
        // `integer()` and `integer(0)` are empty.
        "integer" | "numeric" | "double" | "logical" => {
            let is_empty = match get_arg_by_position(&arguments, 1).and_then(|arg| arg.value()) {
                Some(length) => arguments.len() == 1 && constant_value(&length) == Some(0.0),
                None => arguments.is_empty(),
            };
            Ok(if is_empty {
                IndexValue::Empty
            } else {
                IndexValue::Unknown
            })
        }
        "c" => classify_combination(&arguments),
        _ => Ok(IndexValue::Unknown),
    }
}

/// Classify a `c()` call. One positive value is enough to remove an element.
/// Otherwise, the least informative value decides. `NULL` adds no value, and
/// `c()` with only `NULL` is `NULL`.
fn classify_combination(arguments: &RArgumentList) -> anyhow::Result<IndexValue> {
    let options = ["recursive", "use.names"].map(|name| get_arg_by_name(arguments, name));
    let mut result = None;
    for argument in arguments.iter() {
        let argument = argument?;
        if options.contains(&Some(argument.clone())) {
            continue;
        }
        let Some(value) = argument.value() else {
            return Ok(IndexValue::Unknown);
        };
        if matches!(
            unparenthesized(value.clone())?,
            AnyRExpression::RNullExpression(_)
        ) {
            continue;
        }
        let value = match classify(&value)? {
            IndexValue::NonZero => IndexValue::Other,
            value => value,
        };
        result = Some(match (result, value) {
            (_, IndexValue::Positive) => return Ok(IndexValue::Positive),
            (None, value) => value,
            (Some(IndexValue::Unknown), _) | (_, IndexValue::Unknown) => IndexValue::Unknown,
            (Some(IndexValue::Other), _) | (_, IndexValue::Other) => IndexValue::Other,
            (Some(IndexValue::Zero), _) | (_, IndexValue::Zero) => IndexValue::Zero,
            (Some(previous), _) => previous,
        });
    }
    Ok(result.unwrap_or(IndexValue::Other))
}

/// Evaluate arithmetic on numeric literals, such as `2 * 3` or `-1L`.
pub(super) fn constant_value(expression: &AnyRExpression) -> Option<f64> {
    match expression {
        AnyRExpression::RParenthesizedExpression(paren) => constant_value(&paren.body().ok()?),
        AnyRExpression::AnyRValue(AnyRValue::RIntegerValue(_) | AnyRValue::RDoubleValue(_)) => {
            expression
                .to_trimmed_string()
                .trim_end_matches('L')
                .parse()
                .ok()
        }
        AnyRExpression::RUnaryExpression(unary) => {
            let value = constant_value(&unary.argument().ok()?)?;
            match unary.operator().ok()?.kind() {
                RSyntaxKind::MINUS => Some(-value),
                RSyntaxKind::PLUS => Some(value),
                _ => None,
            }
        }
        AnyRExpression::RBinaryExpression(binary) => {
            let left = constant_value(&binary.left().ok()?)?;
            let right = constant_value(&binary.right().ok()?)?;
            let operator = binary.operator().ok()?;
            match operator.kind() {
                RSyntaxKind::PLUS => Some(left + right),
                RSyntaxKind::MINUS => Some(left - right),
                RSyntaxKind::MULTIPLY => Some(left * right),
                RSyntaxKind::DIVIDE => Some(left / right),
                RSyntaxKind::EXPONENTIATE | RSyntaxKind::EXPONENTIATE2 => Some(left.powf(right)),
                RSyntaxKind::SPECIAL => match operator.text_trimmed() {
                    "%%" => Some(left - (left / right).floor() * right),
                    "%/%" => Some((left / right).floor()),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// Check whether `expression` is a sequence that contains only positive
/// integers, such as `seq_along(x)` or `1:10`. The sequence can also be empty.
pub(super) fn is_positive_index_sequence(expression: AnyRExpression) -> anyhow::Result<bool> {
    match unparenthesized(expression)? {
        AnyRExpression::RCall(call) => Ok(call_name_and_package(&call)?.is_some_and(
            |(name, package)| {
                matches!(package.as_deref(), None | Some("base"))
                    && matches!(name.as_str(), "seq_along" | "seq_len" | "which")
            },
        )),
        AnyRExpression::RBinaryExpression(binary)
            if binary.operator()?.kind() == RSyntaxKind::COLON =>
        {
            let positive_integer = |value: Option<f64>| {
                value.is_some_and(|value| value >= 1.0 && value.fract() == 0.0)
            };
            Ok(positive_integer(constant_value(&binary.left()?))
                && positive_integer(constant_value(&binary.right()?)))
        }
        _ => Ok(false),
    }
}
