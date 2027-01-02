use crate::helpers::{CliTest, CommandExt};

#[test]
fn test_function_used_as_value_in_other_file() -> anyhow::Result<()> {
    let case = CliTest::package_with_files([
        (
            "R/callbacks.R",
            "passed <- function(x) 1\naliased <- function(x) 1\nby_name <- function(x) 1\n",
        ),
        (
            "R/use.R",
            "lapply(1:3, passed)\ng <- aliased\ndo.call(\"by_name\", list(1))\n",
        ),
    ])?;

    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument")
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
    // The package analysis reuses other data if `unused_object` runs.
    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument,unused_object")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_object
     --> R/use.R:2:1
      |
    2 | g <- aliased
      | - Object `g` is defined but never used.
      |


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );
    Ok(())
}

#[test]
fn test_function_not_used_as_value_in_other_file() -> anyhow::Result<()> {
    let case = CliTest::package_with_files([
        (
            "R/a.R",
            "called <- function(x) 1\nouter <- function() {\n  nested <- function(x) 1\n  nested(1)\n}\n",
        ),
        // `nested` can't be the function defined inside `outer()`.
        ("R/b.R", "called(1)\nlapply(1:3, nested)\n"),
        // Only the files in `R/` count.
        ("tests/testthat/test-a.R", "lapply(1:3, called)\n"),
    ])?;

    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_argument
     --> R/a.R:1:20
      |
    1 | called <- function(x) 1
      |                    - Argument `x` is never used.
      |

    warning: unused_argument
     --> R/a.R:3:22
      |
    3 |   nested <- function(x) 1
      |                      - Argument `x` is never used.
      |


    ── Summary ──────────────────────────────────────
    Found 2 errors.

    ----- stderr -----
    "
    );
    Ok(())
}

#[test]
fn test_scripts_do_not_share_values() -> anyhow::Result<()> {
    let case = CliTest::with_files([("a.R", "f <- function(x) 1\n"), ("b.R", "lapply(1:3, f)\n")])?;

    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_argument
     --> a.R:1:15
      |
    1 | f <- function(x) 1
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
fn test_s3_register_in_other_file() -> anyhow::Result<()> {
    let case = CliTest::package_with_files([
        (
            "R/methods.R",
            "filter.my_class <- function(.data, ..., .by) .data
filter.other <- function(.data, ..., .by) .data
",
        ),
        (
            "R/zzz.R",
            r#".onLoad <- function(libname, pkgname) {
  vctrs::s3_register("dplyr::filter", "my_class")
}
"#,
        ),
    ])?;

    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_argument
     --> R/methods.R:2:38
      |
    2 | filter.other <- function(.data, ..., .by) .data
      |                                      --- Argument `.by` is never used.
      |


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );

    // With `unused_object`, Jarl collects the registered methods in another
    // pass.
    insta::assert_snapshot!(
        case.command()
            .arg("check")
            .arg(".")
            .arg("--select")
            .arg("unused_argument,unused_object")
            .run()
            .normalize_os_executable_name(),
        @"

    success: false
    exit_code: 1
    ----- stdout -----
    warning: unused_argument
     --> R/methods.R:2:38
      |
    2 | filter.other <- function(.data, ..., .by) .data
      |                                      --- Argument `.by` is never used.
      |


    ── Summary ──────────────────────────────────────
    Found 1 error.

    ----- stderr -----
    "
    );
    Ok(())
}
