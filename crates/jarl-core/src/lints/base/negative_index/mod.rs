mod index_value;
pub(crate) mod negative_index;
mod reference_status;
mod syntax;
mod writes;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "negative_index", None)
    }

    #[test]
    fn test_no_lint_negative_index() {
        for code in [
            // Literals include nested parentheses and literal-only c() calls.
            "x[((-((1))))]",
            "x[-2L]",
            "x[-1i]",
            "x[-Inf]",
            "x[-NaN]",
            "x[-TRUE]",
            "x[-NULL]",
            "x[-\"text\"]",
            "x[-base::c(-1, c(-2, 3))]",
            "x[-c(1, idx)]",
            "x[-c(idx, 1)]",
            "x[-c(1, which(x == 99))]",
            "x[-c(idx, c(1, 2))]",
            "x[-c(idx, 1:3)]",
            "x[-c(idx, 0:1)]",
            "x[-c(idx, 2 * 3)]",
            // Constant arithmetic is evaluated.
            "x[-(2 * 3)]",
            "x[-(1 + 2)]",
            "x[-(3 - 1L)]",
            "x[-(4 / 2)]",
            "x[-2 ^ 3]",
            "x[-2 ** 3]",
            "x[-(5 %% 2)]",
            "x[-(5 %/% 2)]",
            "x[-((2 + 3) * +4)]",
            "x[-c(-2 * 3, -(4 / 2))]",
            "x[-(1:3)]",
            "x[-(1:n)]",
            "df[-(1:5), ]",
            // The length or dimension matches the object and position being subsetted.
            "x[-length(x)]",
            "(x)[-(base::length(x = (`x`)))]",
            "df[-nrow(df), , drop = FALSE]",
            "df[-base::NROW(df), ]",
            "df[, -ncol(df)]",
            "df[-ncol(df)]",
            "df[-base::NCOL(x = df)]",
            "x[-n()]",
            "df |> summarise(val = x[-dplyr::n()])",
            "dt[-.N]",
            "dt[-.N, ]",
            "dt[, x[-.N]]",
            // A minus inside a call or another operator is not a top-level negation.
            "x[head(idx, -1)]",
            "x[head(-idx, 1)]",
            "x[c(-1, -idx)]",
            "x[-2 * 3]",
            "x[-1 * idx]",
            "x[idx > -limit]",
            "x[!(-idx)]",
            "x[(-idx)[1]]",
            "x[, ]",
            "x[1 - idx]",
            "x[+idx]",
            "x[\"-idx\"]",
            "x[`-idx`]",
            "x[ # -idx\n idx]",
            "-x[idx]",
            "x[[-idx]]",
            "x[y[[-idx]]]",
            "x[f(function() -idx)]",
            "dt[x, roll = -tol]",
            "# jarl-ignore negative_index: index is known to be nonempty\nx[-idx]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_for_loops() {
        for code in [
            "for (i in seq_along(x)) x[-i]",
            "for (i in base::seq_len(nrow(df))) df[-i, ]",
            "for (i in which(cond)) x[-i]",
            "for (i in 1:10) x[-i]",
            "for (i in seq_along(x)) { x[-i]; i <- integer() }",
            // Apply functions pass the indices to the first parameter one at a time.
            "sapply(seq_along(x), function(i) x[-i])",
            "vapply(seq_along(x), \\(i) sum(x[-i]), numeric(1))",
            "lapply(FUN = function(i) x[-i], X = 1:3)",
            "purrr::map(seq_len(n), function(i) x[-i])",
            "map_dbl(which(cond), function(i) { y <- x[-i]; i <- 0; y })",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_conditions() {
        for code in [
            // Length checks, scalar comparisons, and the selected branch establish nonemptiness.
            "if (length(idx) > 0) x[-idx]",
            "if (base::length(x = idx) >= 1L) x[-idx]",
            "if (0 < length(idx)) x[-idx]",
            "if (length(idx) != 0) x[-idx]",
            "if (!((length(idx) == 0))) x[-((idx))]",
            "if (length(idx) == 0) NULL else x[-idx]",
            "if (idx > 0) x[-idx]",
            "if (idx != 0) x[-idx]",
            "if (idx != 0) { if (idx >= 0) x[-idx] }",
            "if (idx < 0) x[-idx]",
            "if (n <= 1) NULL else x[-n]",
            "if (length(idx) > -1) NULL else x[-idx]",
            "if (length(idx) > +(0)) x[-idx]",
            "if (length(idx) > -(0)) x[-idx]",
            // One conjunct suffices, but both alternatives must exclude an empty index.
            "if (length(idx) > 0 && verbose) x[-idx]",
            "if (verbose && length(idx) > 0) x[-idx]",
            "if (length(idx) == 0 || verbose) NULL else x[-idx]",
            "if (length(idx) > 0 || length(idx) >= 1) x[-idx]",
            // Direct length checks and enclosing branches also protect nested uses.
            "if (length(idx)) x[-idx]",
            "if (!length(idx)) NULL else x[-idx]",
            "if (n > 1) {
  if (verbose) print(group_vars[-n])
  grouped_df(out, group_vars[-n])
}",
            // A while condition is checked again on each iteration.
            "while (length(idx)) x[-idx]",
            "while (length(idx) > 0) { x[-idx]; idx <- f() }",
            "while (length(idx)) { for (i in 1:3) x[-idx]; idx <- f() }",
            // The right side of `&&` runs only when the left side is true, and
            // the right side of `||` only when it is false.
            "length(idx) > 0 && all(x[-idx] > 0)",
            "if (length(idx) > 0 && all(x[-idx] > 0)) 1",
            "is.null(idx) || length(idx) == 0 || any(x[-idx])",
            "prev < 0 && object$left[-prev] == curr",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_checked_value() {
        for code in [
            // A condition fails if the index is empty, and is false if it is zero.
            "if (idx) x[-idx]",
            "if (!idx) NULL else x[-idx]",
            "if (idx && verbose) x[-idx]",
            "if (obj$idx) x[-obj$idx]",
            "while (idx) { x[-idx]; idx <- f() }",
            "idx && all(x[-idx] > 0)",
            "function(x, idx) { if (!idx) return(x); x[-idx] }",
            "if (any(idx)) x[-idx]",
            // The condition can assign the index that it checks.
            "if (idx <- match('a', y, 0L)) x[-idx]",
            "if (idx <- match('a', y, 0L)) x <- x[-idx]",
            "while (idx <- anyDuplicated(x)) x <- x[-idx]",
            "if (length(idx <- which(a))) x[-idx]",
            "if (length(which(a) -> idx) > 0) x[-idx]",
            "if ((idx <- f()) > 0) x[-idx]",
            "if (any(idx <- grep('a', x))) x[-idx]",
            "if ((idx <- f()) && !is.character(x)) x[-idx]",
            "if (length(idx <- f()) && length(y) != length(z)) x[-idx]",
            "length(idx <- which(a)) && all(x[-idx] > 0)",
            "function(x) { if (!length(idx <- which(x))) return(x); x[-idx] }",
            "stopifnot(length(idx <- which(a)) > 0); x[-idx]",
            // The check comes after the write.
            "if (is.numeric(idx <- f()) && length(idx) > 0) x[-idx]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_lint_negative_index_checked_value() {
        // The false branch runs only when the index is zero.
        assert_snapshot!(snapshot_lint("if (idx) NULL else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:22
          |
        1 | if (idx) NULL else x[-idx]
          |                      ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        // `stopifnot()` accepts an empty vector.
        assert_snapshot!(snapshot_lint("stopifnot(idx); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:19
          |
        1 | stopifnot(idx); x[-idx]
          |                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The other operand can make the condition true.
        assert_snapshot!(snapshot_lint("if (idx || verbose) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | if (idx || verbose) x[-idx]
          |                       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // `!is.null()` accepts an empty vector.
        assert_snapshot!(snapshot_lint("if (!is.null(idx <- f())) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:29
          |
        1 | if (!is.null(idx <- f())) x[-idx]
          |                             ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The check reads the value before the write.
        assert_snapshot!(snapshot_lint("if (length(idx) && is.list(idx <- f())) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:43
          |
        1 | if (length(idx) && is.list(idx <- f())) x[-idx]
          |                                           ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx <- f()) && is.list(idx <- g())) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:50
          |
        1 | if (length(idx <- f()) && is.list(idx <- g())) x[-idx]
          |                                                  ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The condition assigns another variable or only part of the index.
        assert_snapshot!(snapshot_lint("if (length(other <- f())) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:29
          |
        1 | if (length(other <- f())) x[-idx]
          |                             ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx[1] <- f())) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:30
          |
        1 | if (length(idx[1] <- f())) x[-idx]
          |                              ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The branch changes the index.
        assert_snapshot!(snapshot_lint("if (idx <- f()) { idx <- g(); x[-idx] }"), @"
        warning: negative_index
         --> <test>:1:33
          |
        1 | if (idx <- f()) { idx <- g(); x[-idx] }
          |                                 ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_negative_index_data_table_prefix() {
        expect_no_lint("dt[, -..cols]", "negative_index", None);
        expect_no_lint("dt[, -(..cols), with = FALSE]", "negative_index", None);
        expect_no_lint("dt[a > 1, -..cols]", "negative_index", None);
        // The prefix has this meaning only for columns, and `..1` is an element of `...`.
        assert_snapshot!(snapshot_lint("x[-..idx]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-..idx]
          |   ------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[, -..1]"), @"
        warning: negative_index
         --> <test>:1:5
          |
        1 | x[, -..1]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_no_lint_negative_index_numeric_assignment() {
        for code in [
            // Direct assignments accept numeric syntax without evaluating expressions.
            "idx <- 1; x[-idx]",
            "idx <- 1 + 1; x[-idx]",
            "idx <- 0:2; x[-idx]",
            "idx <- a:b; x[-idx]",
            "drop_cols <- c(1, 3); df[, -drop_cols]",
            "idx <- (c(other, 1)); x[-idx]",
            "idx = -2L; x[-idx]",
            "1.5 -> idx; x[-idx]",
            "`my idx` <- 1; x[-`my idx`]",
            // The assignment must execute before the use, including on each loop iteration.
            "if (flag) { idx <- 1; x[-idx] }",
            "idx <- 1; if (flag) x[-idx]",
            "idx <- f(); idx <- 1; x[-idx]",
            "while (running) { idx <- 1; x[-idx]; idx <- integer() }",
            // These fail or give `NA` rather than silently selecting nothing.
            "idx <- NULL; x[-idx]",
            "idx <- c(); x[-idx]",
            "idx <- NA; x[-idx]",
            "idx <- 'a'; x[-idx]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_early_exit() {
        for code in [
            // All paths through the empty branch must exit.
            "function(x, idx) { if (length(idx) == 0) return(x); x[-idx] }",
            "if (!length(idx)) base::stop('empty'); x[-idx]",
            "if (length(foo) == 0) { cli_abort('foo') }; x[-foo]",
            "if (!length(idx)) cli::cli_abort('empty'); x[-idx]",
            "if (!length(idx)) rlang::abort('empty'); x[-idx]",
            "if (!length(idx)) abort('empty'); x[-idx]",
            "if (!length(idx)) base::.Defunct(); x[-idx]",
            "if (!length(idx)) q(); x[-idx]",
            "if (!length(idx)) base::quit(); x[-idx]",
            "if (length(idx)) print(idx) else stop('empty'); x[-idx]",
            "if (!length(idx)) stop('empty') else print(idx); x[-idx]",
            "for (i in 1:3) { if (!length(idx)) next; x[-idx]; idx <- f() }",
            "repeat { if (!length(idx)) break; x[-idx]; idx <- f() }",
            "function(x, idx) { if (!length(idx)) { if (verbose) return(x) else stop('empty') }; x[-idx] }",
            // Writes on an exiting path do not affect the surviving path.
            "function(x, idx) { if (!length(idx)) { idx <- f(); return(x) }; x[-idx] }",
            // A fresh check restores protection after reassignment.
            "if (!length(idx)) stop('empty'); idx <- f(); if (!length(idx)) stop('empty'); x[-idx]",
            "if (!length(idx)) testthat::skip('no indices')\nx[-idx]",
            "test_that('a', { if (length(idx) == 0) skip('none'); expect_equal(x[-idx], y) })",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_assertions() {
        for code in [
            // A true any() establishes nonemptiness with one data argument.
            "if (any(idx > 0)) x[-idx]",
            "if (base::any((0 < idx), na.rm = TRUE)) x[-idx]",
            "if (any(na.rm = FALSE, idx > 0) && verbose) x[-idx]",
            // Assertions must reject an empty index; named conditions are also supported.
            "stopifnot(length(idx) > 0); x[-idx]",
            "base::stopifnot(0 < base::length(idx)); x[-idx]",
            "stopifnot(verbose, nonempty = length(idx) != 0); x[-idx]",
            "stopifnot(!(length(idx) == 0)); x[-idx]",
            "stopifnot(any(idx > 0)); x[-idx]",
            "stopifnot(idx > 0 && TRUE); x[-idx]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_preserved_guards() {
        for code in [
            // Unrelated writes and writes on paths that do not reach the index preserve the guard.
            "if (length(idx) > 0) { other <- NULL; x[-idx] }",
            "if (length(idx) > 0) { f(idx = NULL); x[-idx] }",
            "if (length(idx) > 0) { assign('other', NULL); x[-idx] }",
            // The result is written after the index is evaluated.
            "if (length(idx) > 0) assign('idx', x[-idx])",
            "if (length(idx) > 0) { f <- function() idx <- NULL; x[-idx] }",
            "if (length(idx) > 0) {
  if (flag) {
    idx <- f()
  } else {
    x[-idx]
  }
}",
            "idx <- 1; if (flag) { idx <- f() } else { x[-idx] }",
            "if (length(idx) > 0) { if (a) idx <- f() else if (b) idx <- g() else x[-idx] }",
            // Writes after a read do not affect it until a subsequent loop iteration.
            "if (length(idx) > 0) { x[-idx]; idx <- NULL }",
            "idx <- 1; idx <- x[-idx]",
            // Preceding guards apply inside nested statements in the same function.
            "function(x, idx) { if (!length(idx)) return(x); if (verbose) print(x[-idx]) }",
            "repeat { stopifnot(length(idx) > 0); x[-idx]; idx <- f() }",
            // A function passed to a call usually runs during the call, so
            // evidence outside the function still applies.
            "if (length(idx) > 0) lapply(l, function(v) v[-idx])",
            "if (length(idx) > 0) vapply(l, \\(v) sum(v[-idx]), numeric(1))",
            "idx <- 2; lapply(l, function(v) v[-idx])",
            "stopifnot(length(idx) > 0); out <- purrr::map(l, function(v) v[-idx])",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_which_guards() {
        for code in [
            "if (any(bad)) x[-which(bad)]",
            "if (any(bad)) x <- x[-which(bad)]",
            "if (any(bad, na.rm = TRUE)) x[-base::which(x = bad)]",
            "if (any(x>1)) x <- x[-which(x > 1)]",
            "if (any(is.na(df$a)) && verbose) df[-which(is.na(df$a)), ]",
            "if (length(which(bad)) > 0) x[-which(bad)]",
            "if (length(which(bad))) x[-which(bad)]",
            "if (!any(bad)) NULL else x[-which(bad)]",
            "any(bad) && all(x[-which(bad)] > 0)",
            "function(x, bad) { if (!any(bad)) return(x); x[-which(bad)] }",
            "stopifnot(any(bad)); x[-which(bad)]",
            "if (any(bad)) lapply(l, function(v) v[-which(bad)])",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_no_lint_negative_index_else_if_guards() {
        for code in [
            "if (a) stop('a') else if (!length(idx)) stop('b'); x[-idx]",
            "if (a) stop('a') else if (b) stop('b') else if (!length(idx)) stop('c'); x[-idx]",
            "if (a) stop('a') else if (length(idx) > 0) print(idx) else stop('c'); x[-idx]",
            "if (length(idx) > 1) print(idx) else if (!length(idx)) stop('b'); x[-idx]",
            "if (a) { idx <- f(); stop('a') } else if (!length(idx)) stop('b'); x[-idx]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_lint_negative_index_which_guards() {
        // Another condition doesn't prove that `which()` is nonempty.
        assert_snapshot!(snapshot_lint("if (any(good)) x[-which(bad)]"), @"
        warning: negative_index
         --> <test>:1:18
          |
        1 | if (any(good)) x[-which(bad)]
          |                  ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (any(bad, good)) x[-which(bad)]"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | if (any(bad, good)) x[-which(bad)]
          |                       ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (all(bad)) x[-which(bad)]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | if (all(bad)) x[-which(bad)]
          |                 ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(bad) > 0) x[-which(bad)]"), @"
        warning: negative_index
         --> <test>:1:24
          |
        1 | if (length(bad) > 0) x[-which(bad)]
          |                        ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A variable in the condition is modified after the check.
        assert_snapshot!(snapshot_lint("if (any(bad)) { bad <- f(); x[-which(bad)] }"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | if (any(bad)) { bad <- f(); x[-which(bad)] }
          |                               ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (any(x > y)) { y <- 2; x[-which(x > y)] }"), @"
        warning: negative_index
         --> <test>:1:29
          |
        1 | if (any(x > y)) { y <- 2; x[-which(x > y)] }
          |                             ------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (any(bad)) lapply(l, function(bad) x[-which(bad)])"), @"
        warning: negative_index
         --> <test>:1:41
          |
        1 | if (any(bad)) lapply(l, function(bad) x[-which(bad)])
          |                                         ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The condition proves that `which()` is empty.
        assert_snapshot!(snapshot_lint("if (!any(bad)) x[-which(bad)]"), @"
        warning: negative_index
         --> <test>:1:18
          |
        1 | if (!any(bad)) x[-which(bad)]
          |                  ----------- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_is_na_check() {
        // A value that isn't `NA` can still be zero.
        assert_snapshot!(snapshot_lint("if (!is.na(idx)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:20
          |
        1 | if (!is.na(idx)) x[-idx]
          |                    ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_else_if_guards() {
        // The branch for `b` continues without a check.
        assert_snapshot!(snapshot_lint("if (a) stop('a') else if (b) print(b) else if (!length(idx)) stop('c'); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:75
          |
        1 | if (a) stop('a') else if (b) print(b) else if (!length(idx)) stop('c'); x[-idx]
          |                                                                           ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (a) print(a) else if (!length(idx)) stop('b'); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:53
          |
        1 | if (a) print(a) else if (!length(idx)) stop('b'); x[-idx]
          |                                                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A branch that continues modifies the index.
        assert_snapshot!(snapshot_lint("if (a) stop('a') else if (!length(idx)) stop('b') else idx <- f(); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:70
          |
        1 | if (a) stop('a') else if (!length(idx)) stop('b') else idx <- f(); x[-idx]
          |                                                                      ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index() {
        assert_snapshot!(snapshot_lint("x[-0]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-0]
          |   -- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-FALSE]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-FALSE]
          |   ------ This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(FALSE)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(FALSE)]
          |   --------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(0:0)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(0:0)]
          |   ------ This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        // R truncates subscripts toward zero, so these select nothing too.
        assert_snapshot!(snapshot_lint("x[-0.5]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-0.5]
          |   ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(1 - 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(1 - 1)]
          |   -------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(0.5:1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(0.5:1)]
          |   -------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(0.5, 0)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(0.5, 0)]
          |   ---------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[((-idx))]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[((-idx))]
          |   -------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-which(x == 99)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-which(x == 99)]
          |   --------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-seq_len(n)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-seq_len(n)]
          |   ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(idx > -1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(idx > -1)]
          |   ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-head(idx, 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-head(idx, 1)]
          |   ------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-length(y)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-length(y)]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-other::c(1, 2)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-other::c(1, 2)]
          |   --------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(recursive = 1, idx)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(recursive = 1, idx)]
          |   ---------------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, 0.5)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, 0.5)]
          |   ------------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, 0)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, 0)]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, NULL)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, NULL)]
          |   ------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, FALSE)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, FALSE)]
          |   -------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, -1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, -1)]
          |   ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, use.names = 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, use.names = 1)]
          |   ---------------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx1, idx2)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx1, idx2)]
          |   -------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(idx, 0.5:1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(idx, 0.5:1)]
          |   -------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(0, 0)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(0, 0)]
          |   -------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(0, NULL)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(0, NULL)]
          |   ----------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-other::length(x)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-other::length(x)]
          |   ----------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-length(x), ]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-length(x), ]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("f()[-length(f())]"), @"
        warning: negative_index
         --> <test>:1:5
          |
        1 | f()[-length(f())]
          |     ------------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A constant operand does not make the whole expression constant.
        assert_snapshot!(snapshot_lint("x[-(idx + 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(idx + 1)]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(length(idx) + 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(length(idx) + 1)]
          |   ------------------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Unknown operators may return empty values even with constant operands.
        assert_snapshot!(snapshot_lint("x[-(1 %custom% 2)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(1 %custom% 2)]
          |   --------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-rows, -cols, drop = FALSE]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-rows, -cols, drop = FALSE]
          |   ----- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        warning: negative_index
         --> <test>:1:10
          |
        1 | x[-rows, -cols, drop = FALSE]
          |          ----- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 2 errors.
        ");
        assert_snapshot!(snapshot_lint("x[y[-idx]]"), @"
        warning: negative_index
         --> <test>:1:5
          |
        1 | x[y[-idx]]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-idx] <- value"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-idx] <- value
          |   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_boundary_cases() {
        assert_snapshot!(snapshot_lint("x[-which.max(x)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-which.max(x)]
          |   ------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-which.min(x)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-which.min(x)]
          |   ------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(length(x) - 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(length(x) - 1)]
          |   ---------------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(1:n - 1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(1:n - 1)]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-(1:n * 0)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-(1:n * 0)]
          |   ---------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 1:n - 1; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:19
          |
        1 | idx <- 1:n - 1; x[-idx]
          |                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("dt[, -x]"), @"
        warning: negative_index
         --> <test>:1:6
          |
        1 | dt[, -x]
          |      -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in 1:n) x[-i]"), @"
        warning: negative_index
         --> <test>:1:18
          |
        1 | for (i in 1:n) x[-i]
          |                  -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in values) x[-i]"), @"
        warning: negative_index
         --> <test>:1:21
          |
        1 | for (i in values) x[-i]
          |                     -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("df[-nrow(df)]"), @"
        warning: negative_index
         --> <test>:1:4
          |
        1 | df[-nrow(df)]
          |    --------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in 1:0) x[-i]"), @"
        warning: negative_index
         --> <test>:1:18
          |
        1 | for (i in 1:0) x[-i]
          |                  -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in other::seq_len(3)) x[-i]"), @"
        warning: negative_index
         --> <test>:1:32
          |
        1 | for (i in other::seq_len(3)) x[-i]
          |                                -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in seq_along(x)) { i <- f(); x[-i] }"), @"
        warning: negative_index
         --> <test>:1:39
          |
        1 | for (i in seq_along(x)) { i <- f(); x[-i] }
          |                                       -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("for (i in seq_along(x[-i])) print(i)"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | for (i in seq_along(x[-i])) print(i)
          |                       -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("df[-nrow(other), ]"), @"
        warning: negative_index
         --> <test>:1:4
          |
        1 | df[-nrow(other), ]
          |    ------------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("df[, -nrow(df)]"), @"
        warning: negative_index
         --> <test>:1:6
          |
        1 | df[, -nrow(df)]
          |      --------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("dt[, -.N]"), @"
        warning: negative_index
         --> <test>:1:6
          |
        1 | dt[, -.N]
          |      --- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-n(1)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-n(1)]
          |   ----- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-other::n()]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-other::n()]
          |   ----------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("df[-n(), ]"), @"
        warning: negative_index
         --> <test>:1:4
          |
        1 | df[-n(), ]
          |    ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_conditions() {
        // The selected branch must exclude empty or zero indices for this variable.
        assert_snapshot!(snapshot_lint("length(idx) > 0 || any(x[-idx])"), @"
        warning: negative_index
         --> <test>:1:26
          |
        1 | length(idx) > 0 || any(x[-idx])
          |                          ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("length(idx) > 0 && { idx <- g(); any(x[-idx]) }"), @"
        warning: negative_index
         --> <test>:1:40
          |
        1 | length(idx) > 0 && { idx <- g(); any(x[-idx]) }
          |                                        ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx == 0 && any(x[-idx])"), @"
        warning: negative_index
         --> <test>:1:19
          |
        1 | idx == 0 && any(x[-idx])
          |                   ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx == 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | if (idx == 0) x[-idx]
          |                 ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx != 0) NULL else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:27
          |
        1 | if (idx != 0) NULL else x[-idx]
          |                           ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx >= 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | if (idx >= 0) x[-idx]
          |                 ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx == 0 && flag) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:25
          |
        1 | if (idx == 0 && flag) x[-idx]
          |                         ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx == 0 || flag) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:25
          |
        1 | if (idx == 0 || flag) x[-idx]
          |                         ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (idx == 0 || 0L == idx) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:30
          |
        1 | if (idx == 0 || 0L == idx) x[-idx]
          |                              ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) && idx == 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:32
          |
        1 | if (length(idx) && idx == 0) x[-idx]
          |                                ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(
            "if (idx == 0) {
  idx <- get_indices()
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:3:5
          |
        3 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) >= 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:25
          |
        1 | if (length(idx) >= 0) x[-idx]
          |                         ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) > 0 || verbose) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:35
          |
        1 | if (length(idx) > 0 || verbose) x[-idx]
          |                                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) > 0 && verbose) NULL else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:45
          |
        1 | if (length(idx) > 0 && verbose) NULL else x[-idx]
          |                                             ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(other) > 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:26
          |
        1 | if (length(other) > 0) x[-idx]
          |                          ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (other::length(idx) > 0) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | if (other::length(idx) > 0) x[-idx]
          |                               ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A false length check and uses in the condition itself are not protected.
        assert_snapshot!(snapshot_lint("if (length(idx)) NULL else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:30
          |
        1 | if (length(idx)) NULL else x[-idx]
          |                              ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("while (length(idx) > length(x[-idx])) {}"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | while (length(idx) > length(x[-idx])) {}
          |                               ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_numeric_assignment() {
        assert_snapshot!(snapshot_lint("idx <- FALSE; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | idx <- FALSE; x[-idx]
          |                 ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x <- 1:3\nidx <- 0\nx[-idx]"), @"
        warning: negative_index
         --> <test>:3:3
          |
        3 | x[-idx]
          |   ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 0:0; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:15
          |
        1 | idx <- 0:0; x[-idx]
          |               ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 2 - 2; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | idx <- 2 - 2; x[-idx]
          |                 ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- -c(0, 0); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:20
          |
        1 | idx <- -c(0, 0); x[-idx]
          |                    ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- c(0, 0); if (length(idx)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:36
          |
        1 | idx <- c(0, 0); if (length(idx)) x[-idx]
          |                                    ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- c(0.5); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:18
          |
        1 | idx <- c(0.5); x[-idx]
          |                  ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 1; idx <- (+(-((0L)))); if (length(idx)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:51
          |
        1 | idx <- 1; idx <- (+(-((0L)))); if (length(idx)) x[-idx]
          |                                                   ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
        // A conditional assignment need not execute.
        assert_snapshot!(snapshot_lint("if (flag) idx <- 0; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | if (flag) idx <- 0; x[-idx]
          |                       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Only direct local assignments of numeric literals establish nonemptiness.
        assert_snapshot!(snapshot_lint("idx[1] <- 1; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:16
          |
        1 | idx[1] <- 1; x[-idx]
          |                ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <<- 1; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:14
          |
        1 | idx <<- 1; x[-idx]
          |              ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("1 ->> idx; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:14
          |
        1 | 1 ->> idx; x[-idx]
          |              ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_no_lint_negative_index_stored_extent() {
        for code in [
            "n <- length(x); x[-n]",
            "n = base::length(x); x[-n]",
            "(length(x)) -> n; x[-n]",
            "n <- nrow(df); df[-n, ]",
            "n <- NROW(df); df[-n, ]",
            "p <- ncol(m); m[, -p]",
            "p <- NCOL(m); m[, -p]",
            "obj$n <- length(x); x[-obj$n]",
            "n <- length(obj$a); obj$a[-n]",
            "n <- length(x); lapply(l, function(v) x[-n])",
            // The object is written before it is measured, or after it is subsetted.
            "x <- f(); n <- length(x); x[-n]",
            "n <- length(x); x <- x[-n]",
            "for (i in 1:3) { n <- length(x); x <- x[-n] }",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
    }

    #[test]
    fn test_lint_negative_index_stored_extent() {
        // The last assigned value isn't the extent itself.
        assert_snapshot!(snapshot_lint("n <- length(x) - 1; x[-n]"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | n <- length(x) - 1; x[-n]
          |                       -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- length(x); n <- n - 1; x[-n]"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | n <- length(x); n <- n - 1; x[-n]
          |                               -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- length(x); if (a) n <- f(); x[-n]"), @"
        warning: negative_index
         --> <test>:1:36
          |
        1 | n <- length(x); if (a) n <- f(); x[-n]
          |                                    -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- other::length(x); x[-n]"), @"
        warning: negative_index
         --> <test>:1:26
          |
        1 | n <- other::length(x); x[-n]
          |                          -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The measured object isn't the subsetted one.
        assert_snapshot!(snapshot_lint("n <- length(y); x[-n]"), @"
        warning: negative_index
         --> <test>:1:19
          |
        1 | n <- length(y); x[-n]
          |                   -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- nrow(df); df$a[-n]"), @"
        warning: negative_index
         --> <test>:1:21
          |
        1 | n <- nrow(df); df$a[-n]
          |                     -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- length(x); lapply(l, function(x) x[-n])"), @"
        warning: negative_index
         --> <test>:1:41
          |
        1 | n <- length(x); lapply(l, function(x) x[-n])
          |                                         -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The measured dimension isn't the indexed one.
        assert_snapshot!(snapshot_lint("n <- nrow(df); df[, -n]"), @"
        warning: negative_index
         --> <test>:1:21
          |
        1 | n <- nrow(df); df[, -n]
          |                     -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The object changes after it is measured.
        assert_snapshot!(snapshot_lint("n <- length(x); x <- f(); x[-n]"), @"
        warning: negative_index
         --> <test>:1:29
          |
        1 | n <- length(x); x <- f(); x[-n]
          |                             -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("n <- length(x); for (i in 1:3) { x[-n]; x <- f() }"), @"
        warning: negative_index
         --> <test>:1:36
          |
        1 | n <- length(x); for (i in 1:3) { x[-n]; x <- f() }
          |                                    -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The condition proves that the extent is zero.
        assert_snapshot!(snapshot_lint("n <- length(x); if (n == 0) x[-n]"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | n <- length(x); if (n == 0) x[-n]
          |                               -- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_invalidated_guards() {
        assert_snapshot!(
            snapshot_lint("if (length(idx) > 0) { idx %<>% setdiff(drop); x[-idx] }"),
            @"
        warning: negative_index
         --> <test>:1:50
          |
        1 | if (length(idx) > 0) { idx %<>% setdiff(drop); x[-idx] }
          |                                                  ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("if (length(idx) > 0) { assign('idx', integer()); x[-idx] }"),
            @"
        warning: negative_index
         --> <test>:1:52
          |
        1 | if (length(idx) > 0) { assign('idx', integer()); x[-idx] }
          |                                                    ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        assert_snapshot!(
            snapshot_lint("stopifnot(length(idx) > 0); base::assign(value = f(), x = 'idx'); x[-idx]"),
            @"
        warning: negative_index
         --> <test>:1:69
          |
        1 | stopifnot(length(idx) > 0); base::assign(value = f(), x = 'idx'); x[-idx]
          |                                                                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        // Reassignment invalidates earlier evidence, including from an enclosing block.
        assert_snapshot!(snapshot_lint("idx <- 0; idx <- get_indices(); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:35
          |
        1 | idx <- 0; idx <- get_indices(); x[-idx]
          |                                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 1; if (flag) { idx <- f(); x[-idx] }"), @"
        warning: negative_index
         --> <test>:1:37
          |
        1 | idx <- 1; if (flag) { idx <- f(); x[-idx] }
          |                                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Rightward and replacement assignments also modify the index.
        assert_snapshot!(snapshot_lint(
            "if (length(idx) > 0) {
  f() -> idx
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:3:5
          |
        3 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(
            "if (length(idx) > 0) {
  length(idx) <- 0
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:3:5
          |
        3 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(
            "if (length(idx) > 0) {
  idx[1] <- NULL
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:3:5
          |
        3 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Writes while evaluating a condition invalidate its evidence.
        assert_snapshot!(snapshot_lint("idx <- 1; if ({ idx <- f(); flag }) NULL else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:49
          |
        1 | idx <- 1; if ({ idx <- f(); flag }) NULL else x[-idx]
          |                                                 ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) > 0 && { idx <- f(); TRUE }) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:48
          |
        1 | if (length(idx) > 0 && { idx <- f(); TRUE }) x[-idx]
          |                                                ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A loop variable or a later iteration can change the index.
        assert_snapshot!(snapshot_lint(
            "if (length(idx) > 0) {
  for (idx in values) x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:2:25
          |
        2 |   for (idx in values) x[-idx]
          |                         ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(
            "if (length(idx) > 0) {
  while (more) {
    x[-idx]
    idx <- f()
  }
}"
        ), @"
        warning: negative_index
         --> <test>:3:7
          |
        3 |     x[-idx]
          |       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Preceding assignments must also survive subsequent loop iterations.
        assert_snapshot!(snapshot_lint("idx <- 1; while (running) { x[-idx]; idx <- integer() }"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | idx <- 1; while (running) { x[-idx]; idx <- integer() }
          |                               ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 1\nwhile (running) idx <- x[-idx] # comment\n"), @"
        warning: negative_index
         --> <test>:2:26
          |
        2 | while (running) idx <- x[-idx] # comment
          |                          ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- 1\nwhile (running) if (flag) idx <- f() else x[-idx]"), @"
        warning: negative_index
         --> <test>:2:45
          |
        2 | while (running) if (flag) idx <- f() else x[-idx]
          |                                             ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // An inner loop can invalidate the outer while condition.
        assert_snapshot!(snapshot_lint(
            "while (length(idx)) {
  for (i in 1:3) {
    x[-idx]
    idx <- f()
  }
}"
        ), @"
        warning: negative_index
         --> <test>:3:7
          |
        3 |     x[-idx]
          |       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A deferred function can run after the checked value changes.
        assert_snapshot!(snapshot_lint("if (length(idx) > 0) function() x[-idx]"), @"
        warning: negative_index
         --> <test>:1:35
          |
        1 | if (length(idx) > 0) function() x[-idx]
          |                                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Inside the function, the variable is a parameter or a local copy.
        assert_snapshot!(snapshot_lint("if (length(idx) > 0) lapply(l, function(idx) v[-idx])"), @"
        warning: negative_index
         --> <test>:1:48
          |
        1 | if (length(idx) > 0) lapply(l, function(idx) v[-idx])
          |                                                ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(
            snapshot_lint("if (length(idx) > 0) lapply(l, function(v) { idx <- v; v[-idx] })"),
            @"
        warning: negative_index
         --> <test>:1:58
          |
        1 | if (length(idx) > 0) lapply(l, function(v) { idx <- v; v[-idx] })
          |                                                          ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        // The call can change the variable before it runs the function.
        assert_snapshot!(
            snapshot_lint("if (length(idx) > 0) lapply(l, function(v) v[-idx], idx <- 0)"),
            @"
        warning: negative_index
         --> <test>:1:46
          |
        1 | if (length(idx) > 0) lapply(l, function(v) v[-idx], idx <- 0)
          |                                              ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        // Only the first parameter of an apply function takes the indices.
        assert_snapshot!(snapshot_lint("lapply(l, function(i) x[-i])"), @"
        warning: negative_index
         --> <test>:1:25
          |
        1 | lapply(l, function(i) x[-i])
          |                         -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("sapply(seq_along(x), function(v, i) x[-i])"), @"
        warning: negative_index
         --> <test>:1:39
          |
        1 | sapply(seq_along(x), function(v, i) x[-i])
          |                                       -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("Map(function(i) x[-i], seq_along(x))"), @"
        warning: negative_index
         --> <test>:1:19
          |
        1 | Map(function(i) x[-i], seq_along(x))
          |                   -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(
            snapshot_lint("sapply(seq_along(x), function(i) { i <- i - 1; x[-i] })"),
            @"
        warning: negative_index
         --> <test>:1:50
          |
        1 | sapply(seq_along(x), function(i) { i <- i - 1; x[-i] })
          |                                                  -- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("idx <- 0; lapply(l, function(v) v[-idx])"), @"
        warning: negative_index
         --> <test>:1:35
          |
        1 | idx <- 0; lapply(l, function(v) v[-idx])
          |                                   ---- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_early_exit() {
        assert_snapshot!(snapshot_lint("if (!length(idx)) other::cli_abort('empty')\nx[-idx]"), @"
        warning: negative_index
         --> <test>:2:3
          |
        2 | x[-idx]
          |   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The exit condition must preserve the index and reject the empty case.
        assert_snapshot!(snapshot_lint(
            "if (!length(idx) || { idx <- f(); FALSE }) stop('empty')
x[-idx]"
        ), @"
        warning: negative_index
         --> <test>:2:3
          |
        2 | x[-idx]
          |   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx)) stop('nonempty'); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:38
          |
        1 | if (length(idx)) stop('nonempty'); x[-idx]
          |                                      ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Conditional exits must cover both branches.
        assert_snapshot!(snapshot_lint(
            "function(x, idx) {
  if (!length(idx)) {
    if (verbose) return(x) else warning('empty')
  }
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:5:5
          |
        5 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint(
            "function(x, idx) {
  if (!length(idx)) {
    if (verbose) return(x)
  }
  x[-idx]
}"
        ), @"
        warning: negative_index
         --> <test>:5:5
          |
        5 |   x[-idx]
          |     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // The surviving branch must preserve the index.
        assert_snapshot!(snapshot_lint("if (length(idx)) idx <- f() else stop('empty'); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:51
          |
        1 | if (length(idx)) idx <- f() else stop('empty'); x[-idx]
          |                                                   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!length(idx)) stop('empty') else idx <- f(); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:52
          |
        1 | if (!length(idx)) stop('empty') else idx <- f(); x[-idx]
          |                                                    ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Caught errors and exits confined to another loop do not protect following code.
        assert_snapshot!(snapshot_lint("if (!length(idx)) tryCatch(stop('empty'), error = identity); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:64
          |
        1 | if (!length(idx)) tryCatch(stop('empty'), error = identity); x[-idx]
          |                                                                ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!length(idx)) repeat { break }; x[-idx]"), @"
        warning: negative_index
         --> <test>:1:39
          |
        1 | if (!length(idx)) repeat { break }; x[-idx]
          |                                       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // A check after the use cannot protect it.
        assert_snapshot!(snapshot_lint("x[-idx]; if (!length(idx)) stop('empty')"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-idx]; if (!length(idx)) stop('empty')
          |   ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_assertions() {
        // Extra any() data or all() can succeed even when this index is empty.
        assert_snapshot!(snapshot_lint("if (any(idx > 0, TRUE)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:27
          |
        1 | if (any(idx > 0, TRUE)) x[-idx]
          |                           ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (all(idx > 0)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:21
          |
        1 | if (all(idx > 0)) x[-idx]
          |                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // stopifnot() accepts empty comparisons, including their negation.
        assert_snapshot!(snapshot_lint("stopifnot(idx > 0); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:23
          |
        1 | stopifnot(idx > 0); x[-idx]
          |                       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("stopifnot(!(idx <= 0)); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:27
          |
        1 | stopifnot(!(idx <= 0)); x[-idx]
          |                           ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("stopifnot(idx > 0 || TRUE); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | stopifnot(idx > 0 || TRUE); x[-idx]
          |                               ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Special evaluation arguments are not ordinary assertions.
        assert_snapshot!(snapshot_lint("stopifnot(exprs = length(idx) > 0); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:39
          |
        1 | stopifnot(exprs = length(idx) > 0); x[-idx]
          |                                       ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // An assertion must preserve the index and finish before the use.
        assert_snapshot!(snapshot_lint("stopifnot(length(idx) > 0, { idx <- f(); TRUE }); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:53
          |
        1 | stopifnot(length(idx) > 0, { idx <- f(); TRUE }); x[-idx]
          |                                                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("stopifnot(length(idx) > 0, length(x[-idx]) > 0)"), @"
        warning: negative_index
         --> <test>:1:37
          |
        1 | stopifnot(length(idx) > 0, length(x[-idx]) > 0)
          |                                     ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }

    #[test]
    fn test_negative_index_fields() {
        for code in [
            "if (length(obj$idx) > 0) x[-obj$idx]",
            "if (length(obj@idx)) x[-obj@idx]",
            "if (!length(res$drop)) return(x)\nx[-res$drop]",
            "stopifnot(length(res$drop) > 0); x[-res$drop]",
            "obj$idx <- c(1, 2); x[-obj$idx]",
            "obj$x[-length(obj$x)]",
        ] {
            expect_no_lint(code, "negative_index", None);
        }
        assert_snapshot!(snapshot_lint("x[-obj$idx]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-obj$idx]
          |   -------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(obj$a) > 0) x[-obj$b]"), @"
        warning: negative_index
         --> <test>:1:26
          |
        1 | if (length(obj$a) > 0) x[-obj$b]
          |                          ------ If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        // Writing the object can change the field.
        assert_snapshot!(snapshot_lint("if (length(obj$idx) > 0) { obj <- f(); x[-obj$idx] }"), @"
        warning: negative_index
         --> <test>:1:42
          |
        1 | if (length(obj$idx) > 0) { obj <- f(); x[-obj$idx] }
          |                                          -------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
        assert_snapshot!(
            snapshot_lint("if (length(obj$idx) > 0) lapply(l, function(obj) x[-obj$idx])"),
            @"
        warning: negative_index
         --> <test>:1:52
          |
        1 | if (length(obj$idx) > 0) lapply(l, function(obj) x[-obj$idx])
          |                                                    -------- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        "
        );
        assert_snapshot!(snapshot_lint("obj$idx <- 0; x[-obj$idx]"), @"
        warning: negative_index
         --> <test>:1:17
          |
        1 | obj$idx <- 0; x[-obj$idx]
          |                 -------- This index is zero, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle a zero index explicitly.
        Found 1 error.
        ");
    }

    #[test]
    fn test_lint_negative_index_empty() {
        assert_snapshot!(snapshot_lint("x[-integer()]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-integer()]
          |   ---------- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("x[-c(numeric(0), NULL)]"), @"
        warning: negative_index
         --> <test>:1:3
          |
        1 | x[-c(numeric(0), NULL)]
          |   -------------------- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("idx <- integer(0); x[-idx]"), @"
        warning: negative_index
         --> <test>:1:22
          |
        1 | idx <- integer(0); x[-idx]
          |                      ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) > 0) x else x[-idx]"), @"
        warning: negative_index
         --> <test>:1:31
          |
        1 | if (length(idx) > 0) x else x[-idx]
          |                               ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (!length(idx)) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:21
          |
        1 | if (!length(idx)) x[-idx]
          |                     ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (length(idx) == 0 && flag) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:33
          |
        1 | if (length(idx) == 0 && flag) x[-idx]
          |                                 ---- This index is empty, so negating it drops every element instead of none.
          |
          = help: Use a logical index, or handle an empty index explicitly.
        Found 1 error.
        ");
        // A length other than one can still be two.
        assert_snapshot!(snapshot_lint("if (length(idx) != 1) x[-idx]"), @"
        warning: negative_index
         --> <test>:1:25
          |
        1 | if (length(idx) != 1) x[-idx]
          |                         ---- If this index is empty or zero, negating it drops every element instead of none.
          |
          = help: Use a logical index, or check that the index is nonempty and nonzero first.
        Found 1 error.
        ");
    }
}
