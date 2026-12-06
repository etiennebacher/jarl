# function_argument

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for arguments without defaults that come after arguments with
defaults in function definitions, such as `y` in `function(x = 1, y)`.

This rule does not report:

- The `...` argument. Arguments after `...` are still checked.
- The last argument `value` of a replacement function, such as
  `` `f<-` <- function(x, i = 1, value) ``. R always passes the new value
  as this last argument, so it can't move.

## Why is this bad?

R matches unnamed arguments by position. When a required argument comes
after an optional one, callers can't pass it by position without also
passing the optional argument, so they have to name it. Putting required
arguments first also shows at a glance which arguments a call must supply.

This rule has no automatic fix because changing the argument order can
break existing calls. If the order must stay, give the argument a default
such as `NULL` and handle that case in the function body.

This rule is disabled by default.

## Example

```r
f <- function(x = 1, y) {
  x + y
}
```

Use instead:

```r
f <- function(y, x = 1) {
  x + y
}

# Or, to keep the order of the arguments:
f <- function(x = 1, y = NULL) {
  if (is.null(y)) {
    stop("`y` must be supplied.")
  }
  x + y
}
```
