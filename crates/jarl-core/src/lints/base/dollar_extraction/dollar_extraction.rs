use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{get_arg_by_position, node_contains_comments};
use air_r_syntax::*;
use biome_rowan::AstNode;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for extraction with `$`, such as `x$name`, and suggests `[[` instead.
///
/// This rule is disabled by default.
///
/// ## Why is this bad?
///
/// `$` allows partial matching of names, but `[[` doesn't. If `x` has no
/// element named exactly `name` but has one whose name starts with `name`,
/// `x$name` silently returns that element:
///
/// ```r
/// mtcars$cy       # returns the column `cyl`
/// mtcars[["cy"]]  # returns NULL
/// ```
///
/// The option `warnPartialMatchDollar` makes R warn about this, but it is not
/// enabled by default and it doesn't throw an error.
///
/// This rule doesn't report `$` in the target of an assignment, such as
/// `x$name <- 1`, `x$name[1] <- 1` or `names(x$name) <- "a"`, because `$<-`
/// doesn't do partial matching.
///
/// This rule also doesn't report `$` when the result is called as a function,
/// such as `x$method()`. This is a common way to call methods of R6 or other
/// environment-based objects.
///
/// This rule has an unsafe automatic fix that replaces `x$name` with
/// `x[["name"]]`. The fix is unsafe because some classes define their own `$`
/// method that behaves differently from `[[`.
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

    if is_in_assignment_target(ast) || is_called(ast) {
        return Ok(None);
    }

    let range = ast.syntax().text_trimmed_range();
    let fix = match name {
        Some(name) => Fix::new(
            range,
            format!("{}[[{name}]]", ast.left()?.syntax().text_trimmed()),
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
/// This is how R code calls methods stored in an object, such as R6 or
/// environment-based objects. These objects rarely have a `[[` that behaves
/// like `$`, so we don't report them.
fn is_called(ast: &RExtractExpression) -> bool {
    ast.syntax()
        .parent()
        .and_then(RCall::cast)
        .and_then(|call| call.function().ok())
        .is_some_and(|function| function.syntax() == ast.syntax())
}

/// Check whether the extraction is part of what an assignment modifies, as in:
///
/// - `x$name <- 1` or `1 -> x$name`;
/// - `x$name[1] <- 1` or `x$name$other <- 1`;
/// - `names(x$name) <- "a"`.
///
/// R then calls `$<-`, which doesn't do partial matching. An extraction used
/// elsewhere in the target is still a normal read, such as `y$name` in
/// `x[y$name] <- 1`.
fn is_in_assignment_target(ast: &RExtractExpression) -> bool {
    let mut node = ast.syntax().clone();
    loop {
        let Some(parent) = node.parent() else {
            return false;
        };

        // Climb to the expression that contains `node` as the object it
        // modifies, or stop if `node` plays another role there.
        let next = if let Some(extract) = RExtractExpression::cast(parent.clone()) {
            extract.left().ok().map(|x| x.into_syntax())
        } else if let Some(subset) = RSubset::cast(parent.clone()) {
            subset.function().ok().map(|x| x.into_syntax())
        } else if let Some(subset) = RSubset2::cast(parent.clone()) {
            subset.function().ok().map(|x| x.into_syntax())
        } else if let Some(argument) = RArgument::cast(parent.clone()) {
            // In `names(x$name) <- "a"`, `x$name` is the first argument of a
            // call. We climb from the argument to the call itself. The
            // argument sits in a `RArgumentList`, inside a `RCallArguments`.
            let Some(call) = argument
                .syntax()
                .grand_parent()
                .and_then(|x| x.parent())
                .and_then(RCall::cast)
            else {
                return false;
            };
            let is_first = call.arguments().is_ok_and(|args| {
                get_arg_by_position(&args.items(), 1)
                    .is_some_and(|first| first.syntax() == argument.syntax())
            });
            if !is_first || argument.value().is_none_or(|x| x.syntax() != &node) {
                return false;
            }
            node = call.into_syntax();
            continue;
        } else if let Some(binary) = RBinaryExpression::cast(parent.clone()) {
            let Ok(operator) = binary.operator() else {
                return false;
            };
            let target = match operator.kind() {
                RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL => {
                    binary.left()
                }
                RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => binary.right(),
                _ => return false,
            };
            return target.is_ok_and(|target| target.syntax() == &node);
        } else {
            None
        };

        if next.as_ref() != Some(&node) {
            return false;
        }
        node = parent;
    }
}
