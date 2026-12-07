use crate::utils::{get_arg_by_name, get_arg_by_position};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};
use oak_core::syntax_ext::{AnyRSelectorExt, RIdentifierExt};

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
    /// A nonempty number that is not all zero but may not be positive, such
    /// as `-1` or `i:j`.
    NonZero,
    /// Another literal, such as `"a"`, `NA`, or `NULL`. Negating it fails or
    /// gives `NA` rather than silently selecting nothing.
    Other,
    /// Nothing is known.
    Unknown,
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

/// A `:` sequence is never empty. With constant ends, check every value it
/// contains: `0.5:1` contains only `0.5`, which truncates to zero.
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

/// One positive value is enough to remove an element. Otherwise, the least
/// informative value decides. `NULL` adds no value, and `c()` with only
/// `NULL` is `NULL`.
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

/// Recognize sequences that, if they yield any values, yield positive
/// integers.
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

/// Strip only the parentheses around the whole expression, so `((-idx))`
/// is checked as `-idx` while `-(idx)` keeps its parenthesized operand.
pub(super) fn unparenthesized(mut expression: AnyRExpression) -> anyhow::Result<AnyRExpression> {
    while let AnyRExpression::RParenthesizedExpression(paren) = expression {
        expression = paren.body()?;
    }
    Ok(expression)
}

/// A variable or a field of one, such as `idx`, `obj$idx`, or `obj@idx`.
pub(super) struct Reference {
    /// The reference as written, without parentheses or quotes.
    pub(super) text: String,
    /// The variable that holds the value. Writing any part of it may change
    /// the reference.
    pub(super) root: String,
}

pub(super) fn reference(expression: &AnyRExpression) -> Option<Reference> {
    match unparenthesized(expression.clone()).ok()? {
        AnyRExpression::RIdentifier(identifier) => {
            let name = identifier.name_text();
            Some(Reference { text: name.clone(), root: name })
        }
        AnyRExpression::RExtractExpression(extract) => {
            let object = reference(&extract.left().ok()?)?;
            let operator = extract.operator().ok()?;
            let field = extract.right().ok()?.identifier_text()?;
            Some(Reference {
                text: format!("{}{}{field}", object.text, operator.text_trimmed()),
                root: object.root,
            })
        }
        _ => None,
    }
}

/// Match one argument with the given reference, including named arguments
/// such as `length(x = idx)`.
pub(super) fn has_single_reference_argument(call: &RCall, text: &str) -> anyhow::Result<bool> {
    let arguments = call.arguments()?.items();
    if arguments.len() != 1 {
        return Ok(false);
    }
    let Some(argument) = get_arg_by_position(&arguments, 1).and_then(|arg| arg.value()) else {
        return Ok(false);
    };
    Ok(reference(&argument).is_some_and(|reference| reference.text == text))
}

/// Read the name and optional package of a plain or namespace-qualified call.
pub(super) fn call_name_and_package(
    call: &RCall,
) -> anyhow::Result<Option<(String, Option<String>)>> {
    Ok(match call.function()? {
        AnyRExpression::RIdentifier(identifier) => Some((identifier.name_text(), None)),
        AnyRExpression::RNamespaceExpression(namespace) => namespace
            .right()?
            .identifier_text()
            .zip(namespace.left()?.identifier_text())
            .map(|(name, package)| (name, Some(package))),
        _ => None,
    })
}

/// Accept an unqualified call or one explicitly qualified with the given package.
pub(super) fn is_call_to(call: &RCall, name: &str, package: &str) -> anyhow::Result<bool> {
    Ok(
        call_name_and_package(call)?.is_some_and(|(actual_name, actual_package)| {
            actual_name == name
                && actual_package
                    .as_deref()
                    .is_none_or(|actual| actual == package)
        }),
    )
}
