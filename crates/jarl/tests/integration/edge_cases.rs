use crate::helpers::{CliTest, CommandExt};

// This collects edge cases and runs them with all rules to ensure that we didn't
// fix just one particular rule but left errors in another one;

// https://github.com/etiennebacher/jarl/issues/416
#[test]
fn test_jarl_break_and_next_kw_as_call() -> anyhow::Result<()> {
    let case = CliTest::with_file(
        "test.R",
        "
for (i in 1:3) {
    break()
}
for (i in 1:3) {
    next()
}",
    )?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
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

// https://github.com/etiennebacher/jarl/issues/583
#[test]
fn test_jarl_supports_dots_call() -> anyhow::Result<()> {
    let case = CliTest::with_file(
        "test.R",
        r#"
f <- function(..., env) {
    substitute(...(), env = env)
}
f(mean, env = globalenv())
"#,
    )?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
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

// Regression test for a panic in r-source
#[test]
fn test_jarl_with_tabs_on_earlier_lines() -> anyhow::Result<()> {
    let case = CliTest::with_file("test.R", "\ta <- 1\n\tb <- 2\n\tc <- 3\n\tany(is.na(x))")?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: any_is_na
     --> test.R:4:2
      |
    4 |     any(is.na(x))
      |     ------------- `any(is.na(...))` is inefficient.
      |
      = help: Use `anyNA(...)` instead.


    ── Summary ──────────────────────────────────────
    Found 1 error.
    1 fixable with the `--fix` option.

    ----- stderr -----
    "
    );

    Ok(())
}

// Ensure dashes under violating code are correctly aligned with tabs
#[test]
fn test_jarl_with_tabs() -> anyhow::Result<()> {
    let case = CliTest::with_file("test.R", "\t\tany(is.na(x))")?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: any_is_na
     --> test.R:1:3
      |
    1 |         any(is.na(x))
      |         ------------- `any(is.na(...))` is inefficient.
      |
      = help: Use `anyNA(...)` instead.


    ── Summary ──────────────────────────────────────
    Found 1 error.
    1 fixable with the `--fix` option.

    ----- stderr -----
    "
    );

    Ok(())
}

// https://github.com/etiennebacher/jarl/pull/672
#[test]
fn test_multibyte_fix_offsets() -> anyhow::Result<()> {
    // The suppression fixes remove complete comment lines containing
    // multi-byte characters, while the later fixes must still use their
    // original byte offsets correctly.
    let case = CliTest::with_file(
        "test.R",
        r#"# jarl-ignore seq: 原因一
x <- 1
# jarl-ignore class_equals: 原因二
y <- 2

排序 <- 分数[order(分数)]
any(is.na("数据"))
"#,
    )?;

    let output = case
        .command()
        .arg("check")
        .arg(".")
        .arg("--fix")
        .arg("--allow-no-vcs")
        .run();

    assert!(output.status.success(), "jarl failed:\n{output}");
    assert_eq!(
        case.read_file("test.R")?,
        "x <- 1\ny <- 2\n\n排序 <- sort(分数)\nanyNA(\"数据\")\n"
    );

    Ok(())
}

// `...` and `..i` are selector kinds of `$`, `@`, `::` and `:::` on which no
// rule fires, so they must traverse silently. The identifier and string
// selectors are covered by the `true_false_symbol` and `quotes` unit tests.
#[test]
fn test_jarl_supports_dots_selectors() -> anyhow::Result<()> {
    let case = CliTest::with_file(
        "test.R",
        r#"
f <- function(...) {
    x$...
    x$..1
    x@...
    x@..1
    pkg::...
}
"#,
    )?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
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

// https://github.com/etiennebacher/jarl/pull/706#discussion_r3980503004
#[test]
fn test_unused_object_non_ascii_rmd() -> anyhow::Result<()> {
    let case = CliTest::with_file(
        "test.Rmd",
        r#"
---
format: html
---

```{r}
变量 <- 1
```

Value is `r 变量`.
"#,
    )?;

    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .run()
            .normalize_os_executable_name(),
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

// https://github.com/etiennebacher/jarl/issues/828
#[test]
fn test_syntax_errors_do_not_report_empty_file() -> anyhow::Result<()> {
    let case = CliTest::with_file("test.R", "1 +")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----

    ----- stderr -----
    error: Expected an expression but instead found the end of the file.
     --> test.R:1:4
      |
    1 | 1 +
      |    ^
      |
    "
    );

    let case = CliTest::with_file("test.R", "any(is.na(x))\n1 +")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 255
    ----- stdout -----
    warning: any_is_na
     --> test.R:1:1
      |
    1 | any(is.na(x))
      | ------------- `any(is.na(...))` is inefficient.
      |
      = help: Use `anyNA(...)` instead.


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    error: Expected an expression but instead found the end of the file.
     --> test.R:2:4
      |
    2 | 1 +
      |    ^
      |
    "
    );

    Ok(())
}

#[test]
fn test_empty_file_still_reports_empty_and_comment_only_files() -> anyhow::Result<()> {
    let case = CliTest::with_file("test.R", "")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: empty_file
     --> test.R:1:1
      |
    1 |
      | - This file is empty or only contains comments.
      |
      = help: Consider deleting the file.


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    let case = CliTest::with_file("test.R", "# just a comment")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: empty_file
     --> test.R:1:1
      |
    1 | # just a comment
      | - This file is empty or only contains comments.
      |
      = help: Consider deleting the file.


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    let case = CliTest::with_file("test.R", "\u{feff}")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: empty_file
     --> test.R:1:1
      |
    1 | ﻿
      | - This file is empty or only contains comments.
      |
      = help: Consider deleting the file.


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    let case = CliTest::with_file("test.R", "\u{feff}# comment")?;
    insta::assert_snapshot!(
        &mut case
            .command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("ALL")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: empty_file
     --> test.R:1:1
      |
    1 | ﻿# comment
      | - This file is empty or only contains comments.
      |
      = help: Consider deleting the file.


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    Ok(())
}
