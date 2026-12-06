pub(crate) mod pipe_call;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "pipe_call", None)
    }

    #[test]
    fn test_no_lint_pipe_call() {
        for code in [
            "sum(x)",
            "x + sum",
            "x %other% sum",
            "x %$% sum",
            "x |> sum",
            "x |> sum()",
            "x %>% sum()",
            "x %!>% sum()",
            "x %T>% print()",
            "x %<>% sort()",
            "x %>% (sum)",
            "x %>% (fns$sum)",
            "x %>% base::sum()",
            "x %>% fns$sum()",
            "x %>% fns[[1]]()",
            // Extractions from the `.` placeholder read from the left-hand side.
            "x %>% .$column",
            "x %>% .$a$b",
            "x %>% .@slot",
            "x %>% .[[1]]",
            "x %>% .[1]$a",
            "x %>% fns[1]",
            // `df %>% i[[1]]` runs `df[[i, 1]]`, which is valid.
            "df %>% i[[1]]",
            "x %>% fns[[1]]",
            "x %>% { sum(.) }",
            "x %>% function(y) sum(y)",
            "x %>% TRUE",
            "x %>% 1",
            "x %>% 'sum'",
        ] {
            expect_no_lint(code, "pipe_call", None);
        }
    }

    #[test]
    fn test_lint_pipe_call() {
        assert_snapshot!(
            snapshot_lint("x %>% sum %>% mean"),
            @"
        warning: pipe_call
         --> <test>:1:15
          |
        1 | x %>% sum %>% mean
          |               ---- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `mean()` instead.
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% sum %>% mean
          |       --- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `sum()` instead.
        Found 2 errors.
        "
        );
        assert_snapshot!(
            snapshot_lint("x %T>% print"),
            @"
        warning: pipe_call
         --> <test>:1:8
          |
        1 | x %T>% print
          |        ----- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `print()` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x %<>% sort"),
            @"
        warning: pipe_call
         --> <test>:1:8
          |
        1 | x %<>% sort
          |        ---- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `sort()` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("x %!>% summary"),
            @"
        warning: pipe_call
         --> <test>:1:8
          |
        1 | x %!>% summary
          |        ------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `summary()` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("x %>% base::sum"), @"
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% base::sum
          |       --------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `base::sum()` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% base:::sum"), @"
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% base:::sum
          |       ---------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `base:::sum()` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% fns$inner$max"), @"
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% fns$inner$max
          |       ------------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `fns$inner$max()` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% get_fns()$sum"), @"
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% get_fns()$sum
          |       ------------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `get_fns()$sum()` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% obj@fun"), @"
        warning: pipe_call
         --> <test>:1:7
          |
        1 | x %>% obj@fun
          |       ------- Use an explicit call on the right-hand side of a magrittr pipe.
          |
          = help: Use `obj@fun()` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_pipe_call() {
        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "x %>% sum %>% mean() %>% print",
                    "x %T>% print",
                    "x %<>% sort",
                    "x %!>% summary",
                    "x %>% `+`",
                    "x %>% `some function`",
                    "x %>% caf\u{e9}",
                    "x %>% .",
                    "x %>% base::sum",
                    "x %>% base:::sum",
                    "x %>% fns$inner$max",
                    "x %>% get_fns()$sum",
                    "x %>% obj@fun",
                    "x %>% fns$ # comment
  sum",
                    "# leading
x %>% # before function
  sum # trailing",
                    "f(x %>% sum, y %>% mean)",
                ],
                "pipe_call",
                None,
            )
        );
    }
}
