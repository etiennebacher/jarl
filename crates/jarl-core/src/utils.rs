use crate::diagnostic::Diagnostic;
use crate::location::Location;
use air_r_syntax::{
    AnyRArgumentName, AnyRExpression, AnyRValue, RArgument, RArgumentList, RBinaryExpression,
    RBracedStatements, RCall, RExtractExpressionFields, RIdentifier, RRoot, RStatementList,
    RSyntaxKind, RSyntaxNode,
};
use anyhow::Result;
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, Direction};
use oak_core::syntax_ext::RIdentifierExt;
use oak_semantic::effects::BoundArguments;
pub use oak_semantic::effects::Formals;
use std::collections::HashMap;

/// Macro to unwrap an Option or return Ok(None) early.
///
/// This is a common pattern in lint rules where we want to return early
/// if a value is None without creating an error.
///
/// # Example
/// ```ignore
/// let x = unwrap_or_return_none!(some_optional_value);
/// ```
#[macro_export]
macro_rules! unwrap_or_return_none {
    ($expr:expr) => {
        match $expr {
            Some(v) => v,
            None => return Ok(None),
        }
    };
}

/// Find byte positions of newline characters in a string.
pub fn find_new_lines_from_content(content: &str) -> Vec<usize> {
    content.match_indices('\n').map(|(i, _)| i).collect()
}

/// Takes the start of the range of a Diagnostic and the indices for the new
/// lines. Returns the (row, col) position of the Diagnostic in the file.
///
/// The row position is the 1 + the number of new line characters before the
/// start of the range.
/// "1 + 1\nany(is.na(x))"
/// -> there is one \n so this diagnostic appears on line 2.
///
/// The col position is the number of characters between the start of the range
/// and the last new line character before the start of the range.
/// "1 + 1\nany(is.na(x))"
/// -> the range of the diagnostic starts immediately following \n so it's in
///    column 0
///
/// Note that the row position is 1-indexed but the column position is 0-indexed.
pub fn find_row_col(start: usize, loc_new_lines: &[usize]) -> (usize, usize) {
    // A newline sitting exactly at `start` belongs to the line it terminates,
    // so it must not count as a preceding line (and counting it would underflow
    // the column below). This only bites when `start` lands on a newline offset,
    // which happens for end-of-file parse errors pointing at the end of a line.
    let new_lines_before = loc_new_lines
        .iter()
        .filter(|x| *x < &start)
        .collect::<Vec<&usize>>();
    let n_new_lines = new_lines_before.len();
    let last_new_line = match new_lines_before.last() {
        Some(x) => **x,
        None => 0_usize,
    };

    let col: usize = if last_new_line == 0 {
        start
    } else {
        start - last_new_line - 1
    };
    let row: usize = n_new_lines + 1;
    (row, col)
}

/// Takes a vector of `Diagnostic`s, all of which come with a range, and convert
/// this range into actual (row, col) location using the position of new lines.
pub fn compute_lints_location(
    diagnostics: Vec<Diagnostic>,
    loc_new_lines: &[usize],
) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            let start: usize = diagnostic.range.start().into();
            let loc = find_row_col(start, loc_new_lines);
            diagnostic.location = Some(Location::new(loc.0, loc.1));
            for label in &mut diagnostic.labels {
                let start: usize = label.range.start().into();
                let loc = find_row_col(start, loc_new_lines);
                label.location = Some(Location::new(loc.0, loc.1));
            }
            diagnostic
        })
        .collect()
}

/// Takes a list of arguments and returns all the unnamed ones (mostly used when a function has `...`).
pub fn get_unnamed_args(args: &RArgumentList) -> Vec<RArgument> {
    args.into_iter()
        .filter_map(|x| {
            let arg = x.ok()?;
            (arg.name_clause().is_none()).then_some(arg)
        })
        .collect()
}

