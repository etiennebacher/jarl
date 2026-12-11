pub(crate) mod class_equals;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "class_equals", None)
    }

    #[test]
    fn test_no_lint_class_equals() {
        for code in [
            "class(x) <- 'character'",
            "all(sup %in% class(model))",
            // Outside of a condition, the comparison of each class may be intended.
            "is_regression <- class(x) == 'lm'",
            "is_regression <- 'lm' == class(x)",
            "class(x)[class(x) == 'a']",
            "class(x) == 'a' && y",
            "if (y) class(x) == 'a'",
            "while (y) class(x) == 'a'",
            "if (my_fun(class(x) != 'character')) 1",
            "if (any(class(x) == 'a')) 1",
            "if (y == (class(x) == 'a')) 1",
            // `!!` is usually rlang injection.
            "if (!!class(x) == 'a') 1",
            // `"a" %in% class(x)` returns a single value.
            "if ('character' %in% class(x)) 1",
            "if (y && 'a' %in% class(x)) 1",
            "if ('a' %notin% class(x)) 1",
            "is_other <- class(x) %notin% 'a'",
            "if (class(x) %nin% 'a') 1",
            // Not a comparison of `class(x)` with a string.
            "if (class(x)[1] == 'a') 1",
            "if (class(x) == y) 1",
            "if (class(x) == class(y)) 1",
            "if (class(x) == c('a', 'b')) 1",
            "if (class() == 'a') 1",
            "if (class(x, y) == 'a') 1",
            "identical(class(x), c('glue', 'character'))",
            "identical(foo(x), 'a')",
            "identical(foo(x), c('a', 'b'))",
            "identical(class(x))",
            // Functions from other packages.
            "if (foo::class(x) == 'a') 1",
            "foo::identical(class(x), 'a')",
            "identical(foo::class(x), 'a')",
        ] {
            expect_no_lint(code, "class_equals", None);
        }
    }

    #[test]
    fn test_lint_class_equals() {
        assert_snapshot!(snapshot_lint("if (class(x) == 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) == 'character') 1
          |     ----------------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if ('character' == class(x)) 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if ('character' == class(x)) 1
          |     ----------------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (base::class(x) == 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (base::class(x) == 'character') 1
          |     ----------------------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (class(x) %in% 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) %in% 'character') 1
          |     ------------------------- When `x` has several classes, `class(x) %in% "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (class(x) != 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) != 'character') 1
          |     ----------------------- When `x` has several classes, `class(x) != "a"` always fails in a condition.
          |
          = help: Use `!inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("while (class(x) != 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:8
          |
        1 | while (class(x) != 'character') 1
          |        ----------------------- When `x` has several classes, `class(x) != "a"` always fails in a condition.
          |
          = help: Use `!inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (y) 1 else if (class(x) == 'a') 2"), @r#"
        warning: class_equals
         --> <test>:1:19
          |
        1 | if (y) 1 else if (class(x) == 'a') 2
          |                   --------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("x[if (class(x) == 'foo') 1 else 2]"), @r#"
        warning: class_equals
         --> <test>:1:7
          |
        1 | x[if (class(x) == 'foo') 1 else 2]
          |       ----------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (class(x) == 'a' && y) 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) == 'a' && y) 1
          |     --------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (class(x) %notin% 'character') 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) %notin% 'character') 1
          |     ---------------------------- When `x` has several classes, `class(x) %notin% "a"` always fails in a condition.
          |
          = help: Use `!inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (y || class(x) %in% 'a') 1"), @r#"
        warning: class_equals
         --> <test>:1:10
          |
        1 | if (y || class(x) %in% 'a') 1
          |          ----------------- When `x` has several classes, `class(x) %in% "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (class(x) == 'a' & y) 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (class(x) == 'a' & y) 1
          |     --------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if ((class(x) == 'a')) 1"), @r#"
        warning: class_equals
         --> <test>:1:6
          |
        1 | if ((class(x) == 'a')) 1
          |      --------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (!(class(x) == 'a')) 1"), @r#"
        warning: class_equals
         --> <test>:1:7
          |
        1 | if (!(class(x) == 'a')) 1
          |       --------------- When `x` has several classes, `class(x) == "a"` always fails in a condition.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (!class(x) != 'a') 1"), @r#"
        warning: class_equals
         --> <test>:1:6
          |
        1 | if (!class(x) != 'a') 1
          |      --------------- When `x` has several classes, `class(x) != "a"` always fails in a condition.
          |
          = help: Use `!inherits(x, "a")` instead.
        Found 1 error.
        "#);
    }

    #[test]
    fn test_lint_class_equals_identical() {
        assert_snapshot!(snapshot_lint("is_regression <- identical(class(x), 'lm')"), @r#"
        warning: class_equals
         --> <test>:1:18
          |
        1 | is_regression <- identical(class(x), 'lm')
          |                  ------------------------- When `x` has several classes, `identical(class(x), "a")` is always `FALSE`.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("is_regression <- identical('lm', class(x))"), @r#"
        warning: class_equals
         --> <test>:1:18
          |
        1 | is_regression <- identical('lm', class(x))
          |                  ------------------------- When `x` has several classes, `identical(class(x), "a")` is always `FALSE`.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("if (base::identical(class(x), 'a')) 1"), @r#"
        warning: class_equals
         --> <test>:1:5
          |
        1 | if (base::identical(class(x), 'a')) 1
          |     ------------------------------ When `x` has several classes, `identical(class(x), "a")` is always `FALSE`.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
        assert_snapshot!(snapshot_lint("while (!identical(class(x), 'a')) 1"), @r#"
        warning: class_equals
         --> <test>:1:9
          |
        1 | while (!identical(class(x), 'a')) 1
          |         ------------------------ When `x` has several classes, `identical(class(x), "a")` is always `FALSE`.
          |
          = help: Use `inherits(x, "a")` instead.
        Found 1 error.
        "#);
    }

    #[test]
    fn test_fix_class_equals() {
        assert_snapshot!(
            "fix_output",
            get_unsafe_fixed_text(
                vec![
                    "if (class(x) == 'character') 1",
                    "if ('character' == class(x)) 1",
                    "if (class(x) %in% 'character') 1",
                    "if (class(x) %notin% 'character') 1",
                    "if (class(x) != 'character') 1",
                    "while (class(x) != 'character') 1",
                    "x[if (class(x) == 'foo') 1 else 2]",
                    "if (class(foo(bar(y) + 1)) == 'abc') 1",
                    "if (class(x = y) == 'a') 1",
                    // Logical operators and parentheses
                    "if (class(x) == 'a' && y) 1",
                    "if (y || class(x) != 'a') 1",
                    "if (class(x) == 'a' & class(y) != 'b') 1",
                    "if (y | class(x) %in% 'a') 1",
                    "if ((class(x) == 'a')) 1",
                    "if (!(class(x) != 'a')) 1",
                    "if (!class(x) == 'a') 1",
                    "if (!class(x) != 'a') 1",
                    "if (y && !class(x) %notin% 'a') 1",
                    // `identical()`
                    "identical(class(x), 'lm')",
                    "identical('lm', class(x))",
                    "base::identical(class(x), \"lm\")",
                    "if (!identical(class(x), 'lm')) 1",
                ],
                "class_equals",
                None
            )
        );
        assert_snapshot!(
            "fix_with_comments",
            get_unsafe_fixed_text(
                vec![
                    "# leading comment\nif (class(x) == 'foo') 1",
                    "if(\n  class(\n  # comment\nx) == 'foo'\n) 1",
                    "if (class(x) == 'foo') 1 # trailing comment",
                    "identical(class(x), # comment\n  'foo')",
                ],
                "class_equals",
                None
            )
        );
    }
}
