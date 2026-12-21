# any_is_na

::: {.callout-note title="Added in 0.0.8" .low-opacity}
:::

## What it does

Checks for usage of `any(is.na(x))`, `NA %in% x`, and `NA %notin% x`.

## Why is this bad?

`anyNA(x)` is faster and uses less memory than `any(is.na(x))` and
`NA %in% x`. This is because `anyNA(x)` doesn't need to build a new
logical vector as long as `x`, and it stops at the first missing value.

Jarl doesn't fix `NA %in% x` and `NA %notin% x` because they can give a
different result from `anyNA(x)`. `%in%` compares `NA` to whole columns
when `x` is a data frame, and doesn't match `NaN`.

## Example

```r
x <- c(1:10000, NA)
y <- c(1:10000)

any(is.na(x))
any(is.na(x), is.na(y))

NA %in% x
NA %notin% x
```

Use instead:
```r
x <- c(1:10000, NA)
y <- c(1:10000)

anyNA(x)
anyNA(x) || anyNA(y)

anyNA(x)
!anyNA(x)
```

## References

See `?anyNA`
