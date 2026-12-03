pub(crate) mod options;
pub(crate) mod too_many_unnamed_arguments;

#[cfg(test)]
mod tests {
    use crate::lints::base::too_many_unnamed_arguments::options::ResolvedTooManyUnnamedArgumentsOptions;
    use crate::lints::base::too_many_unnamed_arguments::options::TooManyUnnamedArgumentsOptions;
    use crate::rule_options::ResolvedRuleOptions;
    use crate::settings::{LinterSettings, Settings};
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "too_many_unnamed_arguments", None)
    }

    fn snapshot_lint_with_settings(code: &str, settings: Settings) -> String {
        format_diagnostics_with_settings(code, "too_many_unnamed_arguments", None, Some(settings))
    }

    /// Build a `Settings` with custom `TooManyUnnamedArgumentsOptions`.
    fn settings_with_options(options: TooManyUnnamedArgumentsOptions) -> Settings {
        Settings {
            linter: LinterSettings {
                rule_options: ResolvedRuleOptions {
                    too_many_unnamed_arguments: ResolvedTooManyUnnamedArgumentsOptions::resolve(
                        Some(&options),
                    )
                    .unwrap(),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }

    #[test]
    fn test_no_lint_too_many_unnamed_arguments() {
        // At most four unnamed arguments are allowed by default.
        expect_no_lint("foo()", "too_many_unnamed_arguments", None);
        expect_no_lint("foo(1)", "too_many_unnamed_arguments", None);
        expect_no_lint("foo(x)", "too_many_unnamed_arguments", None);
        expect_no_lint("foo(1, 2, 3, 4)", "too_many_unnamed_arguments", None);

        // Naming the extra arguments makes the call compliant.
        expect_no_lint("foo(1, 2, 3, 4, w = 5)", "too_many_unnamed_arguments", None);
        expect_no_lint(
            "foo(v = 1, w = 2, x = 3, y = 4, z = 5)",
            "too_many_unnamed_arguments",
            None,
        );

        // Variadic functions are skipped by default.
        expect_no_lint("c(1, 2, 3, 4, 5)", "too_many_unnamed_arguments", None);
        expect_no_lint("paste(a, b, c, d, e)", "too_many_unnamed_arguments", None);
        expect_no_lint("paste0(a, b, c, d, e)", "too_many_unnamed_arguments", None);
        expect_no_lint(
            ".Call(C_foo, a, b, c, d)",
            "too_many_unnamed_arguments",
            None,
        );

        // The `...` forwarding argument is not counted as unnamed.
        expect_no_lint("foo(a, b, c, d, ...)", "too_many_unnamed_arguments", None);

        // Empty arguments are not counted as unnamed.
        expect_no_lint("foo(a, b, c, d, , )", "too_many_unnamed_arguments", None);
    }

    #[test]
    fn test_lint_too_many_unnamed_arguments() {
        assert_snapshot!(
            snapshot_lint("grepl(\"a\", x, TRUE, FALSE, TRUE)"),
            @r#"
        warning: too_many_unnamed_arguments
         --> <test>:1:1
          |
        1 | grepl("a", x, TRUE, FALSE, TRUE)
          | -------------------------------- Calling a function with 5 unnamed arguments can be hard to read and is prone to mistakes.
          |
          = help: Name the arguments to clarify what each value refers to.
        Found 1 error.
        "#
        );

        // Named arguments are not counted, only the unnamed ones.
        assert_snapshot!(
            snapshot_lint("foo(1, 2, 3, 4, 5, w = 6)"),
            @"
        warning: too_many_unnamed_arguments
         --> <test>:1:1
          |
        1 | foo(1, 2, 3, 4, 5, w = 6)
          | ------------------------- Calling a function with 5 unnamed arguments can be hard to read and is prone to mistakes.
          |
          = help: Name the arguments to clarify what each value refers to.
        Found 1 error.
        "
        );
    }

    #[test]
    fn test_too_many_unnamed_arguments_max_unnamed_args() {
        // Raising the threshold allows more unnamed arguments.
        let settings = settings_with_options(TooManyUnnamedArgumentsOptions {
            max_unnamed_args: Some(5),
            ..Default::default()
        });
        assert_snapshot!(
            snapshot_lint_with_settings("foo(1, 2, 3, 4, 5)", settings),
            @"All checks passed!"
        );

        // Lowering the threshold reports calls with a single unnamed argument.
        let settings = settings_with_options(TooManyUnnamedArgumentsOptions {
            max_unnamed_args: Some(0),
            ..Default::default()
        });
        assert_snapshot!(
            snapshot_lint_with_settings("foo(1)", settings),
            @"
        warning: too_many_unnamed_arguments
         --> <test>:1:1
          |
        1 | foo(1)
          | ------ Calling a function with 1 unnamed argument can be hard to read and is prone to mistakes.
          |
          = help: Name the arguments to clarify what each value refers to.
        Found 1 error.
        "
        );
    }

    #[test]
    fn test_too_many_unnamed_arguments_skipped_functions() {
        // Emptying the skip list makes `c()` lint again.
        let settings = settings_with_options(TooManyUnnamedArgumentsOptions {
            skipped_functions: Some(vec![]),
            ..Default::default()
        });
        assert_snapshot!(
            snapshot_lint_with_settings("c(1, 2, 3, 4, 5)", settings),
            @"
        warning: too_many_unnamed_arguments
         --> <test>:1:1
          |
        1 | c(1, 2, 3, 4, 5)
          | ---------------- Calling a function with 5 unnamed arguments can be hard to read and is prone to mistakes.
          |
          = help: Name the arguments to clarify what each value refers to.
        Found 1 error.
        "
        );

        // Entirely redefine the list of skipped functions.
        let settings = settings_with_options(TooManyUnnamedArgumentsOptions {
            skipped_functions: Some(vec!["foo".to_string()]),
            ..Default::default()
        });
        assert_snapshot!(
            snapshot_lint_with_settings("foo(1, 2, 3, 4, 5)\nc(1, 2, 3, 4, 5)", settings),
            @"
        warning: too_many_unnamed_arguments
         --> <test>:2:1
          |
        2 | c(1, 2, 3, 4, 5)
          | ---------------- Calling a function with 5 unnamed arguments can be hard to read and is prone to mistakes.
          |
          = help: Name the arguments to clarify what each value refers to.
        Found 1 error.
        "
        );

        // Extend the list of skipped functions.
        let settings = settings_with_options(TooManyUnnamedArgumentsOptions {
            extend_skipped_functions: Some(vec!["foo".to_string()]),
            ..Default::default()
        });
        expect_no_lint_with_settings(
            "foo(1, 2, 3, 4, 5)",
            "too_many_unnamed_arguments",
            None,
            settings,
        );
    }
}
