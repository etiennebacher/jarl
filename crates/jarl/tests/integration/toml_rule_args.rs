use crate::helpers::{CliTest, CommandExt};

// assignment ----------------------------------------

#[test]
fn test_assignment_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.assignment]
unknown-option = "foo"
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 1
      |
    3 | unknown-option = "foo"
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `operator`
    "#
    );

    Ok(())
}

// cyclomatic_complexity ----------------------------------------

#[test]
fn test_cyclomatic_complexity_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.cyclomatic_complexity]
unknown-option = 3
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 1
      |
    3 | unknown-option = 3
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `max-complexity`
    "
    );

    Ok(())
}

#[test]
fn test_cyclomatic_complexity_wrong_type() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.cyclomatic_complexity]
max-complexity = "a"
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 18
      |
    3 | max-complexity = "a"
      |                  ^^^
    invalid type: string "a", expected usize
    "#
    );

    Ok(())
}

#[test]
fn test_cyclomatic_complexity_zero_maximum_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.cyclomatic_complexity]
max-complexity = 0
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    `max-complexity` in `[lint.cyclomatic_complexity]` must be at least 1.
    "
    );

    Ok(())
}

// duplicated_arguments ----------------------------------------

#[test]
fn test_duplicated_arguments_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.duplicated_arguments]
skipped-functions = ["list"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "list(a = 1, a = 2)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.duplicated_arguments]`.
    "
    );

    Ok(())
}

#[test]
fn test_duplicated_arguments_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.duplicated_arguments]
unknown-option = ["list"]
"#,
        ),
        ("test.R", "list(a = 1, a = 2)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["list"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions` or `extend-skipped-functions`
    "#
    );

    Ok(())
}

// if_not_else ----------------------------------------

#[test]
fn test_if_not_else_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.if_not_else]
skipped-functions = ["is.null"]
extend-skipped-functions = ["is.data.frame"]
"#,
        ),
        ("test.R", "if (!A) x else y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.if_not_else]`.
    "
    );

    Ok(())
}

#[test]
fn test_if_not_else_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.if_not_else]
unknown-option = ["is.null"]
"#,
        ),
        ("test.R", "if (!A) x else y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["is.null"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions` or `extend-skipped-functions`
    "#
    );

    Ok(())
}

// if_switch ----------------------------------------

#[test]
fn test_if_switch_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.if_switch]
unknown-option = 3
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 1
      |
    3 | unknown-option = 3
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `max-branches`
    "
    );

    Ok(())
}

#[test]
fn test_if_switch_wrong_type() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.if_switch]
max-branches = "a"
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 16
      |
    3 | max-branches = "a"
      |                ^^^
    invalid type: string "a", expected usize
    "#
    );

    Ok(())
}

#[test]
fn test_if_switch_max_branches_below_two_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.if_switch]
max-branches = 1
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    `max-branches` in `[lint.if_switch]` must be at least 2.
    "
    );

    Ok(())
}

#[test]
fn test_if_switch_max_branches_changes_reporting() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
select = ["if_switch"]

[lint.if_switch]
max-branches = 2
"#,
        ),
        ("test.R", "if (x == 'a') 1 else if (x == 'b') 2"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: if_switch
     --> test.R:1:1
      |
    1 | if (x == 'a') 1 else if (x == 'b') 2
      | ------------------------------------ Repeated `if`/`else if` equality tests on the same value.
      |
      = help: Use `switch()` instead.


    ── Summary ──────────────────────────────────────
    Found 1 error.
    1 fix is available with the `--fix --unsafe-fixes` option.

    ----- stderr -----
    "
    );

    Ok(())
}

#[test]
fn test_if_switch_max_branches_not_reached() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
select = ["if_switch"]

[lint.if_switch]
max-branches = 4
"#,
        ),
        (
            "test.R",
            "if (x == 'a') 1 else if (x == 'b') 2 else if (x == 'c') 3",
        ),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: true
    exit_code: 0
    ----- stdout -----
    ── Summary ──────────────────────────────────────
    All checks passed!

    ----- stderr -----
    "
    );

    Ok(())
}

