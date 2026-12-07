# too_many_unnamed_arguments

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Reports function calls that use more than a configurable number of unnamed
arguments.

## Why is this bad?

Relying on argument position forces the reader to remember the function
definition to understand what each value means. It also makes calls
fragile to changes in the argument order, for instance if the function is
updated in the future. Explicitly naming arguments in the function call
improves both readability and robustness of code.

This rule does not have an automatic fix.

## Configuration options

The operation of the `too_many_unnamed_arguments` rule can be customised in the [configuration file](../reference/config-file.md).

Use `max-unnamed-args` to control how many unnamed arguments
a call may have before it is reported.

Use `skipped-functions` to fully replace the default list of functions whose
unnamed arguments are allowed. Use `extend-skipped-functions` to add to
the default list. Specifying both is an error.

### Default values

```toml
max-unnamed-args = 4
skipped-functions = [
    ".C",
    ".Call",
    ".External",
    ".External2",
    ".Fortran",
    ".Internal",
    "apply",
    "c",
    "cat",
    "cbind",
    "cbind.data.frame",
    "file.path",
    "gettextf",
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
    # dplyr
    "arrange",
    "case_when",
    "filter",
    "filter_out",
    "group_by",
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

[lint.too_many_unnamed_arguments]
max-unnamed-args = 2
# Also allow any number of unnamed arguments in `my_fun()`.
extend-skipped-functions = ["my_fun"]
```

## Example

```r
sub("a", "b", x, TRUE, FALSE)
```

Use instead:

```r
sub("a", "b", x, ignore.case = TRUE, perl = FALSE)
```
