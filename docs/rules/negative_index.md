# negative_index

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for negative indices in `[]` that may be empty or zero, such as
`x[-idx]`, `x[-obj$idx]`, or `x[-which(x == 99)]`. It also reports negative
indices known to be zero or empty, such as `x[-0]`, `x[-integer(0)]`, or
`x[-idx]` after `idx <- 0`.

## Why is this bad?

If `idx` is empty or `0`, `x[-idx]` selects no elements instead of keeping
all of `x`. For example, trying to remove a value that is not present
returns an empty vector:

```r
x <- 1:10
x[-which(x == 99)]
#> integer(0)
```

Since `99` is not in `x`, the intended result is the unchanged vector `1:10`
rather than an empty vector.

No automatic fix is provided. Handle empty or zero indices explicitly or use
a logical index when possible.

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
if (length(idx) > 0) x[-idx] else x
```

## Details

This rule doesn't report a negative index when it can tell that the index
is nonempty, or that negating it fails instead of silently selecting
nothing:

- Literals and constant expressions that aren't zero or empty, such as
  `x[-1]`, `x[-(1:n)]`, or `x[-c(idx, 1)]`. Indices such as `x[-NA]` or
  `x[-"a"]` are also ignored, because they give `NA` or an error.
- The subsetted object's own length or dimensions, such as `x[-length(x)]`,
  `df[-nrow(df), ]`, or `m[, -ncol(m)]`, and the group sizes `n()` and `.N`
  (`x[-n()]`, `dt[-.N]`).
- Unmodified `for` loop variables, as in `for (i in 1:n) x[-i]`. They hold one
  value at a time and are rarely zero.
- The first parameter of a function applied to `seq_along()`, `seq_len()`,
  `which()`, or a positive integer range such as `1:10`, with `lapply()`,
  `sapply()`, `vapply()`, or `purrr::map()` and its variants, as in
  `sapply(seq_along(x), function(i) x[-i])`.
- Variables and fields, such as `idx` or `obj$idx`, checked against being
  empty and not modified since:
  - in an `if` or `while` condition, as in `if (length(idx) > 0) x[-idx]` or
    `if (idx) x[-idx]`. The condition can also assign the index, as in
    `if (length(idx <- which(x == 99))) x[-idx]`;
  - on the left of `&&` or `||`, as in `length(idx) > 0 && any(x[-idx])`;
  - before an early exit, as in `if (!length(idx)) return(x)`. Exits
    include `return()`, `stop()`, `break`, `next`, `rlang::abort()`,
    `cli::cli_abort()`, and `testthat::skip()`;
  - in `stopifnot()`, as in `stopifnot(length(idx) > 0)`.
- Calls to `which()` checked in the same places, as in
  `if (any(bad)) x[-which(bad)]` or
  `if (length(which(bad)) > 0) x[-which(bad)]`.
- Variables and fields last assigned a value that isn't zero or empty, as
  in `idx <- c(1, 3); x[-idx]`.
- Variables and fields last assigned the length or dimension of the subsetted
  object, as in `n <- length(x); x[-n]`, if the object isn't modified since.
- Columns excluded with the `..` prefix of `data.table`, as in `dt[, -..cols]`.
  This keeps every column if `cols` is empty.
- Named arguments in `[]`, such as `dt[x, roll = -tol]`.

## Limitations

- A check that only rules out an empty index, such as `length(idx) > 0`, is
  enough to skip the index, even though it could still contain `0`.
- A loop variable that is zero isn't reported, as in `for (i in 0:3) x[-i]`.
- Subsets of the index, as in `x[-idx[1]]`, are always reported.
- Custom functions that stop execution are not recognized as early exits.
