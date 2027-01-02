# unused_argument

::: {.callout-note title="Added in development version" .low-opacity}
:::

## What it does

Checks for function arguments that are never used in the function.

## Why is this bad?

An unused argument is misleading: users can set it, but this has no effect.
It is often a leftover from a previous version of the function, or a sign
that the function ignores a value by mistake.

An argument that is always overwritten before being read is also reported,
because the value passed by the user is lost.

No automatic fix is provided because removing an argument also requires
updating the calls to this function.

## Details

Jarl can't always know whether an argument is used. No argument is reported
if the function calls `match.call()`, `environment()`, `UseMethod()`,
`get()`, or another function that can read arguments without naming them. The
list of those functions can be customised, see the configuration options
below. Arguments that appear in quoted code, such as `quote(x + 1)`, are not
reported either.

In a function that passes `...` to another function, an unused argument can be
there on purpose, to keep it out of `...`. Jarl can't detect this intention, so
it reports the argument.

Some functions must accept arguments that they don't need. Therefore, this
rule ignores:

- functions that are not assigned to a name, such as
  `lapply(x, function(i) 1)`;
- functions used without being called directly, such as `f` in
  `lapply(x, f)`, `g <- f`, `function(callback = f)`, or
  `do.call("f", args)`. In a package, this can be in any file of the `R/`
  folder. Otherwise, it must be in the same file;
- S3 methods, such as `print.foo()`. The generic must come from a package
  attached by default in R, be defined in the same file, or appear in the
  NAMESPACE file. Methods registered with `s3_register()`, such as
  `vctrs::s3_register("dplyr::filter", "my_class")`, are also ignored;
- package hooks, such as `.onLoad()`;
- functions whose body is empty, is `NULL`, or only throws an error, such as
  `function(x) stop("Not implemented")`. To add functions that throw an error,
  use the option `extend-stopping-functions` of the rule
  [`unreachable_code`](unreachable_code.md);
- functions that call `.Defunct()`, unless this call is nested in other code
  such as `if`.

The `...` argument is never reported.

## Configuration options

The operation of the `unused_argument` rule can be customised in the [configuration file](../reference/config-file.md).

Some functions can read the arguments of the function that calls them without
naming them, for example `match.call()` or `environment()`. If a function body
contains a call to one of them, Jarl can't know which arguments are used, so it
doesn't report any.

Use `capturing-functions` to fully replace the default list of such functions.
Use `extend-capturing-functions` to add to the default list. Specifying both is
an error.

Function names in `capturing-functions` or `extend-capturing-functions` also
match namespaced calls, e.g. `capturing-functions = ["current_env"]` will match
`current_env()` and `rlang::current_env()`.

`environment()` only counts when it has no arguments, because `environment(fn)`
returns the environment of another function.

### Default values

```toml
capturing-functions = [
    # The call or the function itself
    "match.call",
    "sys.call",
    "sys.function",
    "nargs",
    "call_match",       # from {rlang}
    "current_call",     # from {rlang}
    "current_fn",       # from {rlang}
    # The environment
    "environment",
    "sys.frame",
    "sys.frames",
    "current_env",      # from {rlang}
    # Dispatch to another function with the same arguments
    "UseMethod",
    "NextMethod",
    "standardGeneric",
    "callGeneric",
    "callNextMethod",
    "S7_dispatch",      # from {S7}
    # Lookup by name
    "get",
    "get0",
    "mget",
    "dynGet",
    "exists",
    "ls",
    # Evaluation of code built elsewhere
    "eval",
    "evalq",
    "eval_bare"         # from {rlang}
]
```

### TOML settings

```toml
[lint]
...

[lint.unused_argument]
# `capture_args()` is a custom function that reads the caller's environment.
extend-capturing-functions = ["capture_args"]
```

## Example

```r
add <- function(x, y, na.rm = FALSE) {
  x + y
}
```

Use instead:

```r
add <- function(x, y) {
  x + y
}
```
