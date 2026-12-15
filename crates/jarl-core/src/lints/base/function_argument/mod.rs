pub(crate) mod function_argument;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "function_argument", None)
    }

    #[test]
    fn test_no_lint_function_argument() {
        for code in [
            "function() {}",
            "function(x, y) {}",
            "function(x, y = 1, z = NULL) {}",
            "function(x = 1, y = 2) {}",
            "function(x = 1, ...) {}",
            "function(..., y) {}",
            "function(x, ..., y) {}",
            "function(x, y, ..., z = 1) {}",
            "function(x = 1, ..., y = NULL) {}",
            r"\(x, y = 1) {}",
            "function(x = 1) { function(a, b) {} }",
            "fun(x = 1, y)",
        ] {
            expect_no_lint(code, "function_argument", None);
        }
    }

    #[test]
    fn test_no_lint_function_argument_replacement_value() {
        for code in [
            // R requires `value` to be the last argument of a replacement function.
            "`f<-` <- function(x, i = 1, value) x",
            r#""f<-" <- function(x, i = 1, value) x"#,
            "`f<-` = function(x, i = 1, value) x",
            "`f<-` <<- function(x, i = 1, value) x",
            "`f<-.data.frame` <- function(x, i = 1, ..., value) x",
            r#"setReplaceMethod("f", "A", function(x, i = 1, value) x)"#,
            r#"methods::setReplaceMethod("f", "A", function(x, i = 1, value) x)"#,
            r#"setMethod("f<-", "A", function(x, i = 1, value) x)"#,
            r#"setMethod(signature = "A", f = "f<-", function(x, i = 1, value) x)"#,
            r#"setGeneric("f<-", function(x, i = 1, value) standardGeneric("f<-"))"#,
        ] {
            expect_no_lint(code, "function_argument", None);
        }
    }

    #[test]
    fn test_lint_function_argument() {
        assert_snapshot!(
            snapshot_lint("function(x, y = 1, z, w = 2) {}"),
            @"
        warning: function_argument
         --> <test>:1:20
          |
        1 | function(x, y = 1, z, w = 2) {}
          |                    - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `z` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );

        assert_snapshot!(
            snapshot_lint("function(x = NULL, y, z) {}"),
            @"
        warning: function_argument
         --> <test>:1:20
          |
        1 | function(x = NULL, y, z) {}
          |                    - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        warning: function_argument
         --> <test>:1:23
          |
        1 | function(x = NULL, y, z) {}
          |                       - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `z` before the arguments with defaults, or give it a default such as `NULL`.
        Found 2 errors.
        "
        );

        assert_snapshot!(
            snapshot_lint("function(x = 1, ..., y, z = 2) {}"),
            @"
        warning: function_argument
         --> <test>:1:22
          |
        1 | function(x = 1, ..., y, z = 2) {}
          |                      - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );

        assert_snapshot!(
            snapshot_lint(r"\(x = 1, y) {}"),
            @r"
        warning: function_argument
         --> <test>:1:10
          |
        1 | \(x = 1, y) {}
          |          - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );

        assert_snapshot!(
            snapshot_lint(
                "
function(
  x # comment
  = calculate(),
  y
) {}"
            ),
            @"
        warning: function_argument
         --> <test>:5:3
          |
        5 |   y
          |   - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );

        assert_snapshot!(
            snapshot_lint("function(x = 1, `not syntactic`, 数据) {}"),
            @"
        warning: function_argument
         --> <test>:1:17
          |
        1 | function(x = 1, `not syntactic`, 数据) {}
          |                 --------------- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `not syntactic` before the arguments with defaults, or give it a default such as `NULL`.
        warning: function_argument
         --> <test>:1:34
          |
        1 | function(x = 1, `not syntactic`, 数据) {}
          |                                  ---- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `数据` before the arguments with defaults, or give it a default such as `NULL`.
        Found 2 errors.
        "
        );

        assert_snapshot!(snapshot_lint("function(x = 1, ..1) {}"), @"
        warning: function_argument
         --> <test>:1:17
          |
        1 | function(x = 1, ..1) {}
          |                 --- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `..1` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        ");

        assert_snapshot!(
            snapshot_lint("function(x = 1, y) { function(a = 1, b) {} }"),
            @"
        warning: function_argument
         --> <test>:1:17
          |
        1 | function(x = 1, y) { function(a = 1, b) {} }
          |                 - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        warning: function_argument
         --> <test>:1:38
          |
        1 | function(x = 1, y) { function(a = 1, b) {} }
          |                                      - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `b` before the arguments with defaults, or give it a default such as `NULL`.
        Found 2 errors.
        "
        );

        assert_snapshot!(
            snapshot_lint("function(x = function(a = 1, b) {}, y = 2) {}"),
            @"
        warning: function_argument
         --> <test>:1:30
          |
        1 | function(x = function(a = 1, b) {}, y = 2) {}
          |                              - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `b` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );

        assert_snapshot!(
            snapshot_lint("function(x = 1, y) if (missing(y)) 2 else y"),
            @"
        warning: function_argument
         --> <test>:1:17
          |
        1 | function(x = 1, y) if (missing(y)) 2 else y
          |                 - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `y` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );
    }

    #[test]
    fn test_lint_function_argument_replacement_value() {
        // Not a replacement function.
        assert_snapshot!(
            snapshot_lint("f <- function(x, i = 1, value) x"),
            @"
        warning: function_argument
         --> <test>:1:25
          |
        1 | f <- function(x, i = 1, value) x
          |                         ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("function(x, i = 1, value) x"), @"
        warning: function_argument
         --> <test>:1:20
          |
        1 | function(x, i = 1, value) x
          |                    ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$f <- function(x, i = 1, value) x"), @"
        warning: function_argument
         --> <test>:1:27
          |
        1 | x$f <- function(x, i = 1, value) x
          |                           ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        ");
        // A right assignment is part of the function body.
        assert_snapshot!(snapshot_lint("function(x, i = 1, value) x -> `f<-`"), @"
        warning: function_argument
         --> <test>:1:20
          |
        1 | function(x, i = 1, value) x -> `f<-`
          |                    ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("lapply(xs, function(x, i = 1, value) x)"), @"
        warning: function_argument
         --> <test>:1:31
          |
        1 | lapply(xs, function(x, i = 1, value) x)
          |                               ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        ");
        // The function is an argument of `list()` or of a subset, not of
        // `setReplaceMethod()`.
        assert_snapshot!(
            snapshot_lint(r#"setReplaceMethod("f", list(function(x, i = 1, value) x))"#),
            @r#"
        warning: function_argument
         --> <test>:1:47
          |
        1 | setReplaceMethod("f", list(function(x, i = 1, value) x))
          |                                               ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "#
        );
        assert_snapshot!(
            snapshot_lint(r#"setReplaceMethod("f", x[function(x, i = 1, value) x])"#),
            @r#"
        warning: function_argument
         --> <test>:1:44
          |
        1 | setReplaceMethod("f", x[function(x, i = 1, value) x])
          |                                            ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "#
        );
        // Only the last argument of a replacement function is exempt.
        assert_snapshot!(
            snapshot_lint("`f<-` <- function(x, i = 1, j, value) x"),
            @"
        warning: function_argument
         --> <test>:1:29
          |
        1 | `f<-` <- function(x, i = 1, j, value) x
          |                             - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `j` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("`f<-` <- function(x, i = 1, value, j) x"),
            @"
        warning: function_argument
         --> <test>:1:29
          |
        1 | `f<-` <- function(x, i = 1, value, j) x
          |                             ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        warning: function_argument
         --> <test>:1:36
          |
        1 | `f<-` <- function(x, i = 1, value, j) x
          |                                    - Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `j` before the arguments with defaults, or give it a default such as `NULL`.
        Found 2 errors.
        "
        );
        // The generic name doesn't end with `<-`.
        assert_snapshot!(
            snapshot_lint(r#"setMethod("f", "A", function(x, i = 1, value) x)"#),
            @r#"
        warning: function_argument
         --> <test>:1:40
          |
        1 | setMethod("f", "A", function(x, i = 1, value) x)
          |                                        ----- Arguments without defaults should come before arguments with defaults.
          |
          = help: Move `value` before the arguments with defaults, or give it a default such as `NULL`.
        Found 1 error.
        "#
        );
    }
}
