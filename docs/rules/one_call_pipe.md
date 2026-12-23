# one_call_pipe

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Reports a pipe with a single step that calls a function with no arguments,
such as `x |> sum()`. It checks the native pipe (`|>`) and the magrittr
pipes `%>%` and `%!>%`.

## Why is this bad?

A pipe makes a series of steps easier to read. With only one step and no
arguments, a regular function call is shorter and just as clear.

This rule has a safe fix for `|>` and `%>%`.

This rule is disabled by default.

## Example

```r
x |> sum()
1:3 %>% mean()
```

Use instead:

```r
sum(x)
mean(1:3)
```
