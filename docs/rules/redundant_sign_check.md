# redundant_sign_check

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for comparisons with zero whose result is already known because of the
function used, such as `length(x) >= 0` or `abs(x) < 0`.

The following comparisons are reported, including when zero is on the left-hand
side:

- `>= 0` and `< 0` with `abs()`, `exp()`, `length()`, `lengths()`, `nchar()`,
  `ncol()`, `NCOL()`, `nlevels()`, `nrow()`, `NROW()`, and `sqrt()`, which never
  return a negative value;
- `> 0` and `<= 0` with `exp()`, which only returns positive values.

## Why is this bad?

These comparisons don't check anything. They are often a typo, for example
`length(x) >= 0` instead of `length(x) > 0`, meaning that the case where `x` is
empty is not handled.

This rule doesn't have an automatic fix because the intended comparison is
unknown.

Note that these comparisons can still return `NA` if `x` contains missing values.
Also, `exp(x)` is rounded to 0 when `x` is a very large negative number, such as
`exp(-1000)`. If you want to detect this case, use `exp(x) == 0`.

## Example

```r
if (length(x) >= 0) {
  print("x is not empty")
}

stopifnot(exp(x) > 0)
```

Use instead:

```r
if (length(x) > 0) {
  print("x is not empty")
}
```
