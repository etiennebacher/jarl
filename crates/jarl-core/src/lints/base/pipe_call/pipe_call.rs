use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::node_contains_comments;
use air_r_syntax::*;
use biome_rowan::AstNode;
use oak_core::syntax_ext::RIdentifierExt;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for magrittr pipes (`%>%`, `%!>%`, `%T>%` and `%<>%`) whose
/// right-hand side is a function rather than a call:
///
/// - a bare name, such as `x %>% sum`;
/// - a function from a package, such as `x %>% base::sum`;
/// - a function extracted from an object with `$` or `@`, such as
///   `x %>% fns$sum` or `x %>% obj@fun`.
///
/// ## Why is this bad?
///
/// magrittr only turns a bare name into a call. Any other expression gets the
/// left-hand side as its first argument, so `x %>% base::sum` runs
/// `` `::`(x, base, sum) `` and fails. Writing a call works in every case,
/// makes each step of the pipe easier to read, and matches the native pipe
/// `|>`, which requires a call.
///
/// The automatic fix adds `()`.
///
/// ## Example
///
/// ```r
/// x %>% sum
/// x %>% base::sum
/// ```
///
/// Use instead:
///
/// ```r
/// x %>% sum()
/// x %>% base::sum()
/// ```
/// <!-- docs: end -->
pub fn pipe_call(ast: &RBinaryExpression) -> anyhow::Result<Option<Diagnostic>> {
    let RBinaryExpressionFields { left: _, operator, right } = ast.as_fields();
    let operator = operator?;

    // `%$%` exposes names rather than applying a function.
    if operator.kind() != RSyntaxKind::SPECIAL
        || !matches!(operator.text_trimmed(), "%>%" | "%!>%" | "%T>%" | "%<>%")
    {
        return Ok(None);
    }

    // magrittr calls a bare name with the left-hand side, as in `x %>% sum`.
    // Code like `x %>% base::sum` is not valid.
    let right = right?;
    match &right {
        AnyRExpression::RIdentifier(_) | AnyRExpression::RNamespaceExpression(_) => {}
        AnyRExpression::RExtractExpression(_) if !starts_with_placeholder(&right)? => {}
        _ => return Ok(None),
    }

    let text = right.to_trimmed_string();
    let range = right.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::PipeCall,
            "Use an explicit call on the right-hand side of a magrittr pipe.".to_string(),
            Some(format!("Use `{text}()` instead.")),
        ),
        range,
        Fix::new(
            range,
            format!("{text}()"),
            node_contains_comments(right.syntax()),
        ),
    )))
}

/// Check whether an extraction starts from the `.` placeholder, as in
/// `.$col`, `.@slot` or `.[["a"]]$col`. These read from the left-hand side
/// rather than name a function.
fn starts_with_placeholder(expression: &AnyRExpression) -> anyhow::Result<bool> {
    let mut expression = expression.clone();
    loop {
        expression = match expression {
            AnyRExpression::RExtractExpression(extract) => extract.left()?,
            AnyRExpression::RSubset2(subset) => subset.function()?,
            AnyRExpression::RSubset(subset) => subset.function()?,
            AnyRExpression::RIdentifier(identifier) => {
                return Ok(identifier.name_text() == ".");
            }
            _ => return Ok(false),
        };
    }
}
