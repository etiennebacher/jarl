use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_arg, get_function_name};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};
use oak_core::syntax_ext::RIdentifierExt;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for arguments without defaults that appear after arguments with
/// defaults in function definitions. The `...` argument is ignored.
///
/// ## Why is this bad?
///
/// Placing required arguments before optional arguments makes functions easier
/// to understand and call.
///
/// This rule has no automatic fix because changing the argument order can
/// break existing calls.
///
/// This rule is disabled by default.
///
/// ## Example
///
/// ```r
/// function(x = 1, y) {
///   x + y
/// }
/// ```
///
/// Use instead:
///
/// ```r
/// function(y, x = 1) {
///   x + y
/// }
/// ```
/// <!-- docs: end -->
pub fn function_argument(ast: &RFunctionDefinition) -> anyhow::Result<Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut seen_default = false;
    let parameters = ast.parameters()?.items();
    let last_index = parameters.len().saturating_sub(1);

    for (index, parameter) in parameters.iter().enumerate() {
        let parameter = parameter?;
        if parameter.default().is_some() {
            seen_default = true;
            continue;
        }

        let name = parameter.name()?;
        // `...` is exempt, but does not reset the ordering of other arguments.
        if !seen_default || matches!(name, AnyRParameterName::RDots(_)) {
            continue;
        }

        // R passes the new value to a replacement function as its last
        // argument, `value`. This argument can't move.
        if index == last_index
            && matches!(&name, AnyRParameterName::RIdentifier(identifier) if identifier.name_text() == "value")
            && is_replacement_function(ast)?
        {
            continue;
        }

        let name_text = match &name {
            AnyRParameterName::RIdentifier(identifier) => identifier.name_text(),
            _ => name.syntax().text_trimmed().to_string(),
        };
        diagnostics.push(Diagnostic::new(
            ViolationData::new(
                Rule::FunctionArgument,
                "Arguments without defaults should come before arguments with defaults."
                    .to_string(),
                Some(format!(
                    "Move `{name_text}` before the arguments with defaults, or give it a default such as `NULL`."
                )),
            ),
            name.syntax().text_trimmed_range(),
            Fix::empty(),
        ));
    }

    Ok(diagnostics)
}

/// Check whether `function` defines a replacement function, such as `` `f<-` ``.
///
/// - an assignment to a replacement name, as in
///   `` `f<-` <- function(x, value) x ``;
/// - an argument of `setReplaceMethod()`;
/// - an argument of `setMethod()` or `setGeneric()` for a replacement generic,
///   as in `setMethod("f<-", "A", function(x, value) x)`.
fn is_replacement_function(function: &RFunctionDefinition) -> anyhow::Result<bool> {
    let Some(parent) = function.syntax().parent() else {
        return Ok(false);
    };

    // A right assignment can't name a function. In `function(x) x -> f`, the
    // assignment is part of the function body.
    if let Some(assignment) = RBinaryExpression::cast_ref(&parent) {
        let is_assignment = matches!(
            assignment.operator()?.kind(),
            RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL
        );
        return Ok(is_assignment
            && assignment.right()?.syntax() == function.syntax()
            && is_replacement_name(&assignment.left()?));
    }

    if !RArgument::can_cast(parent.kind()) {
        return Ok(false);
    }
    let Some(call) = parent.ancestors().find_map(RCall::cast) else {
        return Ok(false);
    };
    let generic = match get_function_name(call.function()?).as_str() {
        "setReplaceMethod" => return Ok(true),
        "setMethod" => get_arg(&call, &["f"], "f"),
        "setGeneric" => get_arg(&call, &["name"], "name"),
        _ => return Ok(false),
    };
    Ok(generic
        .and_then(|argument| argument.value())
        .is_some_and(|name| is_replacement_name(&name)))
}

/// Check whether a name or a string names a replacement function.
fn is_replacement_name(expression: &AnyRExpression) -> bool {
    match expression {
        AnyRExpression::RIdentifier(identifier) => identifier.name_text().contains("<-"),
        AnyRExpression::AnyRValue(AnyRValue::RStringValue(string)) => string
            .inner_string_text()
            .is_ok_and(|text| text.text().contains("<-")),
        _ => false,
    }
}
