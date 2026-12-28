pub(crate) mod redundant_sign_check;

#[cfg(test)]
mod tests {
    use crate::utils_test::*;
    use insta::assert_snapshot;

    fn snapshot_lint(code: &str) -> String {
        format_diagnostics(code, "redundant_sign_check", None)
    }

    #[test]
    fn test_no_lint_redundant_sign_check() {
        for code in [
            // The result depends on `x`.
            "length(x) > 0",
            "length(x) <= 0",
            "length(x) == 0",
            "length(x) != 0",
            "0 < length(x)",
            "0 >= length(x)",
            "abs(x) > 0",
            "sqrt(x) <= 0",
            "exp(x) == 0",
            // Not a comparison with zero.
            "length(x) >= 1",
            "length(x) >= y",
            "exp(x) > 0.5",
            "exp(x) > 1e-10",
            "abs(x) < -0.1",
            "length(x) >= '0'",
            "length(x) + 0",
            "0 - length(x)",
            // The call is only a part of the operand.
            "a - length(x) >= 0",
            "-exp(x) < 0",
            "length(x)[1] >= 0",
            // Other functions.
            "x >= 0",
            "log(x) >= 0",
            "foo::length(x) >= 0",
            "x$length(y) >= 0",
            "length >= 0",
            "length() >= 0",
        ] {
            expect_no_lint(code, "redundant_sign_check", None);
        }
    }

    #[test]
    fn test_lint_size_functions() {
        assert_snapshot!(snapshot_lint("if (length(x) >= 0) 1"), @"
        warning: redundant_sign_check
         --> <test>:1:5
          |
        1 | if (length(x) >= 0) 1
          |     -------------- `length()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `length(x) > 0`?
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("if (nrow(x) < 0L) 1"), @"
        warning: redundant_sign_check
         --> <test>:1:5
          |
        1 | if (nrow(x) < 0L) 1
          |     ------------ `nrow()` never returns a negative value, so this comparison is never `TRUE`.
          |
          = help: Did you mean `nrow(x) == 0`?
        Found 1 error.
        ");
        assert_snapshot!(snapshot_lint("
lengths(x) >= 0
nchar(x, type = 'bytes') >= 0
ncol(x) >= 0
NCOL(x) >= 0
nlevels(x) >= 0
NROW(x) >= 0
base::length(x) >= 0.0"), @"
        warning: redundant_sign_check
         --> <test>:2:1
          |
        2 | lengths(x) >= 0
          | --------------- `lengths()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `lengths(x) > 0`?
        warning: redundant_sign_check
         --> <test>:3:1
          |
        3 | nchar(x, type = 'bytes') >= 0
          | ----------------------------- `nchar()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `nchar(x) > 0`?
        warning: redundant_sign_check
         --> <test>:4:1
          |
        4 | ncol(x) >= 0
          | ------------ `ncol()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `ncol(x) > 0`?
        warning: redundant_sign_check
         --> <test>:5:1
          |
        5 | NCOL(x) >= 0
          | ------------ `NCOL()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `NCOL(x) > 0`?
        warning: redundant_sign_check
         --> <test>:6:1
          |
        6 | nlevels(x) >= 0
          | --------------- `nlevels()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `nlevels(x) > 0`?
        warning: redundant_sign_check
         --> <test>:7:1
          |
        7 | NROW(x) >= 0
          | ------------ `NROW()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `NROW(x) > 0`?
        warning: redundant_sign_check
         --> <test>:8:1
          |
        8 | base::length(x) >= 0.0
          | ---------------------- `length()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `length(x) > 0`?
        Found 7 errors.
        ");
    }

    #[test]
    fn test_lint_math_functions() {
        assert_snapshot!(snapshot_lint("
abs(x) >= 0
abs(x) < 0
sqrt(x) >= 0
exp(x) >= 0
exp(x) < 0"), @"
        warning: redundant_sign_check
         --> <test>:2:1
          |
        2 | abs(x) >= 0
          | ----------- `abs()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:3:1
          |
        3 | abs(x) < 0
          | ---------- `abs()` never returns a negative value, so this comparison is never `TRUE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:4:1
          |
        4 | sqrt(x) >= 0
          | ------------ `sqrt()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:5:1
          |
        5 | exp(x) >= 0
          | ----------- `exp()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:6:1
          |
        6 | exp(x) < 0
          | ---------- `exp()` never returns a negative value, so this comparison is never `TRUE`.
          |
          = help: Remove this comparison or check the input instead.
        Found 5 errors.
        ");
    }

    #[test]
    fn test_lint_exp_strictly_positive() {
        assert_snapshot!(snapshot_lint("
stopifnot(exp(x) > 0)
exp(x) <= 0"), @"
        warning: redundant_sign_check
         --> <test>:2:11
          |
        2 | stopifnot(exp(x) > 0)
          |           ---------- `exp()` only returns positive values, so this comparison is never `FALSE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:3:1
          |
        3 | exp(x) <= 0
          | ----------- `exp()` only returns positive values, so this comparison is never `TRUE`.
          |
          = help: Remove this comparison or check the input instead.
        Found 2 errors.
        ");
    }

    #[test]
    fn test_lint_zero_on_the_left() {
        assert_snapshot!(snapshot_lint("
0 <= length(x)
0 > length(x)
0 < exp(x)
0 >= exp(x)"), @"
        warning: redundant_sign_check
         --> <test>:2:1
          |
        2 | 0 <= length(x)
          | -------------- `length()` never returns a negative value, so this comparison is never `FALSE`.
          |
          = help: Did you mean `length(x) > 0`?
        warning: redundant_sign_check
         --> <test>:3:1
          |
        3 | 0 > length(x)
          | ------------- `length()` never returns a negative value, so this comparison is never `TRUE`.
          |
          = help: Did you mean `length(x) == 0`?
        warning: redundant_sign_check
         --> <test>:4:1
          |
        4 | 0 < exp(x)
          | ---------- `exp()` only returns positive values, so this comparison is never `FALSE`.
          |
          = help: Remove this comparison or check the input instead.
        warning: redundant_sign_check
         --> <test>:5:1
          |
        5 | 0 >= exp(x)
          | ----------- `exp()` only returns positive values, so this comparison is never `TRUE`.
          |
          = help: Remove this comparison or check the input instead.
        Found 4 errors.
        ");
    }
}
