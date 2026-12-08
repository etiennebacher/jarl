pub(crate) mod all_equal;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "all_equal", None)
    }

    fn snapshot_fix(code: &str) -> String {
        get_unsafe_fixed_text(vec![code], "all_equal", None)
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
            // Incomplete pipe chains should not trigger
            "all.equal(a, b) |> isTRUE()",
            "all.equal(a, b) |> mean() |> isTRUE()",
            "x |> isFALSE()",
            "if (isTRUE(all.equal(a, b)) && x) 1",
            "x <- all.equal(a, b) |> isTRUE()",
            // `stopifnot()` reports the differences found by `all.equal()`.
            "stopifnot(all.equal(a, b))",
            // `!!` is usually rlang injection.
            "!!all.equal(a, b)",
            // Only `base` functions.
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
          |     --------------------------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("if (all.equal(a, b)) message('equal')"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (all.equal(a, b)) message('equal')
          |     --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("!all.equal(a, b)"), @"
        warning: all_equal
         --> <test>:1:2
          |
        1 | !all.equal(a, b)
          |  --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("while (all.equal(a, b)) message('equal')"), @"
        warning: all_equal
         --> <test>:1:8
          |
        1 | while (all.equal(a, b)) message('equal')
          |        --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("isFALSE(all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE(all.equal(a, b))
          | ------------------------ `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("all.equal(a, b) |> \n isFALSE()"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | / all.equal(a, b) |> 
        2 | |  isFALSE()
          | |__________- `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_all_equal_logical_operands() {
        assert_snapshot!(snapshot_lint("if ((all.equal(a, b))) 1"), @"
        warning: all_equal
         --> <test>:1:6
          |
        1 | if ((all.equal(a, b))) 1
          |      --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!(all.equal(a, b))) 1"), @"
        warning: all_equal
         --> <test>:1:7
          |
        1 | if (!(all.equal(a, b))) 1
          |       --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (all.equal(a, b) && x) 1"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (all.equal(a, b) && x) 1
          |     --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (x || all.equal(a, b)) 1"), @"
        warning: all_equal
         --> <test>:1:10
          |
        1 | if (x || all.equal(a, b)) 1
          |          --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("all.equal(a, b) & x"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | all.equal(a, b) & x
          | --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x | all.equal(a, b)"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | x | all.equal(a, b)
          |     --------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (a |> all.equal(b)) 1"), @"
        warning: all_equal
         --> <test>:1:5
          |
        1 | if (a |> all.equal(b)) 1
          |     ----------------- If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("while (!(a %>% all.equal(b))) 1"), @"
        warning: all_equal
         --> <test>:1:10
          |
        1 | while (!(a %>% all.equal(b))) 1
          |          ------------------ If `all.equal()` is false, it will return a string and not `FALSE`.
          |
          = help: Wrap `all.equal()` in `isTRUE()`, or replace it by `identical()` if no tolerance is required.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_all_equal_is_false() {
        assert_snapshot!(snapshot_lint("isFALSE(x = all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE(x = all.equal(a, b))
          | ---------------------------- `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("isFALSE((all.equal(a, b)))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | isFALSE((all.equal(a, b)))
          | -------------------------- `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("a |> all.equal(b) |> isFALSE()"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | a |> all.equal(b) |> isFALSE()
          | ------------------------------ `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("base::isFALSE(base::all.equal(a, b))"), @"
        warning: all_equal
         --> <test>:1:1
          |
        1 | base::isFALSE(base::all.equal(a, b))
          | ------------------------------------ `isFALSE(all.equal())` always returns `FALSE`
          |
          = help: Use `!isTRUE()` to check for differences instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_all_equal_is_false() {
        assert_snapshot!(snapshot_fix("a |> all.equal(b) |> isFALSE()"), @"
        OLD:
        ====
        a |> all.equal(b) |> isFALSE()
        NEW:
        ====
        !isTRUE(a |> all.equal(b))
        ");
        assert_snapshot!(snapshot_fix("base::isFALSE(base::all.equal(a, b))"), @"
        OLD:
        ====
        base::isFALSE(base::all.equal(a, b))
        NEW:
        ====
        !isTRUE(base::all.equal(a, b))
        ");
        assert_snapshot!(snapshot_fix("isFALSE(all.equal(\n  a,\n  b\n))"), @"
        OLD:
        ====
        isFALSE(all.equal(
          a,
          b
        ))
        NEW:
        ====
        !isTRUE(all.equal(
          a,
          b
        ))
        ");
        // `!` binds more loosely than `|>`, so keep the negation in parentheses.
        assert_snapshot!(snapshot_fix("all.equal(a, b) |> isFALSE() |> as.integer()"), @"
        OLD:
        ====
        all.equal(a, b) |> isFALSE() |> as.integer()
        NEW:
        ====
        (!isTRUE(all.equal(a, b))) |> as.integer()
        ");
        assert_snapshot!(snapshot_fix("isFALSE(all.equal(a, b)) + 1"), @"
        OLD:
        ====
        isFALSE(all.equal(a, b)) + 1
        NEW:
        ====
        (!isTRUE(all.equal(a, b))) + 1
        ");
        assert_snapshot!(snapshot_fix("x <- isFALSE(all.equal(a, b)) && y"), @"
        OLD:
        ====
        x <- isFALSE(all.equal(a, b)) && y
        NEW:
        ====
        x <- !isTRUE(all.equal(a, b)) && y
        ");
    }

    #[test]
    fn test_fix_all_equal() {
        assert_snapshot!(
            snapshot_fix("if (all.equal(a, b, tolerance = 1e-3)) message('equal')"),
            @"
        OLD:
        ====
        if (all.equal(a, b, tolerance = 1e-3)) message('equal')
        NEW:
        ====
        if (isTRUE(all.equal(a, b, tolerance = 1e-3))) message('equal')
        "
        );
        assert_snapshot!(snapshot_fix("if (all.equal(a, b)) message('equal')"), @"
        OLD:
        ====
        if (all.equal(a, b)) message('equal')
        NEW:
        ====
        if (isTRUE(all.equal(a, b))) message('equal')
        ");
        assert_snapshot!(snapshot_fix("!all.equal(a, b)"), @"
        OLD:
        ====
        !all.equal(a, b)
        NEW:
        ====
        !isTRUE(all.equal(a, b))
        ");
        assert_snapshot!(snapshot_fix("while (all.equal(a, b)) message('equal')"), @"
        OLD:
        ====
        while (all.equal(a, b)) message('equal')
        NEW:
        ====
        while (isTRUE(all.equal(a, b))) message('equal')
        ");
        assert_snapshot!(snapshot_fix("isFALSE(all.equal(a, b))"), @"
        OLD:
        ====
        isFALSE(all.equal(a, b))
        NEW:
        ====
        !isTRUE(all.equal(a, b))
        ");
        assert_snapshot!(snapshot_fix("if ((all.equal(a, b)) && x) 1"), @"
        OLD:
        ====
        if ((all.equal(a, b)) && x) 1
        NEW:
        ====
        if ((isTRUE(all.equal(a, b))) && x) 1
        ");
        assert_snapshot!(snapshot_fix("if (a |> all.equal(b)) 1"), @"
        OLD:
        ====
        if (a |> all.equal(b)) 1
        NEW:
        ====
        if (isTRUE(a |> all.equal(b))) 1
        ");
        assert_snapshot!(snapshot_fix("all.equal(a, b) |>\n  isFALSE()"), @"
        OLD:
        ====
        all.equal(a, b) |>
          isFALSE()
        NEW:
        ====
        !isTRUE(all.equal(a, b))
        ");
    }

    #[test]
    fn test_fix_all_equal_with_comments() {
        // Comments outside the replaced code are kept.
        assert_snapshot!(snapshot_fix("if (\n  # A comment\n  all.equal(a, b)\n) message('equal')"), @"
        OLD:
        ====
        if (
          # A comment
          all.equal(a, b)
        ) message('equal')
        NEW:
        ====
        if (
          # A comment
          isTRUE(all.equal(a, b))
        ) message('equal')
        ");
        assert_snapshot!(snapshot_fix("# leading comment\nif (all.equal(a, b)) message('equal')"), @"
        OLD:
        ====
        # leading comment
        if (all.equal(a, b)) message('equal')
        NEW:
        ====
        # leading comment
        if (isTRUE(all.equal(a, b))) message('equal')
        ");
        assert_snapshot!(snapshot_fix("if (all.equal(a, b)) message('equal') # trailing comment"), @"
        OLD:
        ====
        if (all.equal(a, b)) message('equal') # trailing comment
        NEW:
        ====
        if (isTRUE(all.equal(a, b))) message('equal') # trailing comment
        ");
        assert_snapshot!(snapshot_fix("!# keep me\nall.equal(a, b)"), @"
        OLD:
        ====
        !# keep me
        all.equal(a, b)
        NEW:
        ====
        !# keep me
        isTRUE(all.equal(a, b))
        ");
        // No fix when the replaced code contains a comment.
        assert_snapshot!(snapshot_fix("if (all.equal(a,\n# a comment\n b)) message('equal')"), @"
        OLD:
        ====
        if (all.equal(a,
        # a comment
         b)) message('equal')
        NEW:
        ====
        if (all.equal(a,
        # a comment
         b)) message('equal')
        ");
    }
}