// implicit_assignment ----------------------------------------

#[test]
fn test_implicit_assignment_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.implicit_assignment]
skipped-functions = ["list"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "list(a = 1, a = 2)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.implicit_assignment]`.
    "
    );

    Ok(())
}

#[test]
fn test_implicit_assignment_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.implicit_assignment]
unknown-option = ["list"]
"#,
        ),
        ("test.R", "list(a = 1, a = 2)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["list"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions` or `extend-skipped-functions`
    "#
    );

    Ok(())
}

// true_false_symbol ----------------------------------------

#[test]
fn test_true_false_symbol_wrong_type() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.true_false_symbol]
skipped-functions = 1
"#,
        ),
        ("test.R", "foo(T)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 21
      |
    5 | skipped-functions = 1
      |                     ^
    invalid type: integer `1`, expected a sequence
    "
    );

    Ok(())
}

#[test]
fn test_true_false_symbol_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.true_false_symbol]
unknown-option = ["list"]
"#,
        ),
        ("test.R", "foo(T)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["list"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions`
    "#
    );

    Ok(())
}

// missing_argument ----------------------------------------

#[test]
fn test_missing_argument_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.missing_argument]
skipped-functions = ["list"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "list(a = 1, a = 2)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.missing_argument]`.
    "
    );

    Ok(())
}

// nested_pipe ----------------------------------------

#[test]
fn test_nested_pipe_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.nested_pipe]
skipped-functions = ["try"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "print(a %>% b())"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.nested_pipe]`.
    "
    );

    Ok(())
}

#[test]
fn test_nested_pipe_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.nested_pipe]
unknown-option = ["try"]
"#,
        ),
        ("test.R", "print(a %>% b())"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["try"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions` or `extend-skipped-functions`
    "#
    );

    Ok(())
}

// pipe_consistency ----------------------------------------

#[test]
fn test_pipe_consistency_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.pipe_consistency]
unknown-option = "x"
"#,
        ),
        ("test.R", "1 + 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = "x"
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `pipe`
    "#
    );

    Ok(())
}

#[test]
fn test_pipe_consistency_invalid_quote_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
extend-select = ["pipe_consistency"]

[lint.pipe_consistency]
pipe = "foo"
"#,
        ),
        ("test.R", "1 + 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Invalid value for `pipe` in `[lint.pipe_consistency]`: "foo". Expected "|>" or "%>%".
    "#
    );

    Ok(())
}

// too_many_unnamed_arguments ----------------------------------------

#[test]
fn test_too_many_unnamed_arguments_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.too_many_unnamed_arguments]
unknown-option = 2
"#,
        ),
        ("test.R", "foo(1, 2, 3)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = 2
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected one of `max-unnamed-args`, `skipped-functions`, `extend-skipped-functions`
    "
    );

    Ok(())
}

#[test]
fn test_too_many_unnamed_arguments_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.too_many_unnamed_arguments]
skipped-functions = ["c"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "foo(1, 2, 3)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.too_many_unnamed_arguments]`.
    "
    );

    Ok(())
}

#[test]
fn test_too_many_unnamed_arguments_wrong_type() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.too_many_unnamed_arguments]
max-unnamed-args = "foo"
"#,
        ),
        ("test.R", "foo(1, 2, 3)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 20
      |
    5 | max-unnamed-args = "foo"
      |                    ^^^^^
    invalid type: string "foo", expected usize
    "#
    );

    Ok(())
}

#[test]
fn test_too_many_unnamed_arguments_negative_value_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.too_many_unnamed_arguments]
max-unnamed-args = -1
"#,
        ),
        ("test.R", "foo(1, 2, 3)"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 20
      |
    5 | max-unnamed-args = -1
      |                    ^^
    invalid value: integer `-1`, expected usize
    "#
    );

    Ok(())
}

// undesirable_operator ----------------------------------------