/// Takes a list of arguments and returns all the named ones.
pub fn get_named_args(args: &RArgumentList) -> Vec<RArgument> {
    args.into_iter()
        .filter_map(|x| {
            let arg = x.ok()?;
            (arg.name_clause().is_some()).then_some(arg)
        })
        .collect()
}

/// Takes a list of arguments and tries to extract the one named `name`.
///
/// Backticks and quotes are the quoting syntax around a name, not part of it,
/// so `` `sep` = "," `` and `"sep" = ","` both match `sep`.
pub fn get_arg_by_name(args: &RArgumentList, name: &str) -> Option<RArgument> {
    args.into_iter()
        .filter_map(|x| x.ok())
        .find(|arg| argument_name(arg).as_deref() == Some(name))
}

/// The name an argument is written with (`name = value`), unquoted, or `None`
/// for a positional argument.
pub(crate) fn argument_name(arg: &RArgument) -> Option<String> {
    match arg.name_clause()?.name().ok()? {
        AnyRArgumentName::RIdentifier(ident) => Some(ident.name_text()),
        AnyRArgumentName::RStringValue(s) => {
            s.inner_string_text().ok().map(|t| t.text().to_string())
        }
        _ => None,
    }
}

/// Return `true` if `node` sits inside the body of a function that is assigned
/// to `name`, as in `` `%||%` <- function(x, y) ... ``.
///
/// A fix that calls `name` in that body calls the function being defined, so
/// it recurses forever. Each enclosing function counts, so nested functions
/// are covered too.
pub(crate) fn is_inside_definition_of(node: &RSyntaxNode, name: &str) -> bool {
    node.ancestors().any(|ancestor| {
        ancestor.kind() == RSyntaxKind::R_FUNCTION_DEFINITION
            && assigned_name_of_function(&ancestor).as_deref() == Some(name)
    })
}

/// Return the name that a function definition is assigned to, if any.
///
/// Handle `x <- function`, `x = function`, `x <<- function` and
/// `function -> x`, with a plain, backtick-quoted or string name. Also handle
/// `assign("x", function)`, where the name must be a string.
///
/// Parentheses around the function are skipped, as in `x <- (function() ...)`.
fn assigned_name_of_function(func: &RSyntaxNode) -> Option<String> {
    let mut value_node = func.clone();
    while let Some(parent) = value_node.parent()
        && parent.kind() == RSyntaxKind::R_PARENTHESIZED_EXPRESSION
    {
        value_node = parent;
    }
    let parent = value_node.parent()?;
    match parent.kind() {
        RSyntaxKind::R_BINARY_EXPRESSION => {
            let bin = RBinaryExpression::cast(parent)?;
            let (target, value) = match bin.operator().ok()?.text_trimmed() {
                "<-" | "<<-" | "=" => (bin.left().ok()?, bin.right().ok()?),
                "->" | "->>" => (bin.right().ok()?, bin.left().ok()?),
                _ => return None,
            };
            if value.syntax() != &value_node {
                return None;
            }
            name_of_target(&target)
        }
        // The function is an argument of a call, as in `assign("x", function() ...)`.
        RSyntaxKind::R_ARGUMENT => {
            // R_ARGUMENT -> R_ARGUMENT_LIST -> R_CALL_ARGUMENTS -> R_CALL
            let call = RCall::cast(parent.parent()?.parent()?.parent()?)?;
            if get_function_name(call.function().ok()?) != "assign" {
                return None;
            }
            string_value(&get_arg(&call, &["x"], "x")?.value()?)
        }
        _ => None,
    }
}

/// Return the name held by an assignment target: a plain identifier or a
/// string.
fn name_of_target(target: &AnyRExpression) -> Option<String> {
    match target {
        AnyRExpression::RIdentifier(ident) => Some(ident.name_text()),
        _ => string_value(target),
    }
}

/// Return the text of a string literal, without its quotes.
fn string_value(expr: &AnyRExpression) -> Option<String> {
    match expr {
        AnyRExpression::AnyRValue(AnyRValue::RStringValue(s)) => {
            s.inner_string_text().ok().map(|t| t.text().to_string())
        }
        _ => None,
    }
}

