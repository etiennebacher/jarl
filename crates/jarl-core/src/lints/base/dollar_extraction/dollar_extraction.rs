use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::node_contains_comments;
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for extraction with `$`, such as `x$name`, and suggests `[[` instead.
///
/// ## Why is this bad?
///
/// `$` allows partial matching of names, meaning that if `x` has no element
/// named exactly `name` but has one whose name starts with `name`, `x$name`
/// silently returns that element. `[[` doesn't have this behaviour:
///
/// ```r
/// mtcars$cy       # returns the column `cyl`
/// mtcars[["cy"]]  # returns NULL
/// ```
///
/// The option `warnPartialMatchDollar` makes R warn about this, but it is not
/// enabled by default and it doesn't throw an error, therefore not preventing
/// its use in a codebase.
///
/// This rule doesn't report `$` when it is the direct target of an assignment,
/// such as `x$name <- 1`, because `$<-` doesn't do partial matching.
///
/// This rule also doesn't report `$` in the following cases:
///
/// - the element after `$` is a call, such as `x$method()`. This is a common
///   way to call methods of R6 or other environment-based objects.
/// - the object is named `self`, `private`, `super`, `.data` or `.env`. These
///   names usually refer to R6 environments or `rlang` pronouns, which don't do
///   partial matching.
///
/// This rule has an unsafe automatic fix that replaces `x$name` with
/// `x[["name"]]`. The fix is unsafe for two reasons:
///
/// - it changes the result of code that relies on partial matching. For example,
///   `mtcars$cy` returns values from column `"cyl"` but `mtcars[["cy"]]` returns
///   `NULL`.
/// - some classes define their own `$` method that behaves differently from `[[`.
///
/// ## Example
///
/// ```r
/// x <- list(value = 1)
/// x$val
/// ```
///
/// Use instead:
///
/// ```r
/// x <- list(value = 1)
/// x[["value"]]
/// ```
/// <!-- docs: end -->
pub fn dollar_extraction(ast: &RExtractExpression) -> anyhow::Result<Option<Diagnostic>> {
    if ast.operator()?.kind() != RSyntaxKind::DOLLAR {
        return Ok(None);
    }

    // `x$...` and `x$..1` are not real extractions of a name.
    let name = match ast.right()? {
        AnyRSelector::RIdentifier(x) => quoted_identifier(&x),
        AnyRSelector::RStringValue(x) => Some(x.syntax().text_trimmed().to_string()),
        _ => return Ok(None),
    };

    let object = ast.left()?;
    if is_assignment_target(ast) || is_called(ast) || is_exact_matching_object(&object) {
        return Ok(None);
    }

    let range = ast.syntax().text_trimmed_range();
    let fix = match name {
        Some(name) => Fix::new(
            range,
            format!("{}[[{name}]]", object.syntax().text_trimmed()),
            node_contains_comments(ast.syntax()),
        ),
        None => Fix::empty(),
    };

    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::DollarExtraction,
            "`$` allows partial matching of names.".to_string(),
            Some("Use `[[` instead.".to_string()),
        ),
        range,
        fix,
    )))
}

/// Return the identifier as a string literal, such as `"name"` for `name` or
/// for `` `name` ``.
///
/// Return `None` when the name contains a `"` or a `\`. Copying such a name
/// between quotes would need escaping, so we don't offer a fix for it.
fn quoted_identifier(identifier: &RIdentifier) -> Option<String> {
    let name = identifier.syntax().text_trimmed().to_string();
    let name = name
        .strip_prefix('`')
        .and_then(|x| x.strip_suffix('`'))
        .unwrap_or(&name);
    if name.contains(['"', '\\']) {
        return None;
    }
    Some(format!("\"{name}\""))
}

/// Check whether the extraction is the function of a call, as in `x$f()`.
///
/// This is how R code usually calls methods stored in an environment, such as
/// R6 methods. Environments never do partial matching, so we don't report
/// these calls.
fn is_called(ast: &RExtractExpression) -> bool {
    ast.syntax()
        .parent()
        .and_then(RCall::cast)
        .and_then(|call| call.function().ok())
        .is_some_and(|function| function.syntax() == ast.syntax())
}

/// Check whether the object is known by convention to never do partial
/// matching:
///
/// - `self`, `private` and `super` are environments in R6 methods;
/// - `.data` and `.env` are the pronouns of rlang.
fn is_exact_matching_object(object: &AnyRExpression) -> bool {
    object.as_r_identifier().is_some_and(|x| {
        matches!(
            x.syntax().text_trimmed().to_string().as_str(),
            "self" | "private" | "super" | ".data" | ".env"
        )
    })
}

/// Check whether the extraction is the direct target of an assignment, as in
/// `x$name <- 1` or `1 -> x$name`.
///
/// R then only calls `$<-`, which doesn't do partial matching.
///
/// Nested targets don't count, such as `x$name[1] <- 1` or
/// `names(x$name) <- "a"`. R first reads `x$name` with `$`, which can do
/// partial matching.
fn is_assignment_target(ast: &RExtractExpression) -> bool {
    let Some(binary) = ast.syntax().parent().and_then(RBinaryExpression::cast) else {
        return false;
    };
    let Ok(operator) = binary.operator() else {
        return false;
    };
    let target = match operator.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL => binary.left(),
        RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => binary.right(),
        _ => return false,
    };
    target.is_ok_and(|target| target.syntax() == ast.syntax())
}