#[test]
fn test_undesirable_operator_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.undesirable_operator]
unknown-option = ["$"]
"#,
        ),
        ("test.R", "x + 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["$"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `operators` or `extend-operators`
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_cannot_replace_and_extend() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.undesirable_operator]
operators = ["$"]
extend-operators = ["@"]
"#,
        ),
        ("test.R", "x + 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `operators` and `extend-operators` in `[lint.undesirable_operator]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_unquoted_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ foo = "Use another operator." }]
"#,
        ),
        ("test.R", "x %in% y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `foo` in `extend-operators` of `[lint.undesirable_operator]` must be quoted. Use `"foo"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_unquoted_name_in_operators_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
operators = [{ foo = "Use another operator." }]
"#,
        ),
        ("test.R", "x %in% y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `foo` in `operators` of `[lint.undesirable_operator]` must be quoted. Use `"foo"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_non_string_message_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ "$" = 1 }]
"#,
        ),
        ("test.R", "x$name"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Message for `$` in `[lint.undesirable_operator]` must be a string.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_boolean_message_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ "$" = true }]
"#,
        ),
        ("test.R", "x$name"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Message for `$` in `[lint.undesirable_operator]` must be a string.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_empty_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ "" = "Use another operator." }]
"#,
        ),
        ("test.R", "x %in% y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Operator name cannot be empty in `[lint.undesirable_operator]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_whitespace_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ "  %in%  " = "Use another operator." }]
"#,
        ),
        ("test.R", "x %in% y"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Operator name `  %in%  ` cannot have leading or trailing whitespace in `[lint.undesirable_operator]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_operator_empty_message_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_operator]
extend-operators = [{ "$" = "  " }]
"#,
        ),
        ("test.R", "x$name"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Message for `$` in `[lint.undesirable_operator]` cannot be empty.
    "#
    );

    Ok(())
}

// quotes ----------------------------------------

#[test]
fn test_quotes_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.quotes]
unknown-option = "x"
"#,
        ),
        ("test.R", "'x'"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = "x"
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `quote`
    "#
    );

    Ok(())
}

#[test]
fn test_quotes_invalid_quote_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
extend-select = ["quotes"]

[lint.quotes]
quote = "foo"
"#,
        ),
        ("test.R", "'x'"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Invalid value for `quote` in `[lint.quotes]`: "foo". Expected "double" or "single".
    "#
    );

    Ok(())
}

// undesirable_function ----------------------------------------

#[test]
fn test_undesirable_function_both_functions_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
functions = ["setwd"]
extend-functions = ["sprintf"]
"#,
        ),
        ("test.R", "setwd(\"data\")"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `functions` and `extend-functions` in `[lint.undesirable_function]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
unknown-option = ["setwd"]
"#,
        ),
        ("test.R", "setwd(\"data\")"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 3, column 1
      |
    3 | unknown-option = ["setwd"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `functions` or `extend-functions`
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_unquoted_numeric_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ 1 = 'Use here::here().' }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `1` in `extend-functions` of `[lint.undesirable_function]` must be quoted. Use `"1"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_unquoted_boolean_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ true = 'Use here::here().' }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `true` in `extend-functions` of `[lint.undesirable_function]` must be quoted. Use `"true"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_unquoted_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ setwd = 'Use here::here().' }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `setwd` in `extend-functions` of `[lint.undesirable_function]` must be quoted. Use `"setwd"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_unquoted_name_in_functions_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
functions = [{ setwd = 'Use here::here().' }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Key `setwd` in `functions` of `[lint.undesirable_function]` must be quoted. Use `"setwd"` instead.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_numeric_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "1" = "Use here::here()." }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Function name `1` must be a valid R identifier or use the form `package::name` in `[lint.undesirable_function]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_boolean_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "true" = "Use here::here()." }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Function name `true` must be a valid R identifier or use the form `package::name` in `[lint.undesirable_function]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_numeric_suggestion_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "setwd" = 1 }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Suggestion for `setwd` in `[lint.undesirable_function]` must be a string.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_boolean_suggestion_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "setwd" = true }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Suggestion for `setwd` in `[lint.undesirable_function]` must be a string.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_empty_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "" = true }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Function name cannot be empty in `[lint.undesirable_function]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_whitespace_name_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint.undesirable_function]
extend-functions = [{ "  setwd  " = true }]
"#,
        ),
        ("test.R", "setwd()"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Function name `  setwd  ` cannot have leading or trailing whitespace in `[lint.undesirable_function]`.
    "#
    );

    Ok(())
}

