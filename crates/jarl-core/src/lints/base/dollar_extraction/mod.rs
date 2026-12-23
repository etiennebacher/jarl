pub(crate) mod dollar_extraction;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "dollar_extraction", None)
    }

    #[test]
    fn test_no_lint_dollar_extraction() {
        for code in [
            "x[['a']]",
            "x[[\"a\"]]",
            "x@a",
            "x$...",
            "x$..1",
            "'x$a'",
            "# x$a",
            // `$<-` doesn't do partial matching.
            "x$a <- 1",
            "x$a <<- 1",
            "x$a = 1",
            "1 -> x$a",
            "1 ->> x$a",
            "x$`a b` <- 1",
            // Calling the extracted element, as with R6 methods.
            "x$f()",
            "x$f(1, a = 2)",
            "x$`f`()",
            "x$'f'()",
            "x$f()()",
            // These objects never do partial matching.
            "self$a",
            "private$a",
            "super$a",
            ".data$a",
            ".env$a",
        ] {
            expect_no_lint(code, "dollar_extraction", None);
        }
    }

    #[test]
    fn test_lint_dollar_extraction() {
        assert_snapshot!(
            snapshot_lint("mtcars$cy"),
            @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | mtcars$cy
          | --------- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x$a$b"),
            @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$b
          | ----- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$b
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 2 errors.
        "
        );
        assert_snapshot!(
            snapshot_lint("f(x$a, y = z$'b')"),
            @"
        warning: dollar_extraction
         --> <test>:1:3
          |
        1 | f(x$a, y = z$'b')
          |   --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        warning: dollar_extraction
         --> <test>:1:12
          |
        1 | f(x$a, y = z$'b')
          |            ----- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 2 errors.
        "
        );
    }

    #[test]
    fn test_lint_dollar_extraction_read_in_assignment() {
        // These `$` read a value. They are not what the assignment modifies.
        assert_snapshot!(snapshot_lint("y <- x$a"), @"
        warning: dollar_extraction
         --> <test>:1:6
          |
        1 | y <- x$a
          |      --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[y$a] <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:3
          |
        1 | x[y$a] <- 1
          |   --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$a[y$b] <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a[y$b] <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        warning: dollar_extraction
         --> <test>:1:5
          |
        1 | x$a[y$b] <- 1
          |     --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 2 errors.
        ");
        assert_snapshot!(snapshot_lint("attr(x, y$a) <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:9
          |
        1 | attr(x, y$a) <- 1
          |         --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$a == 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a == 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_dollar_extraction_nested_assignment_target() {
        // R reads `x$a` with `$` before modifying it, so partial matching applies.
        assert_snapshot!(snapshot_lint("x$a[1] <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a[1] <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$a[[1]] <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a[[1]] <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$a$b <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$b <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$a$b$c <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$b$c <- 1
          | ----- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$b$c <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 2 errors.
        ");
        assert_snapshot!(snapshot_lint("x$a@b <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a@b <- 1
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("names(x$a) <- 'b'"), @"
        warning: dollar_extraction
         --> <test>:1:7
          |
        1 | names(x$a) <- 'b'
          |       --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("names(x$a)[1] <- 'b'"), @"
        warning: dollar_extraction
         --> <test>:1:7
          |
        1 | names(x$a)[1] <- 'b'
          |       --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("attr(x$a, 'b') <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:6
          |
        1 | attr(x$a, 'b') <- 1
          |      --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("1 -> x$a[1]"), @"
        warning: dollar_extraction
         --> <test>:1:6
          |
        1 | 1 -> x$a[1]
          |      --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f(x$a)$b <- 1"), @"
        warning: dollar_extraction
         --> <test>:1:3
          |
        1 | f(x$a)$b <- 1
          |   --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_dollar_extraction_exact_matching_object() {
        // Only the extraction from `self` itself is skipped.
        assert_snapshot!(snapshot_lint("self$a$b"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | self$a$b
          | -------- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_dollar_extraction_around_call() {
        // Only the extraction that is called is skipped.
        assert_snapshot!(snapshot_lint("x$a$f()"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$a$f()
          | --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$f()$a"), @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | x$f()$a
          | ------- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x$f(y$a)"), @"
        warning: dollar_extraction
         --> <test>:1:5
          |
        1 | x$f(y$a)
          |     --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f(x$a)"), @"
        warning: dollar_extraction
         --> <test>:1:3
          |
        1 | f(x$a)
          |   --- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_dollar_extraction_with_comments_no_fix() {
        assert_snapshot!(
            snapshot_lint("x$ # comment\n  a"),
            @"
        warning: dollar_extraction
         --> <test>:1:1
          |
        1 | / x$ # comment
        2 | |   a
          | |___- `$` allows partial matching of names.
          |
          = help: Use `[[` instead.
        Found 1 error.
        "
        );
    }

    #[test]
    fn test_dollar_extraction_fix() {
        assert_snapshot!(
            "fix_output",
            get_unsafe_fixed_text(
                vec![
                    "x$a",
                    "x$a$b",
                    "x$'a'",
                    "x$\"a\"",
                    "x$`a b`",
                    "x$`a\"b`",
                    "f()$a",
                    "x[[1]]$a",
                    "x[y$a] <- 1",
                    "x$ # comment\n  a",
                ],
                "dollar_extraction",
                None,
            )
        );
    }
}
