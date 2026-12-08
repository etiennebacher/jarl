pub(crate) mod numeric_leading_zero;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "numeric_leading_zero", None)
    }

    #[test]
    fn test_no_lint_numeric_leading_zero() {
        for code in [
            "a <- 0.1",
            "b <- -0.2",
            "c <- 3.0",
            "d <- 4L",
            "d <- 0.5e3L",
            "e <- TRUE",
            "f <- 0.5e6",
            "g <- 0x78",
            "g <- 0x1.8p3",
            "h <- 0.9 + 0.1i",
            "h <- 0.9+0.1i",
            "h <- 0.9 - 0.1i",
            "i <- 2L + 3.4i",
            "i <- '.1'",
            "'some text .7'",
            "x$.5abc",
            ".x <- 1",
        ] {
            expect_no_lint(code, "numeric_leading_zero", None);
        }
    }

    #[test]
    fn test_lint_numeric_leading_zero() {
        assert_snapshot!(snapshot_lint("a <- .1"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | a <- .1
          |      -- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.1` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("b <- -.2"), @"
        warning: numeric_leading_zero
         --> <test>:1:7
          |
        1 | b <- -.2
          |       -- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.2` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("c <- .3 + 4.5i"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | c <- .3 + 4.5i
          |      -- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.3` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("d <- 6.7 + .8i"), @"
        warning: numeric_leading_zero
         --> <test>:1:12
          |
        1 | d <- 6.7 + .8i
          |            --- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.8i` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("d <- 6.7+.8i"), @"
        warning: numeric_leading_zero
         --> <test>:1:10
          |
        1 | d <- 6.7+.8i
          |          --- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.8i` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("e <- .9e10"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | e <- .9e10
          |      ----- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.9e10` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- .5e3L"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | f <- .5e3L
          |      ----- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.5e3L` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- .5L"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | f <- .5L
          |      --- Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.5L` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("g <- .1e-2i"), @"
        warning: numeric_leading_zero
         --> <test>:1:6
          |
        1 | g <- .1e-2i
          |      ------ Numeric literals without a leading zero are harder to read.
          |
          = help: Use `0.1e-2i` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_numeric_leading_zero() {
        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "0.1 + .22-0.3-.2",
                    "d <- 6.7 + .8i",
                    ".7i + .2 + .8i",
                    "x <- .5e3L",
                    "x <- -.5L",
                    "x <- .1e-2i",
                ],
                "numeric_leading_zero",
                None
            )
        );
    }
}
