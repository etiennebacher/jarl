# class_equals

::: {.callout-note title="Added in 0.0.8" .low-opacity}
:::

## What it does

Checks for `class(x) == "a"`, `class(x) != "a"`, `class(x) %in% "a"`,
`class(x) %notin% "a"`, and `identical(class(x), "a")`. Recommends
`inherits(x, "a")` or `!inherits(x, "a")` instead.

`==`, `!=`, `%in%`, and `%notin%` are only reported in the condition of an
`if` or `while` statement, possibly combined with `!`, `&&`, `||`, `&`, or
`|`.

## Why is this bad?

An R object can have several classes. Then, `class(x) == "a"` returns one
boolean value per class, and an `if` or `while` condition fails with an
error. Similarly, `identical(class(x), "a")` is `FALSE` as soon as `x` has
another class.

`inherits(x, "a")` checks whether any of the classes of `x` is `"a"`.

This rule has an unsafe automatic fix because `inherits()` is not
strictly equivalent to the original code. For instance,
`identical(class(x), "data.frame")` is `FALSE` if `x` is a tibble, but
`inherits(x, "data.frame")` is `TRUE`.

## Example

```r
x <- lm(drat ~ mpg, mtcars)
class(x) <- c("my_class", class(x))

if (class(x) == "lm") {
  # <do something>
}

identical(class(x), "foo")
```

Use instead:
```r
x <- lm(drat ~ mpg, mtcars)
class(x) <- c("my_class", class(x))

if (inherits(x, "lm")) {
  # <do something>
}

inherits(x, "foo")
```

## References

See `?inherits`
