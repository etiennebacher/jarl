pub(crate) mod nzchar;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "nzchar", None)
    }

    #[test]
    fn test_lint_nzchar() {
        assert_snapshot!(
            snapshot_lint("x == ''"),
            @r#"
        warning: nzchar
         --> <test>:1:1
          |
        1 | x == ''
          | ------- `x == ""` is inefficient.
          |
          = help: Use `!nzchar(x, keepNA = TRUE)` instead.
        Found 1 error.
        "#
        );

        assert_snapshot!(
            snapshot_lint("x != ''"),
            @r#"
        warning: nzchar
         --> <test>:1:1
          |
        1 | x != ''
          | ------- `x != ""` is inefficient.
          |
          = help: Use `nzchar(x, keepNA = TRUE)` instead.
        Found 1 error.
        "#
        );

        assert_snapshot!(
            snapshot_lint(r#"x == r"()""#),
            @r#"
        warning: nzchar
         --> <test>:1:1
          |
        1 | x == r"()"
          | ---------- `x == ""` is inefficient.
          |
          = help: Use `!nzchar(x, keepNA = TRUE)` instead.
        Found 1 error.
        "#
        );

        assert_snapshot!(
            "fix_output",
            get_unsafe_fixed_text(
                vec![
                    "x == ''",
                    "x != ''",
                    r#"x == r"()""#,
                    "foo(x(y)) == ''",
                    "'' == x",
                    "which(c(a, b, c) == '')"
                ],
                "nzchar",
                None,
            )
        );
    }

    #[test]
    fn test_lint_nchar_zero_comparisons() {
        assert_snapshot!(
            "nchar_zero_comparisons",
            snapshot_lint(concat!(
                "nchar(x) > 0\n",
                "nchar(x) != 0L\n",
                "nchar(x) <= 0.0\n",
                "nchar(x) == 0\n",
                "nchar(x) >= 0\n",
                "nchar(x) < 0\n",
                "0 < nchar(x)\n",
                "0 != nchar(x)\n",
                "0 >= nchar(x)\n",
                "0 == nchar(x)\n",
                "0 <= nchar(x)\n",
                "0 > nchar(x)\n",
                "nchar(x = x) > 0",
            ),)
        );

        assert_snapshot!(
            "nchar_zero_fix_output",
            get_unsafe_fixed_text(
                vec![
                    "nchar(x) > 0",
                    "nchar(x) != 0L",
                    "nchar(x) <= 0.0",
                    "nchar(x) == 0",
                    "nchar(x) >= 0",
                    "nchar(x) < 0",
                    "0 < nchar(x)",
                    "0 != nchar(x)",
                    "0 >= nchar(x)",
                    "0 <= nchar(x)",
                    "0 == nchar(x)",
                    "0 > nchar(x)",
                    "nchar(x = x) > 0",
                ],
                "nzchar",
                None,
            )
        );
    }

    #[test]
    fn test_no_lint_nzchar() {
        // `x %in% NaN` returns missings, but `NaN %in% x` returns TRUE/FALSE.
        expect_no_lint("'' %in% x", "nzchar", None);

        expect_no_lint("x %in% ''", "nzchar", None);

        expect_no_lint("x + ''", "nzchar", None);

        expect_no_lint(r#"x == "'"#, "nzchar", None);

        expect_no_lint(r#"x != "'"#, "nzchar", None);

        expect_no_lint(r#"x == "''"#, "nzchar", None);

        expect_no_lint(r#"x != "''"#, "nzchar", None);

        expect_no_lint("nchar(x) == 1", "nzchar", None);

        expect_no_lint("nchar(x, type = 'width') == 0", "nzchar", None);

        expect_no_lint("nchar(x, allowNA = TRUE) == 0", "nzchar", None);

        expect_no_lint("nchar(type = 'chars') == 0", "nzchar", None);

        expect_no_lint("nchar() == 0", "nzchar", None);
    }

    #[test]
    fn test_nzchar_with_comments_no_fix() {
        use insta::assert_snapshot;
        // Should detect lint but skip fix when comments are present to avoid destroying them
        assert_snapshot!(
            "no_fix_with_comments",
            get_unsafe_fixed_text(
                vec![
                    "# leading comment\nx == ''",
                    "x # comment\n== ''",
                    "x == '' # trailing comment",
                    "nchar(x) # comment\n> 0",
                ],
                "nzchar",
                None
            )
        );
    }

    #[test]
    fn test_no_lint_nzchar_in_own_definition() {
        // The body of `nzchar` defines the function, so `nzchar(...)` would call itself.
        for code in [
            "nzchar <- function(x) x != ''",
            "nzchar <- function(x) nchar(x) == 0",
            "`nzchar` = function(x) x != ''",
        ] {
            expect_no_lint(code, "nzchar", None);
        }
    }

    #[test]
    fn test_fix_nzchar_outside_own_definition() {
        // This fix is unsafe, so it only appears when unsafe fixes are on.
        assert_snapshot!(
            "fix_other_name",
            get_unsafe_fixed_text(
                vec![
                    "is_set <- function(x) x != ''",
                    "is_empty <- function(x) nchar(x) == 0",
                ],
                "nzchar",
                None
            )
        );
    }
}
