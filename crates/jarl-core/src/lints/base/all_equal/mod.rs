pub(crate) mod all_equal;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "all_equal", None)
    }

    #[test]
    fn test_no_lint_all_equal() {
        for code in [
            "all.equal(a, b)",
            "all.equal(a, b, tolerance = 1e-3)",
            "if (isFALSE(x)) 1",
            "if (isTRUE(all.equal(a, b))) message('equal')",
            "if (!isTRUE(all.equal(a, b))) message('different')",
            "if (A) all.equal(x, y)",
            "all.equal(a, b) |> isTRUE()",
            "all.equal(a, b) |> mean() |> isTRUE()",
            "x |> isFALSE()",
            "if (isTRUE(all.equal(a, b)) && x) 1",
            "x <- all.equal(a, b) |> isTRUE()",
            // `stopifnot()` reports the differences found by `all.equal()`.
            "stopifnot(all.equal(a, b))",
            "!!all.equal(a, b)",
            "if (pkg::all.equal(a, b)) 1",
            "pkg::isFALSE(all.equal(a, b))",
        ] {
            expect_no_lint(code, "all_equal", None);
        }
    }

    #[test]
    fn test_lint_all_equal() {
        assert_snapshot!(
            snapshot_lint("if (all.equal(a, b, tolerance = 1e-3)) message('equal')"),
            @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (all.equal(a, b, tolerance = 1e-3)) message('equal')
          |     --------------------------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("if (all.equal(a, b)) message('equal')"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (all.equal(a, b)) message('equal')
          |     --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("!all.equal(a, b)"), @"
        warning: all_equal
         --> <test>:1:2
          |
        1 | !all.equal(a, b)
          |  --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("while (all.equal(a, b)) message('equal')"), @"
        warning: all_equal
         --> <test>:1:8
          |
        1 | while (all.equal(a, b)) message('equal')
          |        --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("isFALSE(all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE(all.equal(a, b))
          | ------------------------ `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("all.equal(a, b) |> \n isFALSE()"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | / all.equal(a, b) |> 
        2 | |  isFALSE()
          | |__________- `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if ((all.equal(a, b))) 1"), @"
        warning: all_equal
         --> <test>:1:6
          |
        1 | if ((all.equal(a, b))) 1
          |      --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!(all.equal(a, b))) 1"), @"
        warning: all_equal
         --> <test>:1:7
          |
        1 | if (!(all.equal(a, b))) 1
          |       --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (all.equal(a, b) && x) 1"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (all.equal(a, b) && x) 1
          |     --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (x || all.equal(a, b)) 1"), @"
        warning: all_equal
         --> <test>:1:10
          |
        1 | if (x || all.equal(a, b)) 1
          |          --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("all.equal(a, b) & x"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | all.equal(a, b) & x
          | --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x | all.equal(a, b)"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | x | all.equal(a, b)
          |     --------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (a |> all.equal(b)) 1"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (a |> all.equal(b)) 1
          |     ----------------- When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("while (!(a %>% all.equal(b))) 1"), @"
        warning: all_equal
         --> <test>:1:10
          |
        1 | while (!(a %>% all.equal(b))) 1
          |          ------------------ When the objects differ, `all.equal()` will return a string, not `FALSE`.
          |
          = help: Wrap it in `isTRUE()`, or use `identical()` if no tolerance is needed.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("isFALSE(x = all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE(x = all.equal(a, b))
          | ---------------------------- `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("isFALSE((all.equal(a, b)))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE((all.equal(a, b)))
          | -------------------------- `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("a |> all.equal(b) |> isFALSE()"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | a |> all.equal(b) |> isFALSE()
          | ------------------------------ `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("base::isFALSE(base::all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | base::isFALSE(base::all.equal(a, b))
          | ------------------------------------ `isFALSE(all.equal())` is always `FALSE`.
          |
          = help: Use `!isTRUE(all.equal())` to check for differences.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_all_equal() {
        assert_snapshot!(
            "fix_output",
            get_unsafe_fixed_text(
                vec![
                    "if (all.equal(a, b, tolerance = 1e-3)) message('equal')",
                    "if (all.equal(a, b)) message('equal')",
                    "!all.equal(a, b)",
                    "while (all.equal(a, b)) message('equal')",
                    "isFALSE(all.equal(a, b))",
                    "if ((all.equal(a, b)) && x) 1",
                    "if (a |> all.equal(b)) 1",
                    "all.equal(a, b) |>\n  isFALSE()",
                    "a |> all.equal(b) |> isFALSE()",
                    "base::isFALSE(base::all.equal(a, b))",
                    "isFALSE(all.equal(\n  a,\n  b\n))",
                    // `!` binds more loosely than `|>` and `+`, so the negation
                    // needs parentheses.
                    "all.equal(a, b) |> isFALSE() |> as.integer()",
                    "isFALSE(all.equal(a, b)) + 1",
                    "x <- isFALSE(all.equal(a, b)) && y",
                    "a + isFALSE(all.equal(x, y)) + b",
                    "y == isFALSE(all.equal(a, b))",
                    "isFALSE(all.equal(a, b)) -> y",
                ],
                "all_equal",
                None,
            )
        );
        // Comments outside the replaced code are kept. No fix when the
        // replaced code contains a comment.
        assert_snapshot!(
            "fix_with_comments",
            get_unsafe_fixed_text(
                vec![
                    "if (\n  # A comment\n  all.equal(a, b)\n) message('equal')",
                    "# leading comment\nif (all.equal(a, b)) message('equal')",
                    "if (all.equal(a, b)) message('equal') # trailing comment",
                    "!# keep me\nall.equal(a, b)",
                    "if (all.equal(a,\n# a comment\n b)) message('equal')",
                ],
                "all_equal",
                None,
            )
        );
    }
}
