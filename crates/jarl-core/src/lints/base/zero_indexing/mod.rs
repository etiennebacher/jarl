pub(crate) mod zero_indexing;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "zero_indexing", None)
    }

    #[test]
    fn test_no_lint_zero_indexing() {
        for code in [
            "x[1]",
            "x[[1]]",
            "x[10]",
            "x[0.5]",
            "x[-1]",
            "x[]",
            "x[i]",
            "x[['0']]",
            "x['0']",
            // Zero is only a part of the index.
            "x[i + 0]",
            "x[i == 0]",
            "x[c(0, 1)]",
            "x[0:2]",
            // Keep the columns or the rows only.
            "x[0, ]",
            "x[, 0]",
            "x[0, , drop = FALSE]",
            "x[, 0, drop = FALSE]",
            // Not an index.
            "x[1, 2, drop = 0]",
            "x[[1, exact = 0]]",
            "x(0)",
            "0[x]",
        ] {
            expect_no_lint(code, "zero_indexing", None);
        }
    }

    #[test]
    fn test_lint_zero_indexing_subset() {
        assert_snapshot!(snapshot_lint("mtcars[0]"), @"
        warning: zero_indexing
         --> <test>:1:1
          |
        1 | mtcars[0]
          | --------- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("
x[0L]
x[0.0]
x[0, 1]
x[i, 0]
x[0, 1, drop = FALSE]
x$a[0]
x[0] <- 1"), @"
        warning: zero_indexing
         --> <test>:2:1
          |
        2 | x[0L]
          | ----- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:3:1
          |
        3 | x[0.0]
          | ------ Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:4:1
          |
        4 | x[0, 1]
          | ------- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:5:1
          |
        5 | x[i, 0]
          | ------- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:6:1
          |
        6 | x[0, 1, drop = FALSE]
          | --------------------- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:7:1
          |
        7 | x$a[0]
          | ------ Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:8:1
          |
        8 | x[0] <- 1
          | ---- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        Found 7 errors.
        ");
    }

    #[test]
    fn test_lint_zero_indexing_subset2() {
        assert_snapshot!(snapshot_lint("mtcars[[0]]"), @"
        warning: zero_indexing
         --> <test>:1:1
          |
        1 | mtcars[[0]]
          | ----------- Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("
x[[0L]]
x[[0, 1]]
x[[0, exact = FALSE]]
x[[1]][[0]]"), @"
        warning: zero_indexing
         --> <test>:2:1
          |
        2 | x[[0L]]
          | ------- Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        warning: zero_indexing
         --> <test>:3:1
          |
        3 | x[[0, 1]]
          | --------- Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        warning: zero_indexing
         --> <test>:4:1
          |
        4 | x[[0, exact = FALSE]]
          | --------------------- Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        warning: zero_indexing
         --> <test>:5:1
          |
        5 | x[[1]][[0]]
          | ----------- Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        Found 4 errors.
        ");
    }

    #[test]
    fn test_lint_zero_indexing_nested() {
        assert_snapshot!(snapshot_lint("x[[0]][0]"), @"
        warning: zero_indexing
         --> <test>:1:1
          |
        1 | x[[0]][0]
          | --------- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        warning: zero_indexing
         --> <test>:1:1
          |
        1 | x[[0]][0]
          | ------ Indexing starts at 1 in R, so `x[[0]]` doesn't select any element.
          |
          = help: Use `x[[1]]` to get the first element.
        Found 2 errors.
        ");
        assert_snapshot!(snapshot_lint("x[y[0], ]"), @"
        warning: zero_indexing
         --> <test>:1:3
          |
        1 | x[y[0], ]
          |   ---- Indexing starts at 1 in R, so `x[0]` returns an empty object.
          |
          = help: Use `x[1]` to get the first element.
        Found 1 error.
        ");
    }
}
