pub(crate) mod any_is_na;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "any_is_na", None)
    }

    #[test]
    fn test_no_lint_any_is_na() {
        for code in [
            "any(x)",
            "is.na(x)",
            "any(!is.na(x))",
            "any(!is.na(foo(x)))",
            "any()",
            "any(na.rm = TRUE)",
            "x %in% NA",
            "x %notin% NA",
            // Incomplete pipe chains
            "x |> any()",
            "x |> is.na()",
            // Functions from other packages
            "foo::any(is.na(x))",
            "any(foo::is.na(x))",
            "is.na(x) |> foo::any()",
            "x |> foo::is.na() |> any()",
            // Other unnamed arguments in pipes
            "is.na(x) |> any(is.na(y))",
            "x |> is.na() |> any(TRUE)",
            // Placeholders and other pipes
            "x |> is.na(x = _) |> any()",
            "is.na(x) |> any(na.rm = _)",
            "x %>% is.na(.) %>% any()",
            "is.na(x) %>% any(na.rm = .)",
            "x %T>% is.na() %>% any()",
            "is.na(x) %T>% any()",
            // Named arguments other than `na.rm` are values of `any()`
            "any(is.na(x), y = TRUE)",
            "any(is.na(x), na = TRUE)",
            "is.na(x) |> any(y = TRUE)",
            "x |> is.na() |> any(y = TRUE)",
            "any(is.na(x), is.na(y), z = TRUE)",
            // Other unnamed arguments
            "any(is.na(x), y)",
            "any(is.na(x), is.na(y), z)",
            "any(is.na(x), foo::is.na(y))",
            "any(is.na(x), is.na(y, z))",
            "any(is.na(x), is.na(foo = y))",
            "any(is.na(x), is.na())",
            "x |> any(is.na(y), is.na(z))",
            "x %>% any(is.na(y), is.na(z))",
        ] {
            expect_no_lint(code, "any_is_na", None);
        }
    }

    #[test]
    fn test_lint_any_is_na() {
        assert_snapshot!(snapshot_lint("any(is.na(x))"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | any(is.na(x))
          | ------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(is.na(foo(x)))"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | any(is.na(foo(x)))
          | ------------------ `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("base::any(is.na(foo(x)))"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | base::any(is.na(foo(x)))
          | ------------------------ `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(is.na(x), na.rm = TRUE)"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | any(is.na(x), na.rm = TRUE)
          | --------------------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("any(is.na(x), is.na(y))"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | any(is.na(x), is.na(y))
          | ----------------------- `any(is.na(x), is.na(y))` is inefficient.
          |
          = help: Use `anyNA(x) || anyNA(y)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("NA %in% x"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | NA %in% x
          | --------- `NA %in% x` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("NA %notin% x"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | NA %notin% x
          | ------------ `NA %notin% x` is inefficient.
          |
          = help: Use `!anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("is.na(x) |> \n any()"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | / is.na(x) |> 
        2 | |  any()
          | |______- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x |> \n is.na() |> \n any()"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | / x |> 
        2 | |  is.na() |> 
        3 | |  any()
          | |______- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("foo(x) |> \n is.na() |> \n any()"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | / foo(x) |> 
        2 | |  is.na() |> 
        3 | |  any()
          | |______- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x %>% is.na() %>% any()"), @"
        warning: any_is_na
         --> <test>:1:1
          |
        1 | x %>% is.na() %>% any()
          | ----------------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("list(has_na = any(is.na(a)))[1]"), @"
        warning: any_is_na
         --> <test>:1:15
          |
        1 | list(has_na = any(is.na(a)))[1]
          |               ------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(r#"list(has_na = any(is.na(b)))[["has_na"]]"#), @r#"
        warning: any_is_na
         --> <test>:1:15
          |
        1 | list(has_na = any(is.na(b)))[["has_na"]]
          |               ------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("list(has_na = any(is.na(c)))$has_na"), @"
        warning: any_is_na
         --> <test>:1:15
          |
        1 | list(has_na = any(is.na(c)))$has_na
          |               ------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        ");
        assert_snapshot!(
            snapshot_lint(r#"methods::new("Example", has_na = any(is.na(d)))@has_na"#),
            @r#"
        warning: any_is_na
         --> <test>:1:34
          |
        1 | methods::new("Example", has_na = any(is.na(d)))@has_na
          |                                  ------------- `any(is.na(x))` is inefficient.
          |
          = help: Use `anyNA(x)` instead.
        Found 1 error.
        "#
        );
    }

    #[test]
    fn test_fix_any_is_na() {
        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "any(is.na(x))",
                    "NA %in% x",
                    "NA %notin% x",
                    "any(is.na(foo(x)))",
                    "any(is.na(x), na.rm = TRUE)",
                    "base::any(base::is.na(x))",
                    "x |> base::is.na() |> base::any()",
                    "is.na(x) |>\n  any()",
                    "x |>\n  is.na() |>\n  any()",
                    "foo(x) |>\n  is.na() |>\n  any()",
                    "is.na(x) %>% any()",
                    "x %>% is.na() %>% any()",
                    "x %>% is.na() |> any()",
                    "any(is.na(x), is.na(y))",
                    "any(is.na(x), is.na(y), is.na(z))",
                    "any(is.na(x), base::is.na(foo(y)), na.rm = TRUE)",
                    "any(is.na(x = x), is.na(y))",
                    "any(is.na(x), `na.rm` = TRUE)",
                    "any(is.na(x), is.na(`x` = y), \"na.rm\" = TRUE)",
                    "!any(is.na(x), is.na(y))",
                    "any(is.na(x), is.na(y)) && z",
                    "any(is.na(x), is.na(y)) |> isTRUE()",
                    "if (any(is.na(x), is.na(y))) 1",
                    "z <- any(is.na(x), is.na(y))",
                    "foo(any(is.na(x), is.na(y)))",
                    "z %in% any(is.na(x), is.na(y))",
                    "any(is.na(x), is.na(y))[1]",
                    "any(is.na(x), is.na(y))[[1]]",
                    "any(is.na(x), is.na(y))$a",
                    "any(is.na(x), is.na(y))@a",
                    "z[any(is.na(x), is.na(y))]",
                ],
                "any_is_na",
                None
            )
        );

        assert_snapshot!(
            "fix_with_comments",
            get_fixed_text(
                vec![
                    "# leading comment\nany(is.na(x))",
                    "any(\n  # comment\n  is.na(x)\n)",
                    "any(is.na(\n    # comment\n    x\n  ))",
                    "NA %notin%\n  # comment\n  x",
                    "any(\n  is.na(x), # comment\n  is.na(y)\n)",
                    "any(is.na(x)) # trailing comment",
                ],
                "any_is_na",
                None
            )
        );
    }

    #[test]
    fn test_no_lint_any_is_na_in_own_definition() {
        // The body of `anyNA` defines the function, so `anyNA(x)` would call itself.
        for code in [
            "anyNA <- function(x) any(is.na(x))",
            "`anyNA` = function(x) any(is.na(x))",
            "\"anyNA\" <- function(x, y) any(is.na(x), is.na(y))",
            "assign(\"anyNA\", function(x) any(is.na(x)))",
            "anyNA <- (function(x) any(is.na(x)))",
            "assign(value = function(x) any(is.na(x)), x = \"anyNA\")",
        ] {
            expect_no_lint(code, "any_is_na", None);
        }
    }

    #[test]
    fn test_fix_any_is_na_outside_own_definition() {
        assert_snapshot!(
            "fix_other_name",
            get_fixed_text(
                vec![
                    "has_na <- function(x) any(is.na(x))",
                    "assign(anyNA, function(x) any(is.na(x)))",
                ],
                "any_is_na",
                None
            )
        );
    }
}
