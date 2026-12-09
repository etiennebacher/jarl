use crate::diagnostic::*;
use crate::rule_set::Rule;
use crate::utils::{
    get_arg_by_position, get_function_name, get_function_namespace_prefix, node_contains_comments,
};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};

/// <!-- docs: start -->
/// Version added: 0.0.8
///
/// ## What it does
///
/// Checks for `class(x) == "a"`, `class(x) != "a"`, `class(x) %in% "a"`,
/// `class(x) %notin% "a"`, and `identical(class(x), "a")`. Recommends
/// `inherits(x, "a")` or `!inherits(x, "a")` instead.
///
/// `==`, `!=`, `%in%`, and `%notin%` are only reported in the condition of an
/// `if` or `while` statement, possibly combined with `!`, `&&`, `||`, `&`, or
/// `|`.
///
/// ## Why is this bad?
///
/// An R object can have several classes. Then, `class(x) == "a"` returns one
/// boolean value per class, and an `if` or `while` condition fails with an
/// error. Similarly, `identical(class(x), "a")` is `FALSE` as soon as `x` has
/// another class.
///
/// `inherits(x, "a")` checks whether any of the classes of `x` is `"a"`.
///
/// This rule has an unsafe automatic fix because `inherits()` is not
/// strictly equivalent to the original code. For instance,
/// `identical(class(x), "data.frame")` is `FALSE` if `x` is a tibble, but
/// `inherits(x, "data.frame")` is `TRUE`.
///
/// ## Example
///
/// ```r
/// x <- lm(drat ~ mpg, mtcars)
/// class(x) <- c("my_class", class(x))
///
/// if (class(x) == "lm") {
///   # <do something>
/// }
///
/// identical(class(x), "foo")
/// ```
///
/// Use instead:
/// ```r
/// x <- lm(drat ~ mpg, mtcars)
/// class(x) <- c("my_class", class(x))
///
/// if (inherits(x, "lm")) {
///   # <do something>
/// }
///
/// inherits(x, "foo")
/// ```
///
/// ## References
///
/// See `?inherits`
/// <!-- docs: end -->
pub fn class_equals(ast: &RBinaryExpression) -> anyhow::Result<Option<Diagnostic>> {
    let operator = ast.operator()?;
    let (pattern, negated) = match operator.kind() {
        RSyntaxKind::EQUAL2 => (r#"class(x) == "a""#, false),
        RSyntaxKind::NOT_EQUAL => (r#"class(x) != "a""#, true),
        RSyntaxKind::SPECIAL => match operator.text_trimmed() {
            "%in%" => (r#"class(x) %in% "a""#, false),
            "%notin%" => (r#"class(x) %notin% "a""#, true),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };

    // `"a" %in% class(x)` returns a single value, so only `class(x) %in% "a"`
    // is reported. The same goes for `%notin%`.
    let (left, right) = (ast.left()?, ast.right()?);
    let comparison = match class_comparison(&left, &right)? {
        // `==` and `!=` are symmetric, so also check `"a" == class(x)`.
        None if operator.kind() != RSyntaxKind::SPECIAL => class_comparison(&right, &left)?,
        comparison => comparison,
    };
    let Some((x, class_name)) = comparison else {
        return Ok(None);
    };

    // Elsewhere, the comparison of each class may be intended:
    // `class(x)[class(x) == "a"]`. So only report in the condition statement.
    if !is_in_condition(ast.syntax()) {
        return Ok(None);
    }

    let inherits = format!("inherits({x}, {class_name})");
    let (help, fix_content) = if negated {
        // A negation in `!` needs parentheses:
        // `!class(x) != "a"` => `!(!inherits(x, "a"))`, not `!!inherits(x, "a")`.
        let in_bang = ast
            .syntax()
            .parent()
            .is_some_and(|parent| RUnaryExpression::can_cast(parent.kind()));
        let fix_content = if in_bang {
            format!("(!{inherits})")
        } else {
            format!("!{inherits}")
        };
        (r#"Use `!inherits(x, "a")` instead."#, fix_content)
    } else {
        (r#"Use `inherits(x, "a")` instead."#, inherits)
    };

    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::ClassEquals,
            format!("When `x` has several classes, `{pattern}` always fails in a condition."),
            Some(help.to_string()),
        ),
        range,
        Fix::new(range, fix_content, node_contains_comments(ast.syntax())),
    )))
}

pub fn class_identical(ast: &RCall, fn_name: &str) -> anyhow::Result<Option<Diagnostic>> {
    if fn_name != "identical" || !is_base_function(ast, "identical")? {
        return Ok(None);
    }

    // `identical()` is reported everywhere: it is always `FALSE` when `x` has
    // several classes.
    let arguments = ast.arguments()?.items();
    let first =
        unwrap_or_return_none!(get_arg_by_position(&arguments, 1).and_then(|arg| arg.value()));
    let second =
        unwrap_or_return_none!(get_arg_by_position(&arguments, 2).and_then(|arg| arg.value()));
    let comparison = match class_comparison(&first, &second)? {
        // `identical()` is symmetric, so also check `identical("a", class(x))`.
        None => class_comparison(&second, &first)?,
        comparison => comparison,
    };
    let Some((x, class_name)) = comparison else {
        return Ok(None);
    };

    let range = ast.syntax().text_trimmed_range();
    Ok(Some(Diagnostic::new(
        ViolationData::new(
            Rule::ClassEquals,
            r#"When `x` has several classes, `identical(class(x), "a")` is always `FALSE`."#
                .to_string(),
            Some(r#"Use `inherits(x, "a")` instead."#.to_string()),
        ),
        range,
        Fix::new(
            range,
            format!("inherits({x}, {class_name})"),
            node_contains_comments(ast.syntax()),
        ),
    )))
}

/// Return the text of `x` and `"a"` if `class_call` is `class(x)` and `name`
/// is a string `"a"`.
fn class_comparison(
    class_call: &AnyRExpression,
    name: &AnyRExpression,
) -> anyhow::Result<Option<(String, String)>> {
    let AnyRExpression::RCall(call) = class_call else {
        return Ok(None);
    };
    let is_string = matches!(name, AnyRExpression::AnyRValue(AnyRValue::RStringValue(_)));
    if !is_string || !is_base_function(call, "class")? {
        return Ok(None);
    }

    // `class()` takes exactly one argument, `x`.
    let arguments = call.arguments()?.items();
    if arguments.len() != 1 {
        return Ok(None);
    }
    let argument = unwrap_or_return_none!(arguments.first().and_then(Result::ok));
    let x = unwrap_or_return_none!(argument.value());

    Ok(Some((x.to_trimmed_string(), name.to_trimmed_string())))
}

/// Accept an unqualified call to `name` or one qualified with `base::`.
fn is_base_function(call: &RCall, name: &str) -> anyhow::Result<bool> {
    let function = call.function()?;
    Ok(get_function_name(function.clone()) == name
        && get_function_namespace_prefix(function).is_none_or(|prefix| prefix == "base::"))
}

/// Check whether `node` is in the condition of an `if` or `while` statement,
/// possibly in parentheses or as an operand of `!`, `&&`, `||`, `&`, or `|`.
fn is_in_condition(node: &RSyntaxNode) -> bool {
    let mut node = node.clone();
    while let Some(parent) = node.parent() {
        if let Some(statement) = RIfStatement::cast_ref(&parent) {
            return statement
                .condition()
                .is_ok_and(|condition| condition.syntax() == &node);
        }
        if let Some(statement) = RWhileStatement::cast_ref(&parent) {
            return statement
                .condition()
                .is_ok_and(|condition| condition.syntax() == &node);
        }

        let is_logical_operand = if let Some(unary) = RUnaryExpression::cast_ref(&parent) {
            // `!!` is skipped because it is usually rlang injection.
            let is_bang = |unary: &RUnaryExpression| {
                unary
                    .operator()
                    .is_ok_and(|operator| operator.kind() == RSyntaxKind::BANG)
            };
            let is_bang_bang = parent
                .parent()
                .and_then(RUnaryExpression::cast)
                .is_some_and(|outer| is_bang(&outer));
            is_bang(&unary) && !is_bang_bang
        } else if let Some(binary) = RBinaryExpression::cast_ref(&parent) {
            binary.operator().is_ok_and(|operator| {
                matches!(
                    operator.kind(),
                    RSyntaxKind::AND | RSyntaxKind::AND2 | RSyntaxKind::OR | RSyntaxKind::OR2
                )
            })
        } else {
            RParenthesizedExpression::can_cast(parent.kind())
        };
        if !is_logical_operand {
            return false;
        }
        node = parent;
    }
    false
}
