# numeric_leading_zero

::: {.callout-note title="Added in 0.0.19" .low-opacity}
:::

## What it does

Checks for numeric literals that start with `.`, such as `.1`, `.5e3L`,
or `.2i`.

## Why is this bad?

While `.1` and `0.1` mean the same thing, the latter is easier to read due
to the small size of the `.` glyph.

## Example

```r
x <- .1
```

Use instead:
```r
x <- 0.1
```
