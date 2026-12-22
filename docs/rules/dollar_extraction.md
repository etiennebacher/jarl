# dollar_extraction

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for extraction with `$`, such as `x$name`, and suggests `[[` instead.

## Why is this bad?

`$` allows partial matching of names, meaning that if `x` has no element
named exactly `name` but has one whose name starts with `name`, `x$name`
silently returns that element. `[[` doesn't have this behaviour:

```r
mtcars$cy       # returns the column `cyl`
mtcars[["cy"]]  # returns NULL
```

The option `warnPartialMatchDollar` makes R warn about this, but it is not
enabled by default and it doesn't throw an error, therefore not preventing
its use in a codebase.

This rule doesn't report `$` when it is the direct target of an assignment,
such as `x$name <- 1`, because `$<-` doesn't do partial matching.

This rule also doesn't report `$` in the following cases:

- the element after `$` is a call, such as `x$method()`. This is a common
  way to call methods of R6 or other environment-based objects.
- the object is named `self`, `private`, `super`, `.data` or `.env`. These
  names usually refer to R6 environments or `rlang` pronouns, which don't do
  partial matching.

This rule has an unsafe automatic fix that replaces `x$name` with
`x[["name"]]`. The fix is unsafe for two reasons:

- it changes the result of code that relies on partial matching. For example,
  `mtcars$cy` returns values from column `"cyl"` but `mtcars[["cy"]]` returns
  `NULL`.
- some classes define their own `$` method that behaves differently from `[[`.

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
