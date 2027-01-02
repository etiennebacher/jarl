pub(crate) mod coalesce;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "coalesce", Some("4.4"))
    }

    #[test]
    fn test_no_lint_coalesce() {
        for code in [
            "if (is.null(x)) y",
            "if (!is.null(x)) y",
            "if (!is.null(x)) x",
            "if (is.null(x)) x",
            "c(if (!is.null(E)) E)",
            "if (is.null(x)) y else z",
            "if (!is.null(x)) x[1] else y",
            "if (is.null(x[1])) y else x[2]",
            "if (is.null(x)) y else {x ; z}",
            "if (is.null(x)) y else {x \n z}",
            "if (!is.null(x)) {x ; z} else y",
            "if (!is.null(x)) {x \n z} else y",
            "if (is.null(x)) y else {}",
            "if (is.null(s <- foo())) y else x",
            "if (!is.null(s <- foo())) x else y",
            "if (is.null(foo() -> s)) y else x",
            "if (is.null(s <- foo())) y else foo()",
            "if (is.null(x, y)) y else x",
            "if (is.null()) y else x",
            "if (pkg::is.null(x)) y else x",
            "if (!!is.null(x)) x else y",
            "if (!!is.null(x)) y else x",
            "if (!!(is.null(x))) y else x",
            "if (!(!is.null(x))) y else x",
            "if ((!!is.null(x))) y else x",
            "if (!!!is.null(x)) x else y",
            "if (-is.null(x)) y else x",
            "if (isTRUE(x)) y else x",
            // `else if` chains
            "if (a) z else if (is.null(x)) y else x",
            "if (a) z else if (!is.null(x)) x else y",
            "if (a) z else if (is.null(x)) NULL else x",
            "if (a) z else { if (is.null(x)) y else x }",
            "if (a) z else if (b) w else if (is.null(x)) y else x",
            "if (is.null(x)) if (a) y else z else x",
            "if (is.null(x)) { if (a) y else z } else x",
            "if (!is.null(x)) x else if (a) y else z",
            "if (!is.null(x)) x else { if (a) y }",
            "if (a) z else if (is.null(s <- options$indent)) '' else s",
            "if (!is.null(m <- get0(f))) m else if (optional) NULL else stop()",
        ] {
            expect_no_lint(code, "coalesce", Some("4.4"));
        }

        // `%||%` doesn't exist in this version
        expect_no_lint("if (is.null(x)) y else x", "coalesce", Some("4.3"));
    }

    #[test]
    fn test_lint_coalesce() {
        assert_snapshot!(snapshot_lint("if (is.null(x)) y else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) y else x
          | ------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x)) { y } else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) { y } else x
          | ---------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x)) y else { x }"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) y else { x }
          | ---------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x[1])) y else x[1]"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x[1])) y else x[1]
          | ------------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!is.null(x)) x else y"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!is.null(x)) x else y
          | ------------------------- `if (!is.null(x)) x else y` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!is.null(x)) { x } else { y }"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!is.null(x)) { x } else { y }
          | --------------------------------- `if (!is.null(x)) x else y` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if ((is.null(x))) y else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if ((is.null(x))) y else x
          | -------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!(is.null(x))) x else y"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!(is.null(x))) x else y
          | --------------------------- `if (!is.null(x)) x else y` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x)) y else (x)"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) y else (x)
          | -------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (base::is.null(x)) y else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (base::is.null(x)) y else x
          | ------------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(s <- foo(x))) y else s"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(s <- foo(x))) y else s
          | ---------------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(foo(x) -> s)) y else s"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(foo(x) -> s)) y else s
          | ---------------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x)) NULL else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) NULL else x
          | --------------------------- `if (is.null(x)) NULL else x` always returns `x`.
          |
          = help: Use `x` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!is.null(x)) x else NULL"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!is.null(x)) x else NULL
          | ---------------------------- `if (!is.null(x)) x else NULL` always returns `x`.
          |
          = help: Use `x` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(x)) {} else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) {} else x
          | ------------------------- `if (is.null(x)) NULL else x` always returns `x`.
          |
          = help: Use `x` instead.
        Found 1 error.
        ");
        // Not part of an `else if` chain.
        assert_snapshot!(snapshot_lint("if (a) { if (is.null(x)) y else x } else z"), @"
        warning: coalesce
         --> <test>:1:10
          |
        1 | if (a) { if (is.null(x)) y else x } else z
          |          ------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (a) z else { w; if (is.null(x)) y else x }"), @"
        warning: coalesce
         --> <test>:1:20
          |
        1 | if (a) z else { w; if (is.null(x)) y else x }
          |                    ------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!is.null(x)) x else f(if (a) y else z)"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!is.null(x)) x else f(if (a) y else z)
          | ------------------------------------------ `if (!is.null(x)) x else y` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        // No fix: the default has several expressions.
        assert_snapshot!(snapshot_lint("if (is.null(x)) { y <- 1; y } else x"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(x)) { y <- 1; y } else x
          | ------------------------------------ `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        // No fix: `%||%` evaluates `x` once instead of twice.
        assert_snapshot!(snapshot_lint("if (is.null(foo(x))) y else foo(x)"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(foo(x))) y else foo(x)
          | ---------------------------------- `if (is.null(x)) y else x` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!is.null(x[f()])) x[f()] else y"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (!is.null(x[f()])) x[f()] else y
          | ----------------------------------- `if (!is.null(x)) x else y` can be simplified with `%||%`.
          |
          = help: Use `x %||% y` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (is.null(foo(x))) NULL else foo(x)"), @"
        warning: coalesce
         --> <test>:1:1
          |
        1 | if (is.null(foo(x))) NULL else foo(x)
          | ------------------------------------- `if (is.null(x)) NULL else x` always returns `x`.
          |
          = help: Use `x` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_coalesce() {
        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "if (is.null(x)) y else x",
                    "if (is.null(x)) { y } else x",
                    "if (is.null(x)) y else { x }",
                    "if (is.null(x)) { y } else { x }",
                    "if (is.null(x[1])) y else x[1]",
                    "if (!is.null(x)) x else y",
                    "if (!is.null(x)) { x } else y",
                    "if (!is.null(x)) x else { y }",
                    "if (!is.null(x)) { x } else { y }",
                    "if (!is.null(x[1])) x[1] else y",
                    "if (is.null(x)) {\n  foo(\n    y\n  )\n} else {\n  x\n}",
                    // A default over several lines is kept as is.
                    "if (!is.null(x)) x else {\n  foo(\n    y\n  )\n}",
                    "z <- if (is.null(x)) {\n  foo(\n    y\n  )\n} else x",
                    "f <- function() {\n  if (is.null(x)) {\n    foo(\n      y\n    )\n  } else x\n}",
                    "if (is.null(x)) {\n  a +\n    b\n} else x",
                    // Parentheses, `base::`, and assignments in `is.null()`.
                    "if ((is.null(x))) y else x",
                    "if (!(is.null(x))) x else y",
                    "if (is.null(x)) y else (x)",
                    "if (!is.null(x)) ((x)) else y",
                    "if (is.null(x)) y else { (x) }",
                    "if (base::is.null(x)) y else x",
                    "if (is.null(s <- foo(x))) y else s",
                    "if (!is.null(foo(x) -> s)) s else y",
                    "if (is.null(s <<- foo(x))) y else s",
                    "if (is.null(foo(x) ->> s)) y else s",
                    // `x %||% NULL` is `x`.
                    "if (is.null(x)) NULL else x",
                    "if (!is.null(x)) x else { NULL }",
                    "if (is.null(x)) {} else x",
                    "if (!is.null(x)) x else {\n}",
                    "if (is.null(s <- foo(x))) NULL else s",
                    "if (!is.null(foo(x) -> s)) s else NULL",
                    "z <- if (is.null(a + b)) NULL else a + b",
                    "z - if (is.null(a + b)) NULL else a + b",
                    "-if (is.null(a:b)) NULL else a:b",
                    "2 ^ if (is.null(a:b)) NULL else a:b",
                    "z : if (is.null(-a)) NULL else -a",
                    // `%||%` binds more tightly than most operators.
                    "if (is.null(x)) a + b else x",
                    "if (is.null(x)) a == b else x",
                    "if (is.null(x)) y <- 1 else x",
                    "if (is.null(x)) a |> f() else x",
                    "if (is.null(x)) a %in% b else x",
                    "if (is.null(x)) !a else x",
                    "if (is.null(x)) function(z) z else x",
                    "if (is.null(a + b)) y else a + b",
                    "if (!is.null(a$b)) a$b else -1",
                    "if (is.null(x)) a:b else x",
                    "-if (is.null(x)) y else x",
                    "a ^ if (is.null(x)) y else x",
                    "z <- if (is.null(x)) y else x",
                    "a + if (is.null(x)) y else x",
                    // Not part of an `else if` chain.
                    "if (a) { if (is.null(x)) y else x } else z",
                    "if (!is.null(x)) x else f(if (a) y else z)",
                    // No fix.
                    "if (is.null(foo(x))) y else foo(x)",
                    "if (is.null(x)) {\n  y <- 1\n  y\n} else x",
                ],
                "coalesce",
                Some("4.4")
            )
        );
        // Comments outside the `if` statement are kept. No fix when it
        // contains a comment.
        assert_snapshot!(
            "fix_with_comments",
            get_fixed_text(
                vec![
                    "# leading comment\nif (is.null(x)) {\n  y\n} else x",
                    "if (is.null(x)) {\n  # hello there\n  y\n} else x",
                    "if (is.null(x)) {\n  y\n} else x # trailing comment",
                ],
                "coalesce",
                Some("4.4")
            )
        );
    }

    #[test]
    fn test_no_lint_coalesce_in_own_definition() {
        // The body of `%||%` defines the operator, so `x %||% y` would call itself.
        for code in [
            "`%||%` <- function(x, y) if (is.null(x)) y else x",
            "`%||%` = function(x, y) if (is.null(x)) y else x",
            "`%||%` <<- function(x, y) if (is.null(x)) y else x",
            "\"%||%\" <- function(x, y) if (is.null(x)) y else x",
            "(function(x, y) if (is.null(x)) y else x) -> `%||%`",
            "`%||%` <- (function(x, y) if (is.null(x)) y else x)",
            "assign(\"%||%\", function(x, y) if (is.null(x)) y else x)",
            r#"`%||%` <- function(x, y) {
  if (is.null(x)) {
    y
  } else {
    x
  }
}"#,
            r#"`%||%` <- function(x, y) {
  f <- function(z) if (is.null(z)) y else z
  f(x)
}"#,
        ] {
            expect_no_lint(code, "coalesce", Some("4.4"));
        }
    }

    #[test]
    fn test_fix_coalesce_null_default_in_own_definition() {
        // `NULL` as the default gives `x`, which is safe inside the definition.
        assert_snapshot!(
            "fix_null_default_in_own_definition",
            get_fixed_text(
                vec!["`%||%` <- function(x, y) if (is.null(x)) NULL else x"],
                "coalesce",
                Some("4.4")
            )
        );
    }

    #[test]
    fn test_fix_coalesce_outside_own_definition() {
        assert_snapshot!(
            "fix_other_name",
            get_fixed_text(
                vec![
                    "foo <- function(x, y) if (is.null(x)) y else x",
                    "`%or%` <- function(x, y) if (is.null(x)) y else x",
                ],
                "coalesce",
                Some("4.4")
            )
        );
    }
}
