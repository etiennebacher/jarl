# negative_index

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for negative indices in `[]` that may be empty or zero, such as
`x[-idx]` or `x[-which(x == 99)]`. It also reports negative indices known
to be zero or empty, such as `x[-0]` or `x[-integer(0)]`.

## Why is this bad?

If `idx` is empty or `0`, `x[-idx]` selects no elements instead of keeping
all of `x`. For example, trying to remove a value that is not present
returns an empty vector:

```r
x <- 1:10
x[-which(x == 99)]
#> integer(0)
```

This may be unexpected, as one could think that removing elements that don't
exist in the input would return the input unchanged.

No automatic fix is provided. Handle empty or zero indices explicitly or use
a logical index when possible.

## Details

There are many cases where `x[-y]` is safe, for instance if `y` is the
indexing variable of a `for` loop, if `x[-y]` is done within
an `if (length(y) > 0)` condition, among other cases.

This rule may very well report false positives because of all the ways one
can ensure that this negative subsetting is safe. However, this rule will
*not* report the following cases:

- non-zero and non-empty literals and constant expressions, such as
  `x[-1]`, or `x[-(1:n)]`.
- uses of the subsetted object's own length or dimensions, such as
  `x[-length(x)]`, or `m[, -ncol(m)]`.
- unmodified `for` loop variables, as in `for (i in 1:n) x[-i]`.
- an index corresponding to the first parameter passed to `seq_along()`,
  `seq_len()`, or `which()`, within `lapply()`, `purrr::map()`, and variants,
  as in `sapply(seq_along(x), function(i) x[-i])`.
- when the length of the object used to subset has already been checked and
  not modified since, such as `if (length(idx) > 0) x[-idx]` or
  `stopifnot(length(idx) > 0)`, or `idx <- c(1, 3); x[-idx]`.

## Example

```r
x <- 1:10
x[-which(x == 99)]
```

Use instead:

```r
x <- 1:10
x[x != 99]

# Or handle empty indices explicitly when you already have an index vector:
idx <- which(x == 99)
if (length(idx) > 0) {
  x <- x[-idx]
}
```
