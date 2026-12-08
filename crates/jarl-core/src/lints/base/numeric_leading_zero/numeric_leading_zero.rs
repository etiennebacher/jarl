use crate::diagnostic::*;
use crate::rule_set::Rule;
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: 0.0.19
///
/// ## What it does
///
/// Checks for numeric literals that start with `.`, such as `.1`, `.5e3L`,
/// or `.2i`.
///
/// ## Why is this bad?
///
/// While `.1` and `0.1` mean the same thing, the latter is easier to read due
/// to the small size of the `.` glyph.
///
/// ## Example
///
/// ```r
/// x <- .1
/// ```
///
/// Use instead:
/// ```r
/// x <- 0.1
/// ```
/// <!-- docs: end -->
pub fn numeric_leading_zero(ast: &AnyRValue) -> anyhow::Result<Option<Diagnostic>> {
    let token = match ast {
        AnyRValue::RDoubleValue(value) => value.value_token()?,
        AnyRValue::RIntegerValue(value) => value.value_token()?,
        AnyRValue::RComplexValue(value) => value.value_token()?,
        _ => return Ok(None),
    };
    let text = token.text_trimmed();
    if !text.starts_with('.') {
        return Ok(None);
    }

    let fixed = format!("0{text}");
    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::NumericLeadingZero,
            "Numeric literals without a leading zero are harder to read.".to_string(),
            Some(format!("Use `{fixed}` instead.")),
        ),
        range,
        Fix::new(range, fixed, false),
    )))
}
