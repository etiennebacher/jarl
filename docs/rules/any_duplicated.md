# any_duplicated

::: {.callout-note title="Added in 0.0.8" .low-opacity}
:::

## What it does

Checks for usage of `any(duplicated(...))`, including
`any(duplicated(x), duplicated(y))`.

## Why is this bad?

`any(duplicated(...))` is valid code but requires the evaluation of
`duplicated()` on the entire input first.

There is a more efficient function in base R called `anyDuplicated()` that
is more efficient, both in speed and memory used. `anyDuplicated()` returns
the index of the first duplicated value, or 0 if there is none.

Therefore, we can replace `any(duplicated(...))` by `anyDuplicated(...) > 0`.

## Example

```r
x <- c(1:10000, 1, NA)
y <- 1:10

any(duplicated(x))
any(duplicated(x), duplicated(y))
```

Use instead:
```r
x <- c(1:10000, 1, NA)
y <- 1:10

anyDuplicated(x) > 0
anyDuplicated(x) > 0 || anyDuplicated(y) > 0
```

## References

See `?anyDuplicated`
