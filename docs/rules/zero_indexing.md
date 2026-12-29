# zero_indexing

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for `0` used as an index in `[` and `[[`, such as `x[0]` or `x[[0]]`.

It doesn't report `x[0, ]` and `x[, 0]`, which are common ways to keep the
columns or the rows of a data frame or a matrix without its content.

## Why is this bad?

In R, the first element of an object has index 1. Using `0` is often a mistake
made by people used to languages where indexing starts at 0:

- `x[0]` doesn't fail but returns an empty object;
- `x[[0]]` is an error for vectors and lists.

This rule doesn't have an automatic fix because `x[0]` can be used on purpose,
for example to get an empty vector of the same type as `x`.

## Example

```r
x <- c("a", "b", "c")
x[0]
x[[0]]
```

Use instead:

```r
x <- c("a", "b", "c")
x[1]
x[[1]]
```

## References

See `?Extract`.
