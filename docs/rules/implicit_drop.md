# implicit_drop

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for subsetting with `x[, j]` or `x[i, j]` that doesn't set the
`drop` argument.

It doesn't report:

- `x[j]`, which always returns a data frame;
- `x[i, ]`, which doesn't select columns;
- `x[, j]` and `x[i, j]` where `j` surely selects more than one column,
  such as `x[, c("a", "b")]` or `x[1, 1:3]`.

## Why is this bad?

When `j` selects a single column, `x[, j]` and `x[i, j]` return a vector
if `x` is a `data.frame` but a one-column tibble if `x` is a `tbl_df`. Code
written for one may then silently break with the other. Setting
`drop = TRUE` or `drop = FALSE` makes the result the same for both.

This rule is disabled by default because `x[, j]` and `x[i, j]` are also
common with matrices and `data.table`, where they may be intended.

## Example

```r
df <- data.frame(a = 1:3, b = 4:6)
tbl <- tibble::as_tibble(df)

df[, "a"]  # vector
tbl[, "a"] # tibble

df[1, "a"]  # vector
tbl[1, "a"] # tibble
```

Use instead:
```r
df[, "a", drop = TRUE]  # vector
tbl[, "a", drop = TRUE] # vector

df[1, "a", drop = FALSE]  # data frame
tbl[1, "a", drop = FALSE] # tibble
```

## References

See `?Extract.data.frame` and `?tibble::subsetting`.
