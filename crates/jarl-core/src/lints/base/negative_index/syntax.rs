//! Syntax helpers shared by the `negative_index` modules.

use air_r_syntax::*;
use biome_rowan::AstSeparatedList;
use oak_core::syntax_ext::{AnyRSelectorExt, RIdentifierExt};

use crate::utils::{StatementsExt, get_arg_by_position};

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
    Ok(only_argument(call)?
        .and_then(|argument| reference(&argument))
        .is_some_and(|reference| reference.text == text))
}

/// Return the value of the only argument of `call`. Return `None` if `call`
/// has no argument or several.
pub(super) fn only_argument(call: &RCall) -> anyhow::Result<Option<AnyRExpression>> {
    let arguments = call.arguments()?.items();
    if arguments.len() != 1 {
        return Ok(None);
    }
    Ok(get_arg_by_position(&arguments, 1).and_then(|arg| arg.value()))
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

/// Require an unconditional exit from this branch. Inspect only statements
/// that run here: a nested function, a loop, or an arbitrary call may contain
/// an exit without preventing the next statement from running.
pub(super) fn always_exits(expression: AnyRExpression) -> anyhow::Result<bool> {
    match unparenthesized(expression)? {
        AnyRExpression::RBreakExpression(_) | AnyRExpression::RNextExpression(_) => Ok(true),
        AnyRExpression::RCall(call) => is_exit_call(&call),
        AnyRExpression::RBracedStatements(braced) => {
            for expression in braced.expressions() {
                if always_exits(expression)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        AnyRExpression::RIfStatement(statement) => match statement.else_clause() {
            Some(else_clause) => Ok(always_exits(statement.consequence()?)?
                && always_exits(else_clause.alternative()?)?),
            None => Ok(false),
        },
        _ => Ok(false),
    }
}

fn is_exit_call(call: &RCall) -> anyhow::Result<bool> {
    let Some((name, package)) = call_name_and_package(call)? else {
        return Ok(false);
    };
    let expected_package = match name.as_str() {
        "return" | "stop" | ".Defunct" | "q" | "quit" => "base",
        "abort" => "rlang",
        "cli_abort" => "cli",
        "skip" => "testthat",
        _ => return Ok(false),
    };
    Ok(package
        .as_deref()
        .is_none_or(|actual| actual == expected_package))
}
