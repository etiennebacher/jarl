pub(crate) mod list2df;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "list2df", Some("4.0"))
    }

    #[test]
    fn test_no_lint_list2df() {
        expect_no_lint("cbind.data.frame(x, x)", "list2df", Some("4.0"));
        expect_no_lint("do.call(mean, x)", "list2df", Some("4.0"));
        expect_no_lint("do.call('c', x)", "list2df", Some("4.0"));
        expect_no_lint("do.call(cbind, x)", "list2df", Some("4.0"));
        expect_no_lint("do.call(function(x) x, l)", "list2df", Some("4.0"));
        // Ignored if R version unknown or below 4.0.0
        expect_no_lint("do.call(cbind.data.frame, x)", "list2df", Some("3.5"));
        expect_no_lint("do.call(cbind.data.frame, x)", "list2df", None);

        // Don't know how to handle additional comments
        expect_no_lint(
            "do.call(cbind.data.frame, x, quote = TRUE)",
            "list2df",
            Some("4.0"),
        );

        // Ensure that wrong calls are not reported
        expect_no_lint("do.call(cbind.data.frame)", "list2df", Some("4.0"));
        expect_no_lint("do.call(cbind.data.frame, args =)", "list2df", Some("4.0"));
        expect_no_lint("do.call(what =, x)", "list2df", Some("4.0"));
    }

    #[test]
    fn test_lint_list2df() {
        assert_snapshot!(
            snapshot_lint("do.call(cbind.data.frame, x)"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call(cbind.data.frame, x)
          | ---------------------------- `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("do.call(args = x, what = cbind.data.frame)"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call(args = x, what = cbind.data.frame)
          | ------------------------------------------ `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("do.call(cbind.data.frame, args = x)"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call(cbind.data.frame, args = x)
          | ----------------------------------- `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("do.call(cbind.data.frame, foo(bar(x)))"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call(cbind.data.frame, foo(bar(x)))
          | -------------------------------------- `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );

        // Quoted function names
        assert_snapshot!(
            snapshot_lint("do.call('cbind.data.frame', x)"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call('cbind.data.frame', x)
          | ------------------------------ `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("do.call(\"cbind.data.frame\", x)"),
            @r#"
        warning: list2df
         --> <test>:1:1
          |
        1 | do.call("cbind.data.frame", x)
          | ------------------------------ `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "#
        );

        assert_snapshot!(
            "fix_output",
            get_fixed_text(
                vec![
                    "do.call(cbind.data.frame, x)",
                    "do.call('cbind.data.frame', x)",
                    "do.call(\"cbind.data.frame\", x)",
                    "do.call(args = x, what = cbind.data.frame)",
                    "do.call(cbind.data.frame, args = x)",
                    "do.call(cbind.data.frame, foo(bar(x)))",
                ],
                "list2df",
                Some("4.0")
            )
        );
    }

    #[test]
    fn test_list2df_with_comments_no_fix() {
        // Should detect lint but skip fix when comments are present to avoid destroying them
        assert_snapshot!(
            snapshot_lint("do.call(\n # a comment\ncbind.data.frame, x)"),
            @"
        warning: list2df
         --> <test>:1:1
          |
        1 | / do.call(
        2 | |  # a comment
        3 | | cbind.data.frame, x)
          | |____________________- `do.call(cbind.data.frame, x)` is inefficient and can be hard to read.
          |
          = help: Use `list2DF(x)` instead.
        Found 1 error.
        "
        );
        assert_snapshot!(
            "no_fix_with_comments",
            get_fixed_text(
                vec![
                    "# leading comment\ndo.call(cbind.data.frame, x)",
                    "do.call(\n # a comment\ncbind.data.frame, x)",
                    "do.call(cbind.data.frame, x) # trailing comment",
                ],
                "list2df",
                Some("4.0")
            )
        );
    }

    #[test]
    fn test_no_lint_list2df_in_own_definition() {
        // The body of `list2DF` defines the function, so `list2DF(x)` would call itself.
        for code in [
            "list2DF <- function(x) do.call(cbind.data.frame, x)",
            "`list2DF` = function(x) do.call(cbind.data.frame, x)",
            "assign(\"list2DF\", function(x) do.call(cbind.data.frame, x))",
        ] {
            expect_no_lint(code, "list2df", Some("4.0"));
        }
    }

    #[test]
    fn test_fix_list2df_outside_own_definition() {
        assert_snapshot!(
            "fix_other_name",
            get_fixed_text(
                vec!["to_df <- function(x) do.call(cbind.data.frame, x)"],
                "list2df",
                Some("4.0")
            )
        );
    }
}
