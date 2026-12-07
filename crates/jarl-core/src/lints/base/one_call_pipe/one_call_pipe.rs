use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::node_contains_comments;
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Reports pipes whose expression contains only one function call. This applies
/// to the native pipe (`|>`) and the magrittr pipes `%>%` and `%!>%`. The tee
/// pipe (`%T>%`) and the assignment pipe (`%<>%`) are not reported.
///
/// This rule is disabled by default.
///
/// Calls anywhere in the piped expression count, including calls on the left
/// side. An expression on the left side without a call, such as `x + 1`, does
/// not add to the count; an expression containing a call, such as `f(x) + 1`,
/// does. Pipes whose right-hand call already has arguments, such as
/// `df |> select(x)`, are not reported.
///
/// ## Why is this bad?
///
/// A pipe with only one call is often clearer as a regular function call.
///
/// A safe automatic fix is available for `|>` and `%>%` when the right-hand
/// side is a call with no arguments and the pipe expression contains no
/// comments. Other magrittr pipe variants have different semantics and are
/// reported without a fix.
///
/// ## Example
///
/// ```r
/// x |> sum()
/// 1:3 %>% mean()
/// ```
///
/// Use instead:
///
/// ```r
/// sum(x)
/// mean(1:3)
/// ```
///
/// A pipe with multiple calls is not reported, for example:
///
/// ```r
/// rowSums(x) %>% mean()
/// ```
/// <!-- docs: end -->
pub fn one_call_pipe(ast: &RBinaryExpression) -> anyhow::Result<Option<Diagnostic>> {
    let RBinaryExpressionFields { left, operator, right } = ast.as_fields();
    let operator = operator?;
    let is_reported_pipe = operator.kind() == RSyntaxKind::PIPE
        || (operator.kind() == RSyntaxKind::SPECIAL
            && matches!(operator.text_trimmed(), "%>%" | "%!>%"));
    if !is_reported_pipe {
        return Ok(None);
    }
    let right = right?;
    // Report only a call with no arguments, such as `x |> sum()`.
    let AnyRExpression::RCall(call) = &right else {
        return Ok(None);
    };
    if !call.arguments()?.items().is_empty() {
        return Ok(None);
    }
    // The function itself must not hold another call, as in `f()()`.
    if contains_call_or_pipe(call.function()?.syntax()) {
        return Ok(None);
    }

    // In a chain such as `x |> f() |> g()`, the inner pipe is the left side of
    // the outer one. Check only the outer pipe, which has more than one step.
    if is_left_of_pipe(ast) {
        return Ok(None);
    }

    // The left side must hold no call and no earlier pipe step. Otherwise the
    // pipe already does more than one call, as in `f(x) |> g()`.
    let left = left?;
    if contains_call_or_pipe(left.syntax()) {
        return Ok(None);
    }

    let range = ast.syntax().text_trimmed_range();
    // Only fix `|>` and `%>%`.
    let fixable_pipe = operator.kind() == RSyntaxKind::PIPE
        || (operator.kind() == RSyntaxKind::SPECIAL && operator.text_trimmed() == "%>%");
    let replacement = pipe_replacement(ast, left, call, fixable_pipe)?;

    let fix = match &replacement {
        Some(replacement) => Fix::new(range, replacement.clone(), false),
        None => Fix::empty(),
    };
    let suggestion = Some(match replacement {
        Some(replacement) => format!("Replace with `{replacement}`."),
        None => "Use a regular function call instead.".to_string(),
    });
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::OneCallPipe,
            "Avoid using a pipe for an expression with only one function call.".to_string(),
            suggestion,
        ),
        range,
        fix,
    )))
}

fn pipe_replacement(
    ast: &RBinaryExpression,
    left: AnyRExpression,
    call: &RCall,
    fixable_pipe: bool,
) -> anyhow::Result<Option<String>> {
    // Don't suggest a fix that either changes special-pipe semantics or
    // discards comments from the expression.
    if !fixable_pipe || node_contains_comments(ast.syntax()) {
        return Ok(None);
    }

    let has_placeholder = call
        .syntax()
        .descendants()
        .filter_map(RIdentifier::cast)
        .any(|identifier| {
            identifier
                .name_token()
                .is_ok_and(|token| matches!(token.text_trimmed(), "." | "_"))
        });
    // Moving the left operand into the call would change how pipe placeholders
    // are interpreted, so leave these cases to the generic suggestion.
    if has_placeholder {
        return Ok(None);
    }

    let function_text = call.function()?.syntax().text_trimmed();
    let argument = argument_text(left)?;
    let replacement = format!("{function_text}({argument})");
    Ok(Some(replacement))
}

/// Returns the text of `left` for use as a call argument. Drops the outer
/// parentheses of `(x + 1)`, which aren't needed inside a call. Keeps them
/// for `(a = 1)`, which would otherwise become a named argument.
fn argument_text(left: AnyRExpression) -> anyhow::Result<String> {
    if let AnyRExpression::RParenthesizedExpression(parenthesized) = &left {
        let body = parenthesized.body()?;
        let is_equal_assignment = matches!(
            &body,
            AnyRExpression::RBinaryExpression(binary)
                if binary.operator().is_ok_and(|operator| operator.kind() == RSyntaxKind::EQUAL)
        );
        if !is_equal_assignment {
            return Ok(body.syntax().text_trimmed().to_string());
        }
    }
    Ok(left.syntax().text_trimmed().to_string())
}

/// Checks whether `node`, or any node inside it, is a call or a pipe.
fn contains_call_or_pipe(node: &RSyntaxNode) -> bool {
    node.descendants().any(|descendant| {
        RCall::can_cast(descendant.kind())
            || RBinaryExpression::cast(descendant).is_some_and(|binary| is_pipe(&binary))
    })
}

/// Checks whether `ast` is the left side of a pipe, possibly inside
/// parentheses, as `x |> f()` is in `(x |> f()) |> g()`.
fn is_left_of_pipe(ast: &RBinaryExpression) -> bool {
    let mut node = ast.syntax().clone();
    while let Some(parent) = node.parent() {
        if RParenthesizedExpression::can_cast(parent.kind()) {
            node = parent;
            continue;
        }
        return RBinaryExpression::cast(parent).is_some_and(|binary| {
            is_pipe(&binary) && binary.left().is_ok_and(|left| *left.syntax() == node)
        });
    }
    false
}

/// Checks whether `ast` uses the native pipe or a magrittr pipe.
fn is_pipe(ast: &RBinaryExpression) -> bool {
    ast.operator().is_ok_and(|operator| {
        operator.kind() == RSyntaxKind::PIPE
            || (operator.kind() == RSyntaxKind::SPECIAL
                && matches!(
                    operator.text_trimmed(),
                    "%>%" | "%!>%" | "%T>%" | "%<>%" | "%$%"
                ))
    })
}
