# pipe_call

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for `magrittr` pipes (`%>%`, `%!>%`, `%T>%` and `%<>%`) whose
right-hand side is a function rather than a call:

- a bare name, such as `x %>% sum`;
- a function from a package, such as `x %>% base::sum`;
- a function extracted from an object with `$` or `@`, such as
  `x %>% fns$sum` or `x %>% obj@fun`.

## Why is this bad?

`magrittr` pipes allow function names without parentheses on the right hand
side, which may hurt readability and create confusion, especially since the
native R pipe (`|>`) only accepts function calls with parentheses on the right
hand side.

This rule has a safe automatic fix that adds `()` where possible.

## Example

```r
x %>% sum
x %>% base::sum
```

Use instead:

```r
x %>% sum()
x %>% base::sum()
```