/// Takes a call and extracts the argument matching the formal `name`, applying
/// R's matching rules: named arguments claim their formal first, then the
/// unnamed ones fill whatever slots are left, in signature order.
///
/// `formals` is the call's signature up to and including the formal wanted,
/// which is what makes the match position-aware: knowing only that `class2` is
/// the 2nd formal isn't enough to resolve `is(object = x, "cls")`, because the
/// lone unnamed argument only lands in slot 2 once `object =` is known to have
/// claimed slot 1. Every preceding formal must be listed for that reason.
///
/// Stop the list at `...`: R matches anything past the dots by name only, so
/// those take [`get_arg_by_name`] instead.
pub fn get_arg(call: &RCall, formals: Formals, name: &str) -> Option<RArgument> {
    let bound = BoundArguments::new(call, formals)?;
    // `bind_arguments` yields one entry per argument in call order, the same
    // order the list iterates in, so zipping recovers the argument node oak's
    // matching picked.
    bound
        .arguments()
        .zip(call.arguments().ok()?.items().iter())
        .find(|((formal, _), _)| *formal == Some(name))
        .and_then(|(_, arg)| arg.ok())
}

/// Takes a list of arguments and tries to extract the one in position `pos`.
/// Argument `pos` is 1-indexed.
pub fn get_arg_by_position(args: &RArgumentList, pos: usize) -> Option<RArgument> {
    args.iter().nth(pos - 1).and_then(|x| x.ok())
}

/// Every argument of `call` except the one matching the formal `name`.
/// `None` when the call passes no such argument, so callers can tell "nothing
/// to drop" from "dropped, nothing left".
pub fn drop_arg(call: &RCall, formals: Formals, name: &str) -> Option<Vec<RArgument>> {
    let dropped = get_arg(call, formals, name)?;
    Some(
        call.arguments()
            .ok()?
            .items()
            .iter()
            .flatten()
            .filter(|arg| arg.syntax() != dropped.syntax())
            .collect(),
    )
}

/// Return the function name of an expression. This takes AnyRExpression because
/// multiple cases are possible:
/// - fun() -> "fun"
/// - foo::fun() -> "fun"
/// - self$fun() -> "fun"
/// - return() -> "return"
pub fn get_function_name(function: AnyRExpression) -> String {
    // Try namespace expression (foo::bar)
    if let Some(ns_expr) = function.as_r_namespace_expression()
        && let Ok(expr) = ns_expr.right()
        && let Some(id) = expr.as_r_identifier()
        && let Ok(token) = id.name_token()
    {
        return token.token_text_trimmed().text().to_string();
    }

    // Try extract expression (self$foo)
    if let Some(extract_expr) = function.as_r_extract_expression() {
        let RExtractExpressionFields { left, right, operator } = extract_expr.as_fields();

        if let (Ok(left), Ok(right), Ok(operator)) = (left, right, operator)
            && let (Some(left_id), Some(right_id)) =
                (left.as_r_identifier(), right.as_r_identifier())
            && let (Ok(left_token), Ok(right_token)) = (left_id.name_token(), right_id.name_token())
        {
            return format!(
                "{}{}{}",
                left_token.token_text_trimmed().text(),
                operator.text_trimmed(),
                right_token.token_text_trimmed().text()
            );
        }
    }

    // Try simple identifier
    if let Some(id) = function.as_r_identifier()
        && let Ok(token) = id.name_token()
    {
        return token.token_text_trimmed().text().to_string();
    }

    String::new()
}

/// Extracts the namespace prefix from a function expression if present.
/// Returns Some("namespace::") if the function has a namespace, None otherwise.
///
/// Examples:
/// - `base::length` returns Some("base::")
/// - `length` returns None
/// - `pkg::fun` returns Some("pkg::")
pub fn get_function_namespace_prefix(function: AnyRExpression) -> Option<String> {
    if let Some(ns_expr) = function.as_r_namespace_expression()
        && let Ok(left) = ns_expr.left()
        && let Some(id) = left.as_r_identifier()
        && let Ok(token) = id.name_token()
    {
        let namespace = token.token_text_trimmed().text().to_string();
        return Some(format!("{}::", namespace));
    }
    None
}

