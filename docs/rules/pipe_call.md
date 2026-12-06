# pipe_call

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for magrittr pipes (`%>%`, `%!>%`, `%T>%` and `%<>%`) whose
right-hand side is a function rather than a call:

- a bare name, such as `x %>% sum`;
- a function from a package, such as `x %>% base::sum`;
- a function extracted from an object with `$` or `@`, such as
  `x %>% fns$sum` or `x %>% obj@fun`.

## Why is this bad?

magrittr only turns a bare name into a call. Any other expression gets the
left-hand side as its first argument, so `x %>% base::sum` runs
`` `::`(x, base, sum) `` and fails. Writing a call works in every case,
makes each step of the pipe easier to read, and matches the native pipe
`|>`, which requires a call.

The automatic fix adds `()`.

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
