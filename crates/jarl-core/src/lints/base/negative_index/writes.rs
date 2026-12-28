//! Which variable an expression writes.

use air_r_syntax::*;
use biome_rowan::AstNode;
use oak_core::syntax_ext::RIdentifierExt;

use super::syntax::unparenthesized;
use crate::utils::{get_arg, get_arg_by_position, is_function_from};

/// Return the variable that `node` writes, if `node` is an assignment, an
/// `assign()` call with a literal name, or a `for` loop. A `for` loop assigns
/// its index variable on each iteration.
pub(super) fn written_name(node: &RSyntaxNode) -> Option<String> {
    if let Some(for_statement) = RForStatement::cast_ref(node) {
        return match for_statement.variable().ok()? {
            AnyRForVariable::RIdentifier(identifier) => Some(identifier.name_text()),
            _ => None,
        };
    }
    if let Some(call) = RCall::cast_ref(node) {
        if !is_function_from(&call, "assign", "base").ok()? {
            return None;
        }
        let name = get_arg(&call, &["x", "value"], "x")?.value()?;
        return match name {
            AnyRExpression::AnyRValue(AnyRValue::RStringValue(string)) => {
                Some(string.inner_string_text().ok()?.to_string())
            }
            _ => None,
        };
    }
    let binary = RBinaryExpression::cast_ref(node)?;
    let operator = binary.operator().ok()?;
    let target = match operator.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL => {
            binary.left().ok()?
        }
        RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => binary.right().ok()?,
        // magrittr's assignment pipe writes its result back to the left side.
        RSyntaxKind::SPECIAL if operator.text_trimmed() == "%<>%" => binary.left().ok()?,
        _ => return None,
    };
    modified_name(target).ok().flatten()
}

/// Return the target and the value of a direct local assignment, such as
/// `idx <- f()` or `f() -> idx`.
pub(super) fn local_assignment(
    expression: &AnyRExpression,
) -> anyhow::Result<Option<(AnyRExpression, AnyRExpression)>> {
    let AnyRExpression::RBinaryExpression(binary) = unparenthesized(expression.clone())? else {
        return Ok(None);
    };
    Ok(match binary.operator()?.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::EQUAL => Some((binary.left()?, binary.right()?)),
        RSyntaxKind::ASSIGN_RIGHT => Some((binary.right()?, binary.left()?)),
        _ => None,
    })
}

/// Return the name of the variable that an assignment to `expression` modifies.
/// For example, return `x` for `x[i]`, `x$a` and `names(x)`. These assignments
/// can also change the length of `x`.
fn modified_name(expression: AnyRExpression) -> anyhow::Result<Option<String>> {
    let object = match unparenthesized(expression)? {
        AnyRExpression::RIdentifier(identifier) => return Ok(Some(identifier.name_text())),
        AnyRExpression::RSubset(subset) => subset.function()?,
        AnyRExpression::RSubset2(subset) => subset.function()?,
        AnyRExpression::RExtractExpression(extract) => extract.left()?,
        AnyRExpression::RCall(call) => {
            let Some(object) =
                get_arg_by_position(&call.arguments()?.items(), 1).and_then(|arg| arg.value())
            else {
                return Ok(None);
            };
            object
        }
        _ => return Ok(None),
    };
    modified_name(object)
}