/// Checks if an `RCall` matches one of these patterns and returns `(content, syntax_node)`:
///
/// - `outer_fn(inner_fn(content))`: `syntax_node` is the outer call
/// - `inner_fn(content) |> outer_fn()`: `syntax_node` is the pipe expression
/// - `content |> inner_fn() |> outer_fn()`: `syntax_node` is the pipe expression
///
/// The pipes can be `|>` or magrittr's `%>%`.
///
/// `inner_fn()` must be the only unnamed argument of `outer_fn()`, otherwise
/// a fix that replaces the outer call would drop the other arguments. In a
/// pipe, the left operand is the only unnamed argument. In the last pattern,
/// `content` also includes the named arguments of `inner_fn()`, as in
/// `x, incomparables = NA` for `x |> duplicated(incomparables = NA) |> any()`.
/// Pipes with a placeholder are skipped because the left operand isn't the
/// first argument anymore.
///
/// The returned `syntax_node` is the top-level node of the matched expression
/// and should be used for the diagnostic range and comment checks.
pub fn get_nested_functions_content(
    call: &RCall,
    fn_name: &str,
    outer_fn: &str,
    outer_package: &str,
    inner_fn: &str,
    inner_package: &str,
) -> Result<Option<(String, RSyntaxNode)>> {
    if fn_name != outer_fn || !is_function_from(call, outer_fn, outer_package)? {
        return Ok(None);
    }

    let as_inner_call = |expression: AnyRExpression| -> Result<Option<RCall>> {
        let Some(inner_call) = expression.as_r_call() else {
            return Ok(None);
        };
        Ok(is_function_from(inner_call, inner_fn, inner_package)?.then(|| inner_call.clone()))
    };
    let arguments = call.arguments()?.items();
    let unnamed_args = get_unnamed_args(&arguments);

    // The call is on the right side of a pipe, as in `x |> outer_fn()`.
    let pipe = call
        .syntax()
        .parent()
        .and_then(RBinaryExpression::cast)
        .filter(|binary| {
            binary
                .right()
                .is_ok_and(|right| right.syntax() == call.syntax())
        })
        .and_then(|binary| Some((pipe_placeholder(&binary)?, binary)));

    // Nested case: `outer_fn(inner_fn(content))`
    let Some((placeholder, pipe)) = pipe else {
        let [argument] = unnamed_args.as_slice() else {
            return Ok(None);
        };
        let Some(inner_call) = unwrap_or_return_none!(argument.value().map(as_inner_call))? else {
            return Ok(None);
        };
        return Ok(Some((
            inner_call.arguments()?.items().into_syntax().to_string(),
            call.syntax().clone(),
        )));
    };

    // In a pipe, the left operand is the first argument of `outer_fn()`.
    // So code like `is.na(x) |> any(is.na(y))` will not match.
    if !unnamed_args.is_empty() || uses_placeholder(&arguments, placeholder) {
        return Ok(None);
    }
    let outer_syntax = pipe.syntax().clone();
    let left = pipe.left()?;

    // Case A: `inner_fn(content) |> outer_fn()`
    if let Some(inner_call) = as_inner_call(left.clone())? {
        return Ok(Some((
            inner_call.arguments()?.items().into_syntax().to_string(),
            outer_syntax,
        )));
    }

    // Case B: `content |> inner_fn() |> outer_fn()`
    let Some(inner_pipe) = left.as_r_binary_expression() else {
        return Ok(None);
    };
    let Some(inner_placeholder) = pipe_placeholder(inner_pipe) else {
        return Ok(None);
    };
    let Some(inner_call) = as_inner_call(inner_pipe.right()?)? else {
        return Ok(None);
    };

    // `content` is the first argument of `inner_fn()`, so `inner_fn()` can't
    // have other unnamed arguments.
    let inner_arguments = inner_call.arguments()?.items();
    if !get_unnamed_args(&inner_arguments).is_empty()
        || uses_placeholder(&inner_arguments, inner_placeholder)
    {
        return Ok(None);
    }

    let mut content = inner_pipe.left()?.to_trimmed_string();
    if !inner_arguments.is_empty() {
        content = format!("{content}, {}", inner_arguments.syntax());
    }
    Ok(Some((content, outer_syntax)))
}

