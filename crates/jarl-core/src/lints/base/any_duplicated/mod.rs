pub(crate) mod any_duplicated;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "any_duplicated", None)
    }

    #[test]
    fn test_no_lint_any_duplicated() {
        for code in [
            "any(x)",
            "duplicated(x)",
            "any(!duplicated(x))",
            "any(!duplicated(foo(x)))",
            "any(na.rm = TRUE)",
            "any()",
            // Incomplete pipe chains
            "x |> any()",
            "x |> duplicated()",
            "x |> any() |> mean() |> duplicated()",
            // Functions from other packages
            "foo::any(duplicated(x))",
            "any(foo::duplicated(x))",
            "duplicated(x) |> foo::any()",
            "x |> foo::duplicated() |> any()",
            // Other unnamed arguments in pipes
            "duplicated(x) |> any(duplicated(y))",
            "x |> duplicated() |> any(TRUE)",
            // Placeholders and other pipes
            "x |> duplicated(x = _) |> any()",
            "duplicated(x) |> any(na.rm = _)",
            "x %>% duplicated(x = .) %>% any()",
            "x %>% duplicated(incomparables = .) %>% any()",
            "x %T>% duplicated() %>% any()",
            // Named arguments other than `na.rm` are values of `any()`
            "any(duplicated(x), y = TRUE)",
            "any(duplicated(x), na = TRUE)",
            "duplicated(x) |> any(y = TRUE)",
            "x |> duplicated() |> any(y = TRUE)",
            "any(duplicated(x), duplicated(y), z = TRUE)",
            // Other unnamed arguments
            "any(duplicated(x), y)",
            "any(duplicated(x), duplicated(y), z)",
            "any(duplicated(x), foo::duplicated(y))",
            "any(duplicated(x), duplicated())",
            "x |> any(duplicated(y), duplicated(z))",
            "x %>% any(duplicated(y), duplicated(z))",
        ] {
            expect_no_lint(code, "any_duplicated", None);
        }
    }

    #[test]
    fn test_lint_any_duplicated() {
        assert_snapshot!(snapshot_lint("any(duplicated(x))"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | any(duplicated(x))
          | ------------------ `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(duplicated(foo(x)))"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | any(duplicated(foo(x)))
          | ----------------------- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(duplicated(x), na.rm = TRUE)"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | any(duplicated(x), na.rm = TRUE)
          | -------------------------------- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(na.rm = TRUE, duplicated(x))"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | any(na.rm = TRUE, duplicated(x))
          | -------------------------------- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(duplicated(x), duplicated(y))"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | any(duplicated(x), duplicated(y))
          | --------------------------------- `any(duplicated(...), duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0 || anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("duplicated(x) |> \n any()"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | / duplicated(x) |> 
        2 | |  any()
          | |______- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x |> \n duplicated() |> \n any()"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | / x |> 
        2 | |  duplicated() |> 
        3 | |  any()
          | |______- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% duplicated() %>% any()"), @"
        warning: any_duplicated
         --> <test>:1:1
          |
        1 | x %>% duplicated() %>% any()
          | ---------------------------- `any(duplicated(...))` is inefficient.
          |
          = help: Use `anyDuplicated(...) > 0` instead.
        Found 1 error.
        ");
    }

    #[test]
    fn test_fix_any_duplicated() {
        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "any(duplicated(x))",
                    "any(duplicated(foo(x)))",
                    "any(duplicated(x), na.rm = TRUE)",
                    "base::any(base::duplicated(x))",
                    "duplicated(x) |>\n  any()",
                    "x |>\n  duplicated() |>\n  any()",
                    // Named arguments of `duplicated()` must be kept
                    "x |> duplicated(incomparables = NA) |> any()",
                    "x |> duplicated(fromLast = TRUE, incomparables = NA) |> any()",
                    "duplicated(x) %>% any()",
                    "x %>% duplicated(incomparables = NA) %>% any()",
                    "any(duplicated(x), `na.rm` = TRUE)",
                    // Parentheses
                    "n + any(duplicated(x))",
                    "any(duplicated(x)) * 2",
                    "-any(duplicated(x))",
                    "!any(duplicated(x))",
                    "y == any(duplicated(x))",
                    "any(duplicated(x)) != y",
                    "any(duplicated(x)) |> isFALSE()",
                    "y == x |> duplicated() |> any()",
                    "x |> duplicated() |> any() |> isFALSE()",
                    "any(duplicated(x)) && y",
                    "y || any(duplicated(x))",
                    "z <- any(duplicated(x))",
                    "if (any(duplicated(x))) 1",
                    "foo(any(duplicated(x)))",
                    "any(duplicated(x))[1]",
                    "any(duplicated(x))[[1]]",
                    "any(duplicated(x))$a",
                    "any(duplicated(x))@a",
                    "~any(duplicated(x))",
                    "(any(duplicated(x)))",
                    // Multiple `duplicated()` calls
                    "any(duplicated(x), duplicated(y))",
                    "any(duplicated(x), duplicated(y), duplicated(z))",
                    "any(duplicated(x, fromLast = TRUE), base::duplicated(y, incomparables = NA), na.rm = TRUE)",
                    "!any(duplicated(x), duplicated(y))",
                    "any(duplicated(x), duplicated(y)) && z",
                    "any(duplicated(x), duplicated(y)) |> isTRUE()",
                    "z %in% any(duplicated(x), duplicated(y))",
                    "if (any(duplicated(x), duplicated(y))) 1",
                    "z <- any(duplicated(x), duplicated(y))",
                    "foo(any(duplicated(x), duplicated(y)))",
                    "any(duplicated(x), duplicated(y))[1]",
                    "any(duplicated(x), duplicated(y))[[1]]",
                    "any(duplicated(x), duplicated(y))$a",
                    "any(duplicated(x), duplicated(y))@a",
                ],
                "any_duplicated",
                None
            )
        );

        // Comments are kept by not fixing the code.
        assert_snapshot!(
            "fix_with_comments",
            get_fixed_text(
                vec![
                    "# leading comment\nany(duplicated(x))",
                    "any(\n  # comment\n  duplicated(x)\n)",
                    "any(duplicated(\n    # comment\n    x\n  ))",
                    "any(duplicated(x)) # trailing comment",
                    "any(\n  duplicated(x), # comment\n  duplicated(y)\n)",
                ],
                "any_duplicated",
                None
            )
        );
    }

    #[test]
    fn test_no_lint_any_duplicated_in_own_definition() {
        // The body of `anyDuplicated` defines the function, so `anyDuplicated(...)` would call itself.
        for code in [
            "anyDuplicated <- function(x) any(duplicated(x))",
            "anyDuplicated <- function(x, y) any(duplicated(x), duplicated(y))",
            "`anyDuplicated` = function(x) any(duplicated(x))",
        ] {
            expect_no_lint(code, "any_duplicated", None);
        }
    }

    #[test]
    fn test_fix_any_duplicated_outside_own_definition() {
        assert_snapshot!(
            "fix_other_name",
            get_fixed_text(
                vec![
                    "has_dup <- function(x) any(duplicated(x))",
                    "has_dup <- function(x, y) any(duplicated(x), duplicated(y))",
                ],
                "any_duplicated",
                None
            )
        );
    }
}
