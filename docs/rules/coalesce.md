# coalesce

::: {.callout-note title="Added in 0.0.19" .low-opacity}
:::

## What it does

Checks for `if` statements that return a default value when an object is
`NULL`, such as `if (is.null(x)) y else x` or `if (!is.null(x)) x else y`,
and recommends `x %||% y` instead. It also reports
`if (is.null(x)) NULL else x`, which is the same as `x`.

## Why is this bad?

`x %||% y` returns `y` if `x` is `NULL`, and `x` otherwise. It is shorter
and clearer than the `if` statement and doesn't repeat `x`.

This rule is only enabled if the project uses R >= 4.4.0, since `%||%` was
introduced in this version.

This rule has automatic fixes, except in two cases:

- The default value has several expressions, as in
  `if (is.null(x)) { y <- 1; y } else x`.
- `x` contains a function call, as in `if (is.null(f())) y else f()`.
  The `if` statement calls `f()` twice but `%||%` calls it once, which may
  change the behavior of calls with side effects.

## Example

```r
x <- NULL
y <- 2

if (is.null(x)) y else x

if (!is.null(x)) {
  x
} else {
  y
}
```

Use instead:
```r
x <- NULL
y <- 2

x %||% y # (in both cases)
```

## References

See `?Control`