/// Return the placeholder of `binary` if it is a pipe: `_` for `|>` and `.` for
/// magrittr's `%>%`.
fn pipe_placeholder(binary: &RBinaryExpression) -> Option<&'static str> {
    let operator = binary.operator().ok()?;
    match operator.kind() {
        RSyntaxKind::PIPE => Some("_"),
        RSyntaxKind::SPECIAL if operator.text_trimmed() == "%>%" => Some("."),
        _ => None,
    }
}

/// Check whether the pipe placeholder appears in `arguments`, as in
/// `x |> duplicated(x = _)`. The pipe then sends its left operand there instead
/// of to the first argument.
fn uses_placeholder(arguments: &RArgumentList, placeholder: &str) -> bool {
    arguments
        .syntax()
        .descendants()
        .filter_map(RIdentifier::cast)
        .any(|identifier| {
            identifier
                .name_token()
                .is_ok_and(|token| token.text_trimmed() == placeholder)
        })
}

/// Check whether `call` calls `name` from `package`, without a namespace or
/// with `package::`, e.g. `is.null(x)` or `base::is.null(x)` for
/// `is_function_from(call, "is.null", "base")`.
pub fn is_function_from(call: &RCall, name: &str, package: &str) -> Result<bool> {
    let function = call.function()?;
    Ok(get_function_name(function.clone()) == name
        && get_function_namespace_prefix(function)
            .is_none_or(|prefix| prefix == format!("{package}::")))
}

/// Checks if a syntax node contains comments somewhere between subnodes.
/// This is used to not provide a fix when comments are present to avoid
/// destroying them.
///
/// This ignores leading comments on the first token and trailing comments on the
/// last token because those comments are outside the replacement range. We want
/// to catch cases like:
/// ```r,ignore
/// any(
///   # comment 1
///   is.na(
///     # comment 2
///     x
///   )
/// )
/// ```
/// and not cases like
/// ```r,ignore
/// # comment 1
/// any(is.na(x))
///
/// any(is.na(x)) # comment 2
/// ```
pub fn node_contains_comments(node: &RSyntaxNode) -> bool {
    let first_token = node.first_token();
    let last_token = node.last_token();

    node.descendants_tokens(Direction::Next).any(|token| {
        let has_internal_leading =
            token.has_leading_comments() && first_token.as_ref() != Some(&token);
        let has_internal_trailing =
            token.has_trailing_comments() && last_token.as_ref() != Some(&token);
        has_internal_leading || has_internal_trailing
    })
}