#[test]
fn test_undesirable_function_quoted_names() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
select = ["undesirable_function"]

[lint.undesirable_function]
extend-functions = [
    { "setwd" = "Use here::here()." },
    { 'base::setwd' = "Use here::here()." },
    "sprintf",
]
"#,
        ),
        ("test.R", "setwd()\nbase::setwd()\nsprintf()\n"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: undesirable_function
     --> test.R:1:1
      |
    1 | setwd()
      | ------- `setwd()` is listed as an undesirable function.
      |
      = help: Use here::here().

    warning: undesirable_function
     --> test.R:2:1
      |
    2 | base::setwd()
      | ------------- `base::setwd()` is listed as an undesirable function.
      |
      = help: Use here::here().

    warning: undesirable_function
     --> test.R:3:1
      |
    3 | sprintf()
      | --------- `sprintf()` is listed as an undesirable function.
      |


    ── Summary ──────────────────────────────────────
    Found 3 errors.

    ----- stderr -----
    "#
    );

    Ok(())
}

// unreachable_code ----------------------------------------

#[test]
fn test_unreachable_code_both_stopping_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.unreachable_code]
stopping-functions = ["stop"]
extend-stopping-functions = ["my_stop"]
"#,
        ),
        (
            "test.R",
            r#"
foo <- function() {
  stop("error")
  1 + 1
}
"#,
        ),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `stopping-functions` and `extend-stopping-functions` in `[lint.unreachable_code]`.
    "
    );

    Ok(())
}

// unused_argument ----------------------------------------

#[test]
fn test_unused_argument_extend_capturing_functions() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]
select = ["unused_argument"]

[lint.unused_argument]
extend-capturing-functions = ["capture_args"]
"#,
        ),
        (
            "test.R",
            "f <- function(x) capture_args()\ng <- function(x) 1",
        ),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_argument
     --> test.R:2:15
      |
    2 | g <- function(x) 1
      |               - Argument `x` is never used.
      |


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    Ok(())
}

#[test]
fn test_unused_argument_both_base_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.unused_argument]
capturing-functions = ["foo"]
extend-capturing-functions = ["bar"]
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `capturing-functions` and `extend-capturing-functions` in `[lint.unused_argument]`.
    "
    );

    Ok(())
}

// unused_object ----------------------------------------

#[test]
fn test_unused_object_both_skipped_and_extend_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.unused_object]
skipped-functions = ["try"]
extend-skipped-functions = ["my_fun"]
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Invalid configuration in [TEMP_DIR]/jarl.toml:
    Cannot specify both `skipped-functions` and `extend-skipped-functions` in `[lint.unused_object]`.
    "
    );

    Ok(())
}

#[test]
fn test_unused_object_unknown_field_is_error() -> anyhow::Result<()> {
    let case = CliTest::with_files([
        (
            "jarl.toml",
            r#"
[lint]

[lint.unused_object]
unknown-option = ["try"]
"#,
        ),
        ("test.R", "x <- 1"),
    ])?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name()
            .normalize_temp_paths(),
        @r#"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    jarl failed
      Cause: Failed to parse [TEMP_DIR]/jarl.toml:
    TOML parse error at line 5, column 1
      |
    5 | unknown-option = ["try"]
      | ^^^^^^^^^^^^^^
    unknown field `unknown-option`, expected `skipped-functions` or `extend-skipped-functions`
    "#
    );

    Ok(())
}
