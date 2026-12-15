# dollar_extraction

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for extraction with `$`, such as `x$name`, and suggests `[[` instead.

This rule is disabled by default.

## Why is this bad?

`$` allows partial matching of names, but `[[` doesn't. If `x` has no
element named exactly `name` but has one whose name starts with `name`,
`x$name` silently returns that element:

```r
mtcars$cy       # returns the column `cyl`
mtcars[["cy"]]  # returns NULL
```

The option `warnPartialMatchDollar` makes R warn about this, but it is not
enabled by default and it doesn't throw an error.

This rule doesn't report `$` in the target of an assignment, such as
`x$name <- 1`, `x$name[1] <- 1` or `names(x$name) <- "a"`, because `$<-`
doesn't do partial matching.

This rule also doesn't report `$` when the result is called as a function,
such as `x$method()`. This is a common way to call methods of R6 or other
environment-based objects.

This rule has an unsafe automatic fix that replaces `x$name` with
`x[["name"]]`. The fix is unsafe because some classes define their own `$`
method that behaves differently from `[[`.

## Example

```r
x <- list(value = 1)
x$val
```

Use instead:

```r
x <- list(value = 1)
x[["value"]]
```