/// Count every identifier-shaped word in R source text.
///
/// Returns a map from identifier name to occurrence count. A deliberately
/// crude scan: it reads the text rather than the syntax tree, so it also
/// matches inside strings, and it makes no distinction between a definition,
/// a call, and a mention. Callers use it where over-counting is the safe
/// direction — `unused_function` would rather miss a dead function than
/// report a live one, and the Rmd/Qmd reader would rather keep an object
/// alive than invent an `unused_object` report.
///
/// Reading the text is also what lets it catch the indirect references a
/// syntax-directed pass would miss: `do.call("name", ...)`, `lapply(xs,
/// name)`, `match.fun(name)`.
///
/// Regular comments are skipped, but roxygen comments (`#'`) are kept: they
/// can reference internal functions, e.g. through `\Sexpr`.
pub fn scan_symbols(content: &str) -> HashMap<String, usize> {
    let mut symbols: HashMap<&str, usize> = HashMap::new();

    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') && !trimmed.starts_with("#'") {
            continue;
        }

        let mut chars = line.char_indices();

        while let Some((start, character)) = chars.next() {
            // R identifiers start with a letter, `.`, or `_`.
            if character.is_alphabetic() || character == '.' || character == '_' {
                let end = chars
                    .find_map(|(index, character)| {
                        if !character.is_alphanumeric() && character != '.' && character != '_' {
                            Some(index)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(line.len());
                let name = &line[start..end];
                *symbols.entry(name).or_insert(0) += 1;
            }
        }
    }

    symbols
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}

/// Offset of the first character of the line containing `offset`.
pub fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or(0, |i| i + 1)
}

/// Offset just past the line break ending the line that contains `offset`, or
/// the end of the source if that line is the last one.
pub fn next_line_start(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |i| offset + i + 1)
}

/// The expressions of a statement container, skipping empty statements (stray
/// `;`).
pub trait StatementsExt {
    fn expressions(&self) -> Vec<AnyRExpression>;
}

impl StatementsExt for RStatementList {
    fn expressions(&self) -> Vec<AnyRExpression> {
        self.iter()
            .filter_map(|stmt| stmt.as_r_expression_statement()?.expression().ok())
            .collect()
    }
}

impl StatementsExt for RBracedStatements {
    fn expressions(&self) -> Vec<AnyRExpression> {
        self.statements().expressions()
    }
}

impl StatementsExt for RRoot {
    fn expressions(&self) -> Vec<AnyRExpression> {
        self.statements().expressions()
    }
}

#[cfg(test)]
mod tests {
    use super::scan_symbols;

    #[test]
    fn test_scan_symbols_from_calls() {
        let syms = scan_symbols("foo(1)\nbar(x, y)\n");
        assert!(syms.contains_key("foo"));
        assert!(syms.contains_key("bar"));
        assert!(syms.contains_key("x"));
        assert!(syms.contains_key("y"));
    }

    #[test]
    fn test_scan_symbols_from_assignments() {
        let syms = scan_symbols("x <- 1\ny + z\n");
        assert!(syms.contains_key("x"));
        assert!(syms.contains_key("y"));
        assert!(syms.contains_key("z"));
    }

    #[test]
    fn test_scan_symbols_nested() {
        let syms = scan_symbols("outer(inner(x))\n");
        assert!(syms.contains_key("outer"));
        assert!(syms.contains_key("inner"));
        assert!(syms.contains_key("x"));
    }

    #[test]
    fn test_scan_symbols_ignores_comments() {
        let syms = scan_symbols("# foo(bar)\nreal()\n");
        assert!(!syms.contains_key("foo"));
        assert!(!syms.contains_key("bar"));
        assert!(syms.contains_key("real"));
    }

    #[test]
    fn test_scan_symbols_ignores_indented_comments() {
        let syms = scan_symbols("  # foo(bar)\n");
        assert!(!syms.contains_key("foo"));
    }

    #[test]
    fn test_scan_symbols_includes_roxygen_comments() {
        let syms = scan_symbols("#' \\Sexpr[stage=render]{dplyr:::methods_rd(\"rows_insert\")}\n");
        assert!(syms.contains_key("methods_rd"));
    }

    #[test]
    fn test_scan_symbols_ignores_numbers() {
        let syms = scan_symbols("123 + foo\n");
        assert!(syms.contains_key("foo"));
        assert!(!syms.contains_key("123"));
    }

    #[test]
    fn test_scan_symbols_supports_non_ascii_identifiers() {
        let syms = scan_symbols("中文函数 <- 1\n中文函数()\nhéllo <- 1\nhéllo()\n");
        assert_eq!(syms.get("中文函数"), Some(&2));
        assert_eq!(syms.get("héllo"), Some(&2));
    }
}
