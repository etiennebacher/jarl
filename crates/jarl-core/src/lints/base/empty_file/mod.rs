pub(crate) mod empty_file;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "empty_file", None)
    }

    #[test]
    fn test_lint_empty_file() {
        // Case 1: zero-byte file
        assert_snapshot!(snapshot_lint(""), @"
        warning: empty_file
         --> <test>:1:1
          |
        1 |
          | - This file is empty or only contains comments.
          |
          = help: Consider deleting the file.
        Found 1 error.
        ");

        // Case 2: whitespace only
        assert_snapshot!(snapshot_lint("   \n\n   \n"), @"
        warning: empty_file
         --> <test>:1:1
          |
        1 |    
          | - This file is empty or only contains comments.
          |
          = help: Consider deleting the file.
        Found 1 error.
        ");

        // Case 3: comments only (loose definition)
        assert_snapshot!(snapshot_lint("# just a comment"), @"
        warning: empty_file
         --> <test>:1:1
          |
        1 | # just a comment
          | - This file is empty or only contains comments.
          |
          = help: Consider deleting the file.
        Found 1 error.
        ");

        // Case 4: mixed whitespace + plain comments
        assert_snapshot!(snapshot_lint("\n  # a note\n\n"), @"
        warning: empty_file
         --> <test>:1:1
          |
        1 |
          | - This file is empty or only contains comments.
          |
          = help: Consider deleting the file.
        Found 1 error.
        ");
    }

    #[test]
    fn test_no_lint_empty_file() {
        // Any expression means the file is not empty
        expect_no_lint("x <- 1", "empty_file", None);

        // Comments alongside real code don't count as empty
        expect_no_lint("# header\nx <- 1", "empty_file", None);

        // Even a bare literal is content
        expect_no_lint("NULL", "empty_file", None);

        // Whitespace around a single expression is fine
        expect_no_lint("\n\n  x <- 1  \n\n", "empty_file", None);

        // A single jarl-ignore comment suppresses the lint
        expect_no_lint(
            "# jarl-ignore empty_file: this is on purpose",
            "empty_file",
            None,
        );

        // jarl-ignore alongside other comments still suppresses the lint
        expect_no_lint(
            "# jarl-ignore empty_file: this is on purpose\n\n# hello\n# there",
            "empty_file",
            None,
        );

        // Roxygen-only file (e.g. man-roxygen/ template) is allowed
        expect_no_lint("#' @keywords internal", "empty_file", None);

        // Multi-line roxygen-only file is allowed
        expect_no_lint("#' some doc\n#' more docs", "empty_file", None);

        // Mixed roxygen + plain comments is allowed (any `#'` exempts the file)
        expect_no_lint("#' some doc\n# plain comment", "empty_file", None);

        // Mixed plain comments + roxygen
        expect_no_lint("# some\n#' comment", "empty_file", None);

        // Indented roxygen comments are still recognised
        expect_no_lint("  #' indented roxygen", "empty_file", None);
    }

    #[test]
    fn test_no_lint_empty_file_on_syntax_errors() {
        use crate::check::check_contents;
        use crate::config::{ArgsConfig, build_config};
        use crate::error::ParseError;
        use crate::rule_set::Rule;

        let dir = tempfile::tempdir().expect("create tempdir");
        let path = dir.path().join("test.R");

        let make_config = |select: &str| {
            let args = ArgsConfig {
                files: vec![path.clone()],
                fix: false,
                unsafe_fixes: false,
                fix_only: false,
                select: select.to_string(),
                extend_select: String::new(),
                ignore: String::new(),
                min_r_version: None,
                allow_dirty: false,
                allow_no_vcs: true,
            };
            build_config(&args, None, vec![path.clone()]).expect("build config")
        };

        let cases = [
            "1 +",
            ";",
            ";;",
            ")",
            "function(",
            "# comment
1 +",
            "# comment
;",
        ];

        for code in cases {
            let err = check_contents(code, &path, make_config("empty_file"))
                .expect_err("expected parse error");
            let parse_error = err
                .downcast::<ParseError>()
                .expect("expected ParseError for invalid syntax");
            assert!(
                !parse_error.syntax_errors.is_empty(),
                "expected syntax errors for `{code}`"
            );
            assert!(
                parse_error.diagnostics.is_empty(),
                "expected no empty_file diagnostic for `{code}`, got {:?}",
                parse_error.diagnostics
            );
        }

        // Valid code alongside a syntax error still reports its own lint,
        // without adding `empty_file`.
        let code = "any(is.na(x))
1 +";
        let err = check_contents(code, &path, make_config("empty_file,any_is_na"))
            .expect_err("expected parse error");
        let parse_error = err.downcast::<ParseError>().expect("expected ParseError");
        assert!(
            parse_error
                .diagnostics
                .iter()
                .any(|d| d.message.rule == Rule::AnyIsNa),
            "expected any_is_na diagnostic, got {:?}",
            parse_error.diagnostics
        );
        assert!(
            parse_error
                .diagnostics
                .iter()
                .all(|d| d.message.rule != Rule::EmptyFile),
            "did not expect empty_file diagnostic, got {:?}",
            parse_error.diagnostics
        );
    }

    #[test]
    fn test_empty_file_token_boundary() {
        use super::empty_file::empty_file;
        use air_r_parser::RParserOptions;

        for code in ["1 +", ";", ")"] {
            let parsed = air_r_parser::parse(code, RParserOptions::default());
            assert!(
                empty_file(&[], &parsed.syntax()).is_none(),
                "expected no empty_file diagnostic for non-comment tokens in `{code}`"
            );
        }

        for code in ["", "# just a comment", "\u{feff}", "\u{feff}# comment"] {
            let parsed = air_r_parser::parse(code, RParserOptions::default());
            assert!(
                empty_file(&[], &parsed.syntax()).is_some(),
                "expected empty_file diagnostic for `{code}`"
            );
        }
    }
}
