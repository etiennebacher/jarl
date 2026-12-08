# all_equal

::: {.callout-note title="Added in 0.0.19" .low-opacity}
:::

## What it does

Checks for `all.equal()` results used as logical values: in `if` and
`while` conditions, and in operands of `!`, `&&`, `||`, `&`, and `|`. It
also reports `isFALSE(all.equal())`.

## Why is this bad?

`all.equal()` returns `TRUE` when the objects are equal, but a character
vector describing the differences, not `FALSE`, when they differ:

```r
all.equal(1, 2)
#> [1] "Mean relative difference: 1"
```

Using this result as a logical value fails when the objects differ, as in
`if (all.equal(a, b))` or `!all.equal(a, b)`. `isFALSE(all.equal(a, b))`
doesn't fail, but it is always `FALSE`, so it never detects differences.
Wrap `all.equal()` in `isTRUE()` instead, or use `identical()` when exact
equality is expected.

`stopifnot(all.equal(a, b))` is not reported, because `stopifnot()` handles
the result of `all.equal()` and shows the differences.

This rule has automatic fixes that are marked unsafe and therefore require
passing `--unsafe-fixes`: code that failed or was always `FALSE` behaves
differently after the fix.

## Example

```r
a <- 1
b <- 1.1

if (all.equal(a, b)) message("equal")
if (!all.equal(a, b)) message("different")
if (isFALSE(all.equal(a, b))) message("different")
```

Use instead:

```r
a <- 1
b <- 1.1

if (isTRUE(all.equal(a, b))) message("equal")
if (!isTRUE(all.equal(a, b))) message("different")
```

## References

See `?all.equal`
