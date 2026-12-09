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
/// Checks for arguments without defaults that come after arguments with
/// defaults in function definitions, such as `y` in `function(x = 1, y)`.
///
/// This rule does not report:
///
/// - The `...` argument. Arguments after `...` are still checked.
/// - The last argument `value` of a replacement function, such as
///   `` `f<-` <- function(x, i = 1, value) ``. R always passes the new value
///   as this last argument, so it can't move.
///
/// ## Why is this bad?
///
/// R matches unnamed arguments by position. When a required argument comes
/// after an optional one, callers can't pass it by position without also
/// passing the optional argument, so they have to name it. Putting required
/// arguments first also shows at a glance which arguments a call must supply.
///
/// This rule has no automatic fix because changing the argument order can
/// break existing calls. If the order must stay, give the argument a default
/// such as `NULL` and handle that case in the function body.
///
/// This rule is disabled by default.
///
/// ## Example
///
/// ```r
/// f <- function(x = 1, y) {
///   x + y
/// }
/// ```
///
/// Use instead:
///
/// ```r
/// f <- function(y, x = 1) {
///   x + y
/// }
///
/// # Or, to keep the order of the arguments:
/// f <- function(x = 1, y = NULL) {
///   if (is.null(y)) {
///     stop("`y` must be supplied.")
///   }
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
    // A right assignment can't name a function. In `function(x) x -> f`, the
    // assignment is part of the function body.
    let parent = function.syntax().parent();
    if let Some(assignment) = parent.clone().and_then(RBinaryExpression::cast) {
        let is_assignment = matches!(
            assignment.operator()?.kind(),
            RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL
        );
        return Ok(is_assignment
            && assignment.right()?.syntax() == function.syntax()
            && is_replacement_name(&assignment.left()?));
    }

    // The call that takes the function as an argument. The argument is in an
    // argument list, in the call arguments.
    let Some(call) = parent
        .filter(|parent| RArgument::can_cast(parent.kind()))
        .and_then(|argument| argument.ancestors().nth(3))
        .and_then(RCall::cast)
    else {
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
