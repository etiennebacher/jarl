pub(crate) mod implicit_drop;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "implicit_drop", None)
    }

    #[test]
    fn test_no_lint_implicit_drop() {
        // `drop` is set.
        expect_no_lint("x[, 'a', drop = TRUE]", "implicit_drop", None);
        expect_no_lint("x[, 'a', drop = FALSE]", "implicit_drop", None);
        expect_no_lint("x[1, 'a', drop = FALSE]", "implicit_drop", None);
        expect_no_lint("x[, j, drop = d]", "implicit_drop", None);

        // Not column subsetting with `x[, j]` or `x[i, j]`.
        expect_no_lint("x['a']", "implicit_drop", None);
        expect_no_lint("x[j]", "implicit_drop", None);
        expect_no_lint("x[]", "implicit_drop", None);
        expect_no_lint("x[,]", "implicit_drop", None);
        expect_no_lint("x[1, ]", "implicit_drop", None);
        expect_no_lint("x[, 1, 2]", "implicit_drop", None);
        expect_no_lint("x[[, 'a']]", "implicit_drop", None);
        expect_no_lint("x[i = 1, ]", "implicit_drop", None);
        expect_no_lint("x[j = , i = 1]", "implicit_drop", None);

        // Names that aren't `i` or `j`, or that repeat.
        expect_no_lint("x[, by = 'a']", "implicit_drop", None);
        expect_no_lint("x[i = 1, i = 'a']", "implicit_drop", None);
        expect_no_lint("x[j = 1, j = 'a']", "implicit_drop", None);

        // `j` surely selects more than one column.
        expect_no_lint("x[, c('a', 'b')]", "implicit_drop", None);
        expect_no_lint("x[, c(a = 'a', b = 'b')]", "implicit_drop", None);
        expect_no_lint("x[, c(1, 2)]", "implicit_drop", None);
        expect_no_lint("x[, c(1L, 1L)]", "implicit_drop", None);
        expect_no_lint("x[, 1:2]", "implicit_drop", None);
        expect_no_lint("x[, 3:1]", "implicit_drop", None);
        expect_no_lint("x[, c(1:2)]", "implicit_drop", None);
        expect_no_lint("x[, c(1, 3:4)]", "implicit_drop", None);
        expect_no_lint("x[, c('a', c('b', 'c'))]", "implicit_drop", None);
        // Items we can't count only add columns.
        expect_no_lint("x[, c(foo(y), 'a', 'b')]", "implicit_drop", None);
        expect_no_lint("x[, c(foo(y), 1, 2)]", "implicit_drop", None);
        expect_no_lint("x[, c(y, 1:2)]", "implicit_drop", None);
        expect_no_lint("x[, c(TRUE, 1, 2)]", "implicit_drop", None);
        expect_no_lint("x[, c(-1, 'a', 'b')]", "implicit_drop", None);
        expect_no_lint("x[, c(character(0), 'a', 'b')]", "implicit_drop", None);
        // R fails on the empty argument, but that's not about `drop`.
        expect_no_lint("x[, c('a', 'b', )]", "implicit_drop", None);
        expect_no_lint("x[1, c('a', 'b')]", "implicit_drop", None);
        expect_no_lint("x[x$a > 1, 2:3]", "implicit_drop", None);
        expect_no_lint("x[j = c('a', 'b'), ]", "implicit_drop", None);
        expect_no_lint("x[c('a', 'b'), i = 1]", "implicit_drop", None);

        // data.table syntax.
        expect_no_lint("x[, .(a, b)]", "implicit_drop", None);
        expect_no_lint("x[, list(a, b)]", "implicit_drop", None);
        expect_no_lint("x[, a := 1]", "implicit_drop", None);
        expect_no_lint("x[, `:=`(a = 1)]", "implicit_drop", None);
        expect_no_lint("x[, sum(a), by = b]", "implicit_drop", None);
        expect_no_lint("x[a > 1, .(a, b)]", "implicit_drop", None);
        expect_no_lint("x[a > 1, b := 2]", "implicit_drop", None);
    }

    #[test]
    fn test_lint_implicit_drop() {
        assert_snapshot!(
            snapshot_lint("x[, 'a']"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, 'a']
          | -------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, 1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, 1]
          | ------ `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, j]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, j]
          | ------ `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, cols]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, cols]
          | --------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, -1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, -1]
          | ------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[1, 'a']"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[1, 'a']
          | --------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[x$a > 1, j]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[x$a > 1, j]
          | ------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[1:3, 2]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[1:3, 2]
          | --------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        // Named `i` and `j`, in any order.
        assert_snapshot!(
            snapshot_lint("x[, j = 'a']"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, j = 'a']
          | ------------ `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[i = 1, 'a']"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[i = 1, 'a']
          | ------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[i = 1, j = 'a']"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[i = 1, j = 'a']
          | ----------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[j = 'a', ]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[j = 'a', ]
          | ------------ `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[j = 'a', i = 1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[j = 'a', i = 1]
          | ----------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x['a', i = 1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x['a', i = 1]
          | ------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, f(a)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, f(a)]
          | --------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, n + 1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, n + 1]
          | ---------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        // We can't tell how many elements these have.
        assert_snapshot!(
            snapshot_lint("x[, c('a', b)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c('a', b)]
          | -------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, c(TRUE, FALSE)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c(TRUE, FALSE)]
          | ------------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, c(0, 1)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c(0, 1)]
          | ------------ `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, 0:1]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, 0:1]
          | -------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, 1:1.5]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, 1:1.5]
          | ---------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, 1:n]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, 1:n]
          | -------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        // `.5` is truncated to 0, so this only selects column 2.
        assert_snapshot!(
            snapshot_lint("x[, c(.5, 2)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c(.5, 2)]
          | ------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, c(-1, -2)]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c(-1, -2)]
          | -------------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[, c('a')]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | x[, c('a')]
          | ----------- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x[\n  ,\n  'a'\n]"),
            @"
        warning: implicit_drop
         --> <test>:1:1
          |
        1 | / x[
        2 | |   ,
        3 | |   'a'
        4 | | ]
          | |_- `x[i, j]` without `drop` returns a vector for data frames but a tibble for tibbles if `j` is a single column.
          |
          = help: Set `drop = TRUE` or `drop = FALSE` explicitly.
        Found 1 error.
        "
        );
    }
}
