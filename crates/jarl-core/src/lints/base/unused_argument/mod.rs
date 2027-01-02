pub(crate) mod options;
pub(crate) mod signature;
pub(crate) mod unused_argument;
mod usage_status;

#[cfg(test)]
mod tests {
    use crate::lints::base::unused_argument::options::{
        ResolvedUnusedArgumentOptions, UnusedArgumentOptions,
    };
    use crate::rule_options::ResolvedRuleOptions;
    use crate::settings::{LinterSettings, Settings};
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "unused_argument", None)
    }

    fn expect_no_lints(codes: &[&str]) {
        for code in codes {
            // Shown only if the check below fails.
            println!("{code}");
            expect_no_lint(code, "unused_argument", None);
        }
    }

    /// Build a `Settings` with custom `UnusedArgumentOptions`.
    fn settings_with_options(options: UnusedArgumentOptions) -> Settings {
        Settings {
            linter: LinterSettings {
                rule_options: ResolvedRuleOptions {
                    unused_argument: ResolvedUnusedArgumentOptions::resolve(Some(&options))
                        .unwrap(),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }

    #[test]
    fn test_no_lint_used() {
        expect_no_lints(&[
            "f <- function() 1",
            "f <- function(x) x",
            "f <- function(...) 1",
            "f <- function(`my x`) `my x`",
            "f <- function(x) x()",
            "f <- function(x) x$foo()",
            "f <- function(x) y ~ x",
            "f <- function(x) for (i in x) print(i)",
            "f <- function(x) on.exit(close(x))",
            "f <- function(x) function() x",
            "f <- function(x) local({ x })",
            "f <- function(x) deparse(substitute(x))",
            "f <- function(x) do.call('x', list())",
            "f <- function(x) glue::glue('{x}')",
            // Default values can read any other argument.
            "f <- function(x, y = x) y",
            "f <- function(x = y, y) x",
        ]);
    }

    #[test]
    fn test_no_lint_modified() {
        expect_no_lints(&[
            "f <- function(x) { x <- x + 1; x }",
            "f <- function(x) { x$a <- 1; x }",
            "f <- function(x) { x@a <- 1; x }",
            "f <- function(x) { x[1] <- 1; x }",
            "f <- function(x) { names(x) <- 'a'; x }",
            "f <- function(x) { x %<>% g() }",
            "f <- function(x) { if (a) x <- 1; x }",
            "f <- function(x) { if (missing(x)) x <- 1; x }",
            "f <- function(x) { cond || (x <- 2); x }",
            "f <- function(x) { while (x > 1) x <- x - 1 }",
            "f <- function(x) { g <- function() x; x <- 2; g() }",
            // Only one branch overwrites the argument.
            "f <- function(op, y) switch(op, a = y <- 1, b = y)",
        ]);
    }

    #[test]
    fn test_no_lint_tidy_eval() {
        expect_no_lints(&[
            "f <- function(x) dplyr::filter(df, {{ x }})",
            "f <- function(x) dplyr::filter(df, a == !!x)",
            "f <- function(x) dplyr::filter(df, a == .env$x)",
            "f <- function(x) rlang::enquo(x)",
        ]);
    }

    #[test]
    fn test_no_lint_unsure() {
        expect_no_lints(&[
            "f <- function(x) match.call()",
            "f <- function(x) base::match.call()",
            "f <- function(x, call = match.call()) call",
            "f <- function(x) as.list(environment())",
            "f <- function(x) rlang::current_env()",
            "f <- function(x) UseMethod('f')",
            "f <- function(x) S7::S7_dispatch()",
            "f <- function(x) lapply(nms, function(n) get(n))",
            "f <- function(x) quote(x + 1)",
            "f <- function(x) bquote(x + 1)",
            "f <- function(x) expression(x)",
            "f <- function(x) { e <- rlang::expr(x + 1); g(e) }",
        ]);
    }

    #[test]
    fn test_no_lint_imposed_signature() {
        expect_no_lints(&[
            // Not assigned to a name
            "lapply(1:3, function(i) 1)",
            "tryCatch(f(), error = function(e) NULL)",
            "list(f = function(x) 1)",
            "x$f <- function(x) 1",
            // Passed to another function
            "f <- function(i) 1\nlapply(1:3, f)",
            "f <- function(e) 1\ntryCatch(g(), error = f)",
            // Used as a value
            "f <- function(i) 1\ng <- f",
            "f <- function(i) 1\nx$callback <- f",
            "f <- function(i) 1\ng <- if (a) f else h",
            "f <- function(i) 1\ng <- function(callback = f) callback(1)",
            "f <- function(i) 1\ndo.call('f', list(1))",
            "f <- function(i) 1\ndo.call(what = 'f', list(1))",
            "g <- function() {\n  f <- function(i) 1\n  f\n}",
            // S3 methods
            "print.foo <- function(x, ...) cat('foo')",
            "as.data.frame.foo <- function(x, row.names) 1",
            "`[.foo` <- function(x, i) 1",
            "`$<-.foo` <- function(x, name, value) x",
            "Ops.foo <- function(e1, e2) 1",
            "bar <- function(x) UseMethod('bar')\nbar.foo <- function(x) 1",
            // Package hooks
            ".onLoad <- function(libname, pkgname) 1",
        ]);
    }

    #[test]
    fn test_s3_register() {
        expect_no_lints(&[
            "
filter.foo <- function(.data, ..., .by) .data
.onLoad <- function(libname, pkgname) {
  s3_register('dplyr::filter', 'foo')
}",
            "
filter.foo <- function(.data, ..., .by) .data
vctrs::s3_register('dplyr::filter', 'foo', method = NULL)",
            // The method is passed by name, so it is used as a value.
            "
impl <- function(.data, ..., .by) .data
s3_register('dplyr::filter', 'foo', impl)",
        ]);
        // Another class is registered.
        assert_snapshot!(snapshot_lint("
filter.foo <- function(.data, ..., .by) .data
s3_register('dplyr::filter', 'bar')"), @"
        warning: unused_argument
         --> <test>:2:36
          |
        2 | filter.foo <- function(.data, ..., .by) .data
          |                                    --- Argument `.by` is never used.
          |
        Found 1 error.
        ");
        // The call passes its own method, so it doesn't look up `filter.foo`.
        assert_snapshot!(snapshot_lint("
filter.foo <- function(.data, ..., .by) .data
s3_register('dplyr::filter', 'foo', impl)"), @"
        warning: unused_argument
         --> <test>:2:36
          |
        2 | filter.foo <- function(.data, ..., .by) .data
          |                                    --- Argument `.by` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_no_lint_placeholder() {
        expect_no_lints(&[
            "f <- function(x) {}",
            "f <- function(x) NULL",
            "f <- function(x) { NULL }",
            "f <- function(x) stop('Not implemented')",
            "f <- function(x) { rlang::abort('Not implemented') }",
            "f <- function(x) lifecycle::deprecate_stop('1.0.0', 'f()')",
        ]);
    }

    #[test]
    fn test_defunct() {
        expect_no_lints(&[
            "f <- function(x) .Defunct('g')",
            "f <- function(x) {\n  msg <- 'Removed.'\n  .Defunct(msg = msg)\n}",
            "f <- function(x) {\n  base::.Defunct('g')\n  invisible(NULL)\n}",
        ]);
        // The function still works in some cases
        assert_snapshot!(snapshot_lint("f <- function(x, y) {\n  if (y) .Defunct('g')\n  1\n}"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x, y) {
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // `.Defunct()` is only called in a nested function
        assert_snapshot!(snapshot_lint("f <- function(x) {\n  g <- function() { .Defunct('h') }\n  g\n}"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) {
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_unused() {
        assert_snapshot!(snapshot_lint("add <- function(x, y, na.rm = FALSE) {\n  x + y\n}"), @"
        warning: unused_argument
         --> <test>:1:23
          |
        1 | add <- function(x, y, na.rm = FALSE) {
          |                       ----- Argument `na.rm` is never used.
          |
        Found 1 error.
        ");
        // Several arguments
        assert_snapshot!(snapshot_lint("f = \\(x, y) 1"), @r"
        warning: unused_argument
         --> <test>:1:7
          |
        1 | f = \(x, y) 1
          |       - Argument `x` is never used.
          |
        warning: unused_argument
         --> <test>:1:10
          |
        1 | f = \(x, y) 1
          |          - Argument `y` is never used.
          |
        Found 2 errors.
        ");
        assert_snapshot!(snapshot_lint("`f<-` <- function(x, value) x"), @"
        warning: unused_argument
         --> <test>:1:22
          |
        1 | `f<-` <- function(x, value) x
          |                      ----- Argument `value` is never used.
          |
        Found 1 error.
        ");
        // The default of `y` reads `x`, but nothing reads `y`.
        assert_snapshot!(snapshot_lint("f <- function(x, y = x) 1"), @"
        warning: unused_argument
         --> <test>:1:18
          |
        1 | f <- function(x, y = x) 1
          |                  - Argument `y` is never used.
          |
        Found 1 error.
        ");
        // Not an S3 method
        assert_snapshot!(snapshot_lint("my.fun <- function(x) 1"), @"
        warning: unused_argument
         --> <test>:1:20
          |
        1 | my.fun <- function(x) 1
          |                    - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // Nested function
        assert_snapshot!(snapshot_lint("f <- function(x) {\n  g <- function(y) x\n  g(1)\n}"), @"
        warning: unused_argument
         --> <test>:2:17
          |
        2 |   g <- function(y) x
          |                 - Argument `y` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_not_used_as_value() {
        // Only called
        assert_snapshot!(snapshot_lint("f <- function(x) 1\nf(1)\n1 %>% f"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 1
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // Names that don't refer to the function
        assert_snapshot!(snapshot_lint("f <- function(x) 1\ng(f = 1)\ny$f\npkg::f"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 1
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // `f` is a parameter or a local variable of `g()`.
        assert_snapshot!(snapshot_lint("f <- function(x) 1\ng <- function(f) lapply(1, f)"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 1
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- function(x) 1\ng <- function() {\n  f <- 1\n  print(f)\n}"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 1
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // Only the name given to `do.call()` refers to a function.
        assert_snapshot!(snapshot_lint("f <- function(x) 1\ng('f')\ndo.call(g, 'f')"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 1
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_same_name_is_not_a_read() {
        assert_snapshot!(snapshot_lint("f <- function(x) g(x = 1)"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) g(x = 1)
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- function(x) df$x"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) df$x
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- function(x) x::y"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) x::y
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- function(x) function(x) x"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) function(x) x
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f <- function(x) 'x'"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) 'x'
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_overwritten() {
        assert_snapshot!(snapshot_lint("f <- function(x) {\n  x <- 1\n  x\n}"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) {
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
        // This writes another `x`.
        assert_snapshot!(snapshot_lint("f <- function(x) {\n  x <<- 1\n}"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) {
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_environment_of_other_function() {
        assert_snapshot!(snapshot_lint("f <- function(x) environment(g)"), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) environment(g)
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");
    }

    #[test]
    fn test_capturing_functions() {
        let code = "f <- function(x) capture_args()\ng <- function(x) match.call()";
        assert_snapshot!(snapshot_lint(code), @"
        warning: unused_argument
         --> <test>:1:15
          |
        1 | f <- function(x) capture_args()
          |               - Argument `x` is never used.
          |
        Found 1 error.
        ");

        let extended = settings_with_options(UnusedArgumentOptions {
            capturing_functions: None,
            extend_capturing_functions: Some(vec!["capture_args".to_string()]),
        });
        expect_no_lint_with_settings(code, "unused_argument", None, extended.clone());
        expect_no_lint_with_settings(
            "f <- function(x) pkg::capture_args()",
            "unused_argument",
            None,
            extended,
        );

        let replaced = settings_with_options(UnusedArgumentOptions {
            capturing_functions: Some(vec!["capture_args".to_string()]),
            extend_capturing_functions: None,
        });
        assert_snapshot!(
            format_diagnostics_with_settings(code, "unused_argument", None, Some(replaced)),
            @"
        warning: unused_argument
         --> <test>:2:15
          |
        2 | g <- function(x) match.call()
          |               - Argument `x` is never used.
          |
        Found 1 error.
        "
        );
    }
}
