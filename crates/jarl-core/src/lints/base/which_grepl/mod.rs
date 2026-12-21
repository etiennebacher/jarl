pub(crate) mod which_grepl;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "which_grepl", None)
    }

    #[test]
    fn test_lint_which_grepl() {
        assert_snapshot!(
            snapshot_lint("which(grepl('^a', x))"),
            @"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | which(grepl('^a', x))
          | --------------------- `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("which(grepl('^a', x, perl = TRUE, fixed = TRUE))"),
            @"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | which(grepl('^a', x, perl = TRUE, fixed = TRUE))
          | ------------------------------------------------ `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("which(x = grepl('^a', x))"),
            @"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | which(x = grepl('^a', x))
          | ------------------------- `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("which(grepl('^a', x), arr.ind = TRUE)"),
            @"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | which(grepl('^a', x), arr.ind = TRUE)
          | ------------------------------------- `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "
        );

        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "which(grepl('^a', x))",
                    "which(grepl('^a', x, perl = TRUE, fixed = TRUE))",
                    "which(x = grepl('^a', x))",
                    "which(grepl('^a', x), arr.ind = TRUE)",
                    "which(arr.ind = FALSE, x = grepl('^a', x))",
                    "which(grepl('^a', x), TRUE)",
                    "which(grepl('^a', x), arr.ind = flag)",
                    "which(grepl('^a', x), useNames = FALSE)",
                    "which(grepl('^a', x), arr.ind = flag, useNames = names)",
                    "which(useNames = names, x = grepl('^a', x), arr.ind = flag)",
                ],
                "which_grepl",
                None
            )
        );
    }

    #[test]
    fn test_no_lint_which_grepl() {
        expect_no_lint("which(grepl(p1, x) | grepl(p2, x))", "which_grepl", None);
        expect_no_lint("which(grep(p1, x))", "which_grepl", None);
        // Incomplete pipe chains should not trigger
        expect_no_lint("x |> which()", "which_grepl", None);
        expect_no_lint("grepl('^a', x) |> sum()", "which_grepl", None);
        expect_no_lint("x |> grepl() |> which()", "which_grepl", None);
        // `grepl()` must be the only unnamed argument of `which()`.
        expect_no_lint("grepl('^a', x) |> which(FALSE)", "which_grepl", None);
        for code in [
            "grepl('^a', x) |> foo::which()",
            "x |> foo::grepl(pattern = 'a') |> which()",
            "'a' |> grepl(pattern = _, x = y) |> which()",
            "'a' %>% grepl(pattern = ., x = y) %>% which()",
            "x %T>% grepl(pattern = 'a') %>% which()",
        ] {
            expect_no_lint(code, "which_grepl", None);
        }
    }

    #[test]
    fn test_lint_which_grepl_piped() {
        assert_snapshot!(
            snapshot_lint("grepl('^a', x) |>\n which()"),
            @"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | / grepl('^a', x) |>
        2 | |  which()
          | |________- `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("values |> grepl(pattern = \"a\") |> which()"),
            @r#"
        warning: which_grepl
         --> <test>:1:1
          |
        1 | values |> grepl(pattern = "a") |> which()
          | ----------------------------------------- `which(grepl(pattern, x))` is less efficient than `grep(pattern, x)`.
          |
          = help: Use `grep(pattern, x)` instead.
        Found 1 error.
        "#
        );
        assert_snapshot!(
            "multiline_pipe",
            get_fixed_text(
                vec![
                    "grepl('^a', x) |>\n  which()",
                    "values |> grepl(pattern = \"a\") |> which()",
                    "grepl('^a', x) |> which(arr.ind = TRUE)",
                    "grepl('^a', x) |> which(arr.ind = flag)",
                    "grepl('^a', x) |> which(useNames = names)",
                    "grepl('^a', x) |> which(arr.ind = flag, useNames = names)",
                    "x |> base::grepl(pattern = 'a', fixed = TRUE) |> base::which()",
                    "grepl('^a', x) %>% which()",
                    "x %>% grepl(pattern = 'a') %>% which()",
                ],
                "which_grepl",
                None
            )
        );
    }

    #[test]
    fn test_which_grepl_with_comments_no_fix() {
        // Should detect lint but skip fix when comments are present to avoid destroying them
        assert_snapshot!(
            "no_fix_with_comments",
            get_fixed_text(
                vec![
                    "# leading comment\nwhich(grepl('^a', x))",
                    "which(\n  # comment\n  grepl('^a', x)\n)",
                    "which(grepl(\n    # comment\n    '^a', x\n  ))",
                    "which(grepl('^a', x)) # trailing comment",
                ],
                "which_grepl",
                None
            )
        );
    }
}
