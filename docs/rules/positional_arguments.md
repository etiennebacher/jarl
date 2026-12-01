# positional_arguments

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Reports function calls that use more than a configurable number of positional
(unnamed) arguments.

## Why is this bad?

Relying on argument position forces the reader to remember the function's
signature to understand what each value means, and makes calls fragile to
changes in the argument order. Naming the arguments documents intent at the
call site and is more robust.

Functions whose positional arguments are idiomatic, such as `c()`,
`paste()` and `paste0()`, are skipped by default. The `...` argument is not
counted as a positional argument.

This rule does not have an automatic fix.

## Configuration options

The operation of the `positional_arguments` rule can be customised in the [configuration file](../reference/config-file.md).

Use `max-positional-args` to control how many positional (unnamed) arguments
a call may have before it is reported.

Use `skipped-functions` to fully replace the default list of functions whose
positional arguments are allowed. Use `extend-skipped-functions` to add to
the default list. Specifying both is an error.

### Default values

```toml
max-positional-args = 4
skipped-functions = [
    "apply",
    "c",
    "cat",
    "cbind",
    "cbind.data.frame",
    "file.path",
    "gettextf",
    "gsub",
    "ifelse",
    "ISOdatetime",
    "lapply",
    "list",
    "message",
    "paste",
    "paste0",
    "rbind",
    "rm",
    "sprintf",
    "stop",
    "stopifnot",
    "switch",
    "vapply",
    "warning",
    // data.table
    "fifelse",
    // dplyr
    "arrange",
    "case_when",
    "filter",
    "filter_out",
    "group_by",
    "if_else",
    "join_by",
    "relocate",
    "select",
    "tribble",
]
```

### TOML settings

```toml
[lint]
...

[lint.positional_arguments]
max-positional-args = 2
# Also allow any number of positional arguments in `my_fun()`.
extend-skipped-functions = ["my_fun"]
```

## Example

```r
grepl("a", x, TRUE, FALSE)
```

Use instead:

```r
grepl("a", x, ignore.case = TRUE, perl = FALSE)
```
