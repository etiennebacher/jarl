# Changelog

## Development version

### New features

* New rules:

  * `apply_paste` (#563)
  * `assignment_on_if_no_else` (#605, @christopherkenny)
  * `dollar_extraction` (#841)
  * `function_return` (#750)
  * `if_switch` (#812)
  * `implicit_drop` (#846)
  * `keyword_quote` (#825)
  * `list_comparison` (#572, @Yousa-Mirage)
  * `negative_index` (#771, @Yousa-Mirage)
  * `null_list` (#785, @JosephBARBIERDARNAL)
  * `one_call_pipe` (#737, @Yousa-Mirage)
  * `pipe_call` (#736, @Yousa-Mirage)
  * `redundant_sign_check` (#853)
  * `terminal_close` (#811)
  * `todo_comment` (#739, @Yousa-Mirage)
  * `too_many_unnamed_arguments` (#552)
  * `unnecessary_anonymous_function` (#827)

* Improved rules:

  * The `seq2` rule now also reports `seq_len(length(...))` and suggests `seq_along(...)`
    (#761, @JosephBARBIERDARNAL).
  * `outer_negation` now reports cases with `!` both inside and outside
    the call (#779, @Yousa-Mirage).
  * `any_is_na` now reports `any(is.na(x), is.na(y))` and suggests
    `anyNA(x) || anyNA(y)` (#848, @Yousa-Mirage).
  * `any_duplicated` now reports `any(duplicated(x), duplicated(y))` and suggests
    `anyDuplicated(x) > 0 || anyDuplicated(y) > 0` (#849, @Yousa-Mirage).
  * `unused_object` now detects string interpolation when the string is stored in a
    variable first, e.g. `msg <- "hi {foo}"; cli::cli_abort(msg)` (#858).

* Jarl handles parsing errors better, which may lead to more code being analysed
  in files with parsing errors (#762). Thanks to Davis Vaughan for his work
  upstream in Air and Aether.

* `undesirable_operator` now accepts inline tables in `operators` and
  `extend-operators` to attach custom messages to undesirable operators (#742).

* Jarl suggests more potential names when a rule name is unknown (#777).

* New option `ignore-roxygen` in `jarl.toml` to ignore some rules only in
  roxygen `@examples` and `@examplesIf` sections (#780).

* New CLI argument `--config` to use a specific configuration file instead of
  the discovered ones, or to override some options of the configuration, e.g.
  `--config "lint.select = ['any_is_na']"` (#804).

### Bug fixes

* The rules `coalesce`, `notin`, `grepv`, `list2df`, `lengths`, `any_is_na`,
  `length_levels`, `any_duplicated`, `sample_int`, `matrix_apply` and `nzchar`
  no longer report code that defines a function with the name of the base R
  function they suggest. Their fix would make the function call itself (#856).
  The `NA %in% x` and `NA %notin% x` checks of `any_is_na` have no fix, so they
  still report this code.

* Files with syntax errors no longer report `empty_file`, and the LSP now
  publishes recovered lint diagnostics on files with syntax errors instead of
  ignoring them (#828, @sugarzzzcccsss).

* `all_equal` now also reports `all.equal()` in parentheses, in operands of
  `&&`, `||`, `&`, and `|`, at the end of a pipe, and in `isFALSE()` with a
  named argument or a pipe, as in `a |> all.equal(b) |> isFALSE()`. Its fixes
  no longer remove comments placed after `!`, keep namespaces and line breaks,
  and add parentheses where `!` would change the meaning of the surrounding
  code (#833, @Yousa-Mirage).

* `undesirable_operator` no longer reports `:::` when it accesses the package
  the file belongs to, e.g. `mypkg:::fun()` in the tests of `mypkg` (#819).

* `implicit_assignment` no longer reports assignments in `on.exit()`, such as
  `on.exit(x <- 1)` (#818).

* R version constraints in `DESCRIPTION` that use `>`, such as `R (> 4.5.0)`,
  are now used to determine the minimum R version (here 4.5.1) (#578,
  @Yousa-Mirage).

* The fix for `class_equals` is now considered "unsafe" (#821).

* Fix `download_file` handling of binary URL suffixes, string literals, namespaces,
  and ignored `mode` arguments with external download methods (#786, @Yousa-Mirage).

* Fix `comparison_negation` precedence and tidy-evaluation handling, detect nested
  parentheses and unparenthesized comparisons, and provide safe fixes (#787,
  @Yousa-Mirage).

* Fix `outer_negation` handling of operator precedence, pipes, and `na.rm`,
  and detect parenthesized and namespace-qualified calls. Its fix is now
  unsafe because it can change warnings and errors for inputs that are not
  logical (#779, @Yousa-Mirage).

* `for_loop_index` now detects reused variables in nested expressions,
  including function definitions and variable subscripts, while ignoring
  argument labels and fixed field names (#752, @Yousa-Mirage).

* Fix `system_file` diagnostics and safe fixes for nested `file.path()` calls,
  preserving arguments and namespaces (#781, @Yousa-Mirage).

* Prevent `unused_object` from reporting objects exported by `exportPattern()`
  (#711, @Yousa-Mirage).

* Fix detection of backtick-quoted indices in `for_loop_dup_index`
  (#753, @Yousa-Mirage).

* `duplicated_arguments` doesn't error anymore if the function name is `NULL` or
  `NA`, which used to stop the analysis for the entire file (#816).

* Improve robustness of `unused_function`, leading to fewer false negatives (#822).

* `numeric_leading_zero` now also reports integer literals that start with `.`,
  such as `.5e3L` and `.5L`, and its diagnostics show the suggested number
  (#834, @Yousa-Mirage).

* `coalesce` fixes now add parentheses where needed, e.g.
  `if (is.null(x)) a + b else x` becomes `x %||% (a + b)` instead of
  `x %||% a + b`. There is no fix anymore when `x` contains a function call,
  because `%||%` evaluates `x` once instead of twice (#835, @Yousa-Mirage).

* `class_equals` now also reports comparisons in parentheses or combined with
  logical operators in `if` and `while` conditions. It doesn't report
  `"a" %in% class(x)` anymore (#837, @Yousa-Mirage).

* `dplyr_filter_out`, `dplyr_group_by_ungroup`,  and `rep_times_ignored` now
  recognize argument names in backticks or quotes, such as `` `.by` = grp ``
  (#847, @Yousa-Mirage).

* `any_duplicated`, `any_is_na`, `condition_message`, `expect_match`,
  `expect_no_match`, `length_levels`, and `which_grepl` don't drop arguments in
  pipes anymore. They now also report the same patterns with `%>%`
  (#845, @Yousa-Mirage).

* `any_is_na` doesn't report `any()` with named arguments other than `na.rm`
  now. It also doesn't fix `NA %in% x` and `NA %notin% x` anymore, because they
  may differ from `anyNA(x)` when `x` is a data frame or contains `NaN`
  (#848, @Yousa-Mirage).

* `any_duplicated` fixes now add parentheses where needed. It also doesn't
  report `any()` with named arguments other than `na.rm` anymore
  (#849, @Yousa-Mirage).

## 0.7.1

This release doesn't contain any change compared to the 0.7.0 release found on Github.

For releases found on PyPI, 0.7.1 contains the fix in https://github.com/etiennebacher/jarl/commit/9ad3bd56c141673bbcbd47f99e6878007a6fa6a8 and 0.7.0 doesn't.
This fix was made shortly after 0.7.0 was released, so I wanted to backport it and release a new 0.7.0.
However, PyPI doesn't allow to publish twice the same version, even if the first release is deleted.
Therefore, I release 0.7.1 so that all releases with 0.7.1 match, no matter where they are installed from.

## 0.7.0

::: {.callout-note icon=false title="Released on 2026-10-20" .low-opacity}
:::

### Breaking changes

* The command-line argument `--assignment` and the `jarl.toml` argument `assignment`
  (both deprecated since 0.5.0) are removed. Use the rule-specific option
  `[lint.assignment]` in `jarl.toml` instead (#663, #758).

* The rule `browser` (deprecated since 0.5.0) is removed. Use the rule
  `undesirable_function` instead (#757).

* A fix can now edit several places of a file at once, so in the `json` output
  format the `fix` object contains a list of edits instead of a single
  `content`/`range` pair (#700):

  ```json
  "fix": { "edits": [ { "range": [0, 13], "content": "anyNA(x)" } ], "to_skip": false }
  ```

### Deprecations

* The `internal_function` rule is deprecated and disabled by default. Use
  `undesirable_operator` instead (#657).

### New and improved rules

* New rules:

  * `consecutive_signs` (#745, @Yousa-Mirage)
  * `cyclomatic_complexity` (#731)
  * `library_call` (#701)
  * `undesirable_operator` (#657, @christopherkenny)
  * `yoda_condition` (#733, @Yousa-Mirage)

* Improved rules:

  * `expect_length` no longer reports cases where `length()` is in the `expected`
    argument, e.g. `expect_equal(nrow(x), length(y))` (#684).

  * `nzchar` now also reports comparisons of `nchar(x)` with zero, such as
    `nchar(x) == 0`, and its fixes preserve missing values with
    `keepNA = TRUE` (#705, @Yousa-Mirage).

  * The `expect_type` rule no longer lints `expect_true(is.null(x))`, which was
    already reported by the `expect_null` rule (#680, @Yousa-Mirage).

### Other improvements

* `jarl check --stdin-file-path <PATH>` lints code read from stdin, using `<PATH>`
  for config discovery, package detection, `exclude` patterns and diagnostics (#749).

* The config file can be named `.jarl.toml` as well as `jarl.toml`. Both names
  are equivalent, and a directory containing both is now an error instead of
  silently using `jarl.toml` (#717).

* Only use placeholder text in messages and suggestions (#722).

* The LSP now also publishes diagnostics when opening a file (#685).

* The CLI now prints a message suggesting `fix-roxygen = true` when some fixes
  cannot be applied because the violation is in part of `@examples` (#702).

* The JSON output now contains information on the fix ("safe", "unsafe", or "none")
  (#747) and reports more information on syntax errors (`message`, `range`, `location`)
  (#748).

### Bug fixes

* Fix `string_boundary` false positives for mismatched substring widths and
  reordered named arguments, and mark its fixes as unsafe (#698, @Yousa-Mirage).

* Prevent `unused_function` and `unused_object` from falsely reporting non-ASCII
  names (#706, @Yousa-Mirage).

* Recognize parenthesized `TRUE` conditions in `repeat` and preserve loop body
  comments when applying fixes (#754, @Yousa-Mirage).

* Handle uppercase `.RMD`/`.QMD` extensions (and any other letter-case variant)
  files consistently (#709, @Yousa-Mirage).

* Prevent the `nzchar` rule from treating quote characters as empty strings and
  support empty raw string literals (#696, @Yousa-Mirage).

* Jarl now properly checks the components of selector, extraction, and namespace
  AST nodes (`[[`, `@`, `$`, `::`, `:::`) (#697, @Yousa-Mirage).

* The `github` and `sarif` output formats now report parsing errors to stderr
  instead of silently dropping them (#695, @Yousa-Mirage).

* Prevent the `sample_int` rule from panicking on calls with missing arguments
  (#687, @Yousa-Mirage).

* Prevent the `outer_negation` rule from rewriting unary `+` and `-` expressions
  as logical negations (#688, @Yousa-Mirage).

* Prevent fixes for `any_is_na`, `any_duplicated`, and `condition_message`
  from dropping extra unnamed arguments (#677, @Yousa-Mirage).

* The `lengths` rule no longer crashes on calls where `X` is missing from the
  syntax tree, e.g. `sapply(FUN = length)` or `x |> sapply(FUN = length)`. The
  autofix now also produces `lengths(x)` instead of the invalid
  `lengths(X = x)` when `X` is passed by name (#671, @Yousa-Mirage).

* Fix language server suppression quickfix positions for non-ASCII text and
  Rmd/Qmd chunk insertion positions (#676, #708, @Yousa-Mirage).

* Prevent `unused_function` and `unused_object` from falsely reporting non-ASCII
  names (#706, @Yousa-Mirage).

* Ensure that `--fix` works with multi-byte characters (#672, @Yousa-Mirage).

* Avoid invalid `literal_coercion` fixes for strings containing quotes
  (#678, @Yousa-Mirage).

* The `pipe_consistency` rule no longer emits invalid fixes when converting
  `magrittr` pipes with a non-call RHS, such as `x %>% sum` (#683, @Yousa-Mirage).

* Prevent incorrect `dplyr_filter_out` fixes caused by matching `is.na()` guard
  arguments as substrings of other identifiers (#681, @Yousa-Mirage).

* In R Markdown and Quarto documents, `unreachable_code` no longer reports code
  in chunks following a chunk that would stop evaluation but is either unevaluated or
  has `error: true` (#724).

## 0.6.0

::: {.callout-note icon=false title="Released on 2026-08-24" .low-opacity}
:::

### Breaking changes

* The JSON output produced with `--output-format json` has changed. In `fix`, the
  fields `start` and `end` are replaced by a field `range` that contains the
  two values (#650).

### New and improved rules

* New rules:

  * `condition_call` (#503)
  * `condition_message` (#545)
  * `empty_file` (#477, @JosephBARBIERDARNAL)
  * `expect_s4_class` (#553, @Yousa-Mirage)
  * `glue` (#484, @novica)
  * `if_not_else` (#551)
  * `literal_coercion` (#504)
  * `missing_argument` (#506)
  * `nested_pipe` (#516)
  * `notin` (#459, @Yousa-Mirage)
  * `pipe_consistency` (#482)
  * `pipe_return` (#502)
  * `rep_times_ignored` (#556, @Yousa-Mirage)
  * `stopifnot_all` (#547, @Yousa-Mirage)
  * `strings_as_factors` (#546, @Yousa-Mirage)
  * `unnecessary_parentheses` (#510, @JosephBARBIERDARNAL)
  * `unused_object` (#589)

* Improved rules:

  * `any_is_na` now also reports `NA %notin% x` cases (#470, @Yousa-Mirage)
  * `equals_na` now also reports `x %notin% NA` cases (#469, @Yousa-Mirage)
  * `expect_s3_class` now also reports `expect_true(is.<class>(x))`,
    `expect_true(inherits(x, class))`, and dynamic class expressions. Dynamic
    class expressions are reported without an automatic fix (#555, @Yousa-Mirage).
  * Four more functions skipped by default from `implicit_assignment`: `expect_silent()`
    (from `testthat`), `expect_defunct()` and `expect_deprecated()` (from `lifecycle`),
    and `try()` (#543, @maelle, #654).
  * `outdated_suppression` now has a safe fix that removes the unused
    suppression comment (or comments if `# jarl-ignore-start` and `# jarl-ignore-end`
    are used) (#638).
  * `which_grepl` now supports named `which(x = ...)` arguments and native pipe
    chains such as `x |> grepl(pattern = ...) |> which()`. Calls with additional
    `which()` arguments are reported without an automatic fix (#560, @Yousa-Mirage).


### CLI improvements

* The CLI now gives suggestions when some rule names don't exist (#501).

* New CLI argument `--exclude` to exclude files or directories from the checks,
  mirroring the `exclude` argument in `jarl.toml` (#520).

* Passing `--statistics` in the CLI now indicates which violations have an automatic
  unsafe fix (#554).

* Jarl now reports rule violations in files that contain syntax errors and provides
  clearer messages for syntax errors (#538, #569).

* New `--output-format sarif` to export to [SARIF](https://github.com/microsoft/sarif-tutorials)
  (#508, @dieghernan).

* Clearer output for `jarl check --help` (#521).

* New command `jarl rule <rule_name>` to print a rule's documentation in the
  terminal, for example `jarl rule any_is_na` (#566).

* Jarl now provides shell completions for `bash`, `zsh`, `fish`, `powershell`,
  and `elvish`. See [Shell completions](howto/shell-completions.md) for more
  information (#567).


### TOML improvements

* New argument `[lint.per-file-ignores]` in `jarl.toml` to deactivate rules on
  specific files (#500).

* New argument `skipped-functions` for the `true_false_symbol` rule in `jarl.toml`
  to list functions whose arguments are allowed to contain the `T` and `F`
  symbols (#542).

* `undesirable_function` now accepts inline tables in `functions` and
  `extend-functions` to attach custom suggestions to undesirable functions
  (#726).


### Other improvements

* Several new ways to install Jarl:

  - it is available on PyPI under the name `jarl-linter`, enabling its
    installation via `uv`, `pipx`, and other tools (#466).
  - it is available on `conda-forge`, enabling its installation via `mise` and
    `pixi` (@salim-b).
  - it is available on Homebrew, enabling its installation via `brew`.

* Fixed outdated paths in the contributing guide (#658, @christopherkenny).


### Bug fixes

* `--statistics` now reports syntax errors and returns a non-zero status when
  parsing fails (#577, @Yousa-Mirage).

* `--fix-only` now implies `--fix` and no longer applies unsafe fixes by default
  (#579, @Yousa-Mirage).

* Jarl now checks rule violations inside expressions on the left-hand side of
  `[`, `[[`, `$`, and `@` (#581, @Yousa-Mirage).

* `true_false_symbol` no longer reports `T` and `F` when they are used as
  objects in subset expressions, such as `T[1:2]` (#582, @Yousa-Mirage).

* `implicit_assignment` no longer flags chained assignments like
  `if (TRUE) a <- b <- 1`, aligning with `lintr` behavior (#480, @atsyplenkov).

* Automatic fixes now skip rewrites when comments are inside the rewritten
  expression, while still allowing leading and trailing comments (#461, @Yousa-Mirage).

* Suppression comments in `@examples` and `@examplesIf` now work correctly (#443).

* Fix alignment of diagnostic in console when source uses tabs (#445, #559).

* Files that have "Generated by"  in their first comment are ignored by Jarl (#486).

* Fixed `unreachable_code` that was not running on braced expressions (#512).

* Fixed false positives in `assignment` rule. Jarl could recommend replacing `<-`
  by `=` in places where this would change the meaning of the code (#515).

* `implicit_assignment` now includes `alist()`, `expect_no_condition()`,
  `expect_no_warning()`, `expect_no_error()`, `expect_no_message()`, and
  `expect_no_match()` in the list of functions skipped by default (#527, #639).

* Jarl no longer fails to parse `...()` (#584, @Yousa-Mirage).

* `redundant_equals` now skips cases that use `rlang`'s `!!` and `!!!` operators
  (#625).

* The fix for `comparison_negation` is now considered "unsafe" because it can
  produce different output depending on operator precedence around the
  comparison (#632).

* Fix the detection of `Depends: R (>= x.y.z)` in some cases (#641).

* Replace panic by a proper error if `jarl.toml` is unreadable, for instance
  because of a permission error (#645).

* Ensure the LSP has the same file selections and exclusions capabilities as the
  CLI (#647).

## 0.5.0

::: {.callout-note icon=false title="Released on 2026-03-24" .low-opacity}
:::

### Deprecations

* The command-line argument `--assignment` and the `jarl.toml` argument `assignment`
  are both deprecated. Instead, you should use the following code in `jarl.toml`:
  ```
  [lint.assignment]
  operator = "<-" # or "="
  ```
  More info on these rule-specific options in `jarl.toml` in the "Features"
  section below (#334).

* The rule `"browser"` is deprecated. Calls to `browser()` are now detected with
  the rule `"undesirable_function"` (#336).

### Features

* `jarl.toml` now accepts rule-specific options in subsections `[lint.<rule_name>]`,
  such as:
  ```
  [lint]
  ...

  # In the rule `duplicated_arguments`, do not report calls to `my_function()`
  # and `list()` where multiple arguments have the same name.
  [lint.duplicated_arguments]
  extend-skipped-functions = ["my_function", "list"]
  ```
  These options are listed in the [Configuration page](https://jarl.etiennebacher.com/reference/config-file) (#333).

* Jarl now also analyzes piped functions, e.g. the following code is reported by
  the `any_is_na` rule:
  ```r
  is.na(x) |> any()

  x |> is.na() |> any()
  ```
  (#338).

* Jarl now checks R code in more places:

  - chunks in Quarto and R Markdown documents.
    More information in the ["R Markdown and Quarto"](https://jarl.etiennebacher.com/howto/rmarkdown-quarto) section (#50).
  - `@examples` and `@examplesIf` sections in `roxygen2` comments (#385).

* Added support for multiple `jarl.toml`, i.e. each file now uses the nearest
  `jarl.toml`. For example, Jarl can check a folder where several subfolders have
  their own `jarl.toml` (before, this would error). (#353)

* New option `include` in `jarl.toml`, to complement `exclude` (#349).

* New rules:

  - `dplyr_filter_out` (#393)
  - `dplyr_group_by_ungroup` (#395)
  - `duplicated_function_definition` (#358)
  - `expect_match` (#364, @bjyberg)
  - `expect_no_match` (#368, @bjyberg)
  - `invalid_chunk_suppression` (#350)
  - `nzchar` (#406, @maelle)
  - `quotes` (#381, @bjyberg)
  - `undesirable_function` (replaces `browser`) (#336)
  - `unused_function` (#362)

* The output in terminal with output format `full` or `concise` is now organized
  in multiple sections (summary, warnings, notes) (#366).

* Hovering a diagnostic now shows the rule name (#377).

* Jarl can be used with `pre-commit` and `prek`, see [Pre-commit tools](https://jarl.etiennebacher.com/howto/precommit) (#379).

* The CLI now errors early when some incompatible arguments are used (#437).

### Bug fixes

* `fixed_regex` could loop infinitely trying to add `fixed = TRUE`. This is
  fixed (#388).

* Some fixes to ensure that automatic fixes don't introduce new violations or
  new parsing errors (#389).

* Suppression comments now work better when inserted in piped chains (#397).

* Fix a wrong parsing error when using `next()` or `break()` (#417).

## 0.4.0

::: {.callout-note icon=false title="Released on 2026-02-05" .low-opacity}
:::

### Breaking changes

- The support for comments to hide violations (aka *suppression comments*, aka
  `# nolint` comments in `lintr`) has been entirely reworked (#218). It is no
  longer compatible with `lintr`'s comments. Instead, Jarl now uses `# jarl-ignore`
  comments and follows different rules regarding the syntax and location of those
  comments. Detailed documentation is available in the section
  ["Suppression comments"](https://jarl.etiennebacher.com/howto/suppression-comments)
  on the website. As part of this rewrite, the following rules have been added:

  - `blanket_suppression` (#243)
  - `misnamed_suppression` (#309)
  - `misplaced_file_suppression` (#305)
  - `misplaced_suppression` (#307)
  - `unexplained_suppression` (#304)
  - `unmatched_range_suppression` (#312)
  - `unused_suppression` (#310)

### Features

- New CLI argument `--statistics` to show the number of violations per rule instead
  of the details of each violation. Jarl prints a hint to use this argument when
  more than 15 violations are reported (only when `--output-format` is `concise`
  or `full`). This value can be configured with the environment variable
  `JARL_N_VIOLATIONS_HINT_STAT`. (#250, #266)

- Jarl now looks in parent folders for `jarl.toml`. It searches until the user
  config folder is reached (the location of this folder depends on the OS:
  `~/.config` on Unix and `~/AppData/Roaming` on Windows). Jarl uses the first
  `jarl.toml` that is found. This is useful to store settings that should be
  common to all projects (e.g. `assignment = "<-"`) without creating a
  `jarl.toml`, which is a common situation for standalone R scripts. (#253)

- New rules:
  - `equals_nan` (#284)
  - `equals_null` (#283)
  - `for_loop_dup_index` (#327)
  - `if_always_true` (#311, @bjyberg)
  - `internal_function` (#291)
  - `redundant_ifelse` (#260)
  - `unnecessary_nesting` (#268)
  - `unreachable_code` (#261)

- When the output format is `full` or `concise`, rule names now have a hyperlink
  leading to the website documentation (#278).

- `any_is_na` now reports `NA %in% x` (#286).

### Other changes

- The following rules are now disabled by default. They still exist and the user
  can choose to use them, but they were deemed too noisy for limited benefit to
  be enabled by default:
  - `assignment` (#258)
  - `fixed_regex` (#279)
  - `sample_int` (#262)

- `equals_na` now reports `x %in% NA` cases, as documented (#285).

- There are now binaries available for `linux-musl` (`x64` and `arm64`) (#287).

### Bug fixes

- When `output-format` is `json` or `github`, additional information displayed in
  the terminal (e.g. timing) isn't included anymore to avoid parsing errors (#254).

- Fixed a bug in the number of "fixable diagnostics" reported when the arg
  `fixable` is present in `jarl.toml` but `--fix` is not passed (#255).

- `fixed_regex` is now correctly classified as "Performance" instead of
  "Readability" rule internally (#279).

- Default values of function parameters are now analyzed too (#282).

- `duplicated_arguments` doesn't report anymore cases where argument names `"`
  and `'` were conflated, e.g.

  ```r
  switch(x, `"` = "double", `'` = "single")
  ```
  (#288).

### Documentation

- New section in the `Integrations` page to show how to use Jarl in various
  CI/CD platforms (#289, @philipp-baumann).

## 0.3.0

::: {.callout-note icon=false title="Released on 2025-12-17" .low-opacity}
:::

### Breaking changes

- Jarl now excludes by default file paths matching the following patterns:
  `.git/`, `renv/`, `revdep/`, `cpp11.R`, `RcppExports.R`, `extendr-wrappers.R`,
  and `import-standalone-*.R`.

  A new CLI argument `--no-default-exclude` can be used to check those files as
  well. This argument overrides the `default-exclude = true` option when set in
  `jarl.toml` (#178, @novica).

### Features

- `--output-format json` now contains two fields `diagnostics` and `errors` (#219).
- Better support for namespaced function calls, both when reporting violations
  and when fixing them (#221).
- The `class_equals` rule now also reports cases like `identical(class(x), "foo")`
  and `identical("foo", class(x))` (#234).
- New rules:
  - `expect_s3_class` (#235)
  - `expect_type` (#226)
  - `fixed_regex` (#227)
  - `sprintf` (#224)
  - `string_boundary` (#225)
  - `vector_logic` (#238)

### Fixes

- `# nolint` comments are now properly applied to nodes that are function arguments, e.g.
  ```r
  foo(
    # nolint
    any(is.na(x))
  )
  ```
  does not report a violation anymore (#229).

### Other changes

- `expect_named` no longer reports cases like `expect_equal(x, names(y))` because
  rewriting those as `expect_named(y, x)` would potentially change the intent of
  the test and the way it is read (#220).

## 0.2.1

::: {.callout-note icon=false title="Released on 2025-11-29" .low-opacity}
:::

### Other

- Important performance improvement when using `--fix`, in particular in projects with many R files (#217).

## 0.2.0

::: {.callout-note icon=false title="Released on 2025-11-28" .low-opacity}
:::

### Breaking changes

- For consistency between CLI arguments and `jarl.toml` arguments, the following CLI arguments are renamed (#199):
  - `--select-rules` becomes `--select`
  - `--ignore-rules` becomes `--ignore`
  - `--assignment-op` becomes `--assignment`

### Features

- New argument `extend-select` in `jarl.toml` and `--extend-select` in the CLI to select additional rules on top of the existing selection. This can be useful to select opt-in rules in addition to the default set of rules (#193).
- Added support for `seq` and `seq2` rules (#187).
- Added support for several rules related to `testthat`. Those rules are disabled by default and can be enabled by combining `select` or `extend-select` with the rule name or the `TESTTHAT` group rule name. Those rules are:
  - `expect_length` (#211)
  - `expect_named` (#212)
  - `expect_not` (#204)
  - `expect_null` (#202)
  - `expect_true_false` (#191)

### Fixes

- `implicit_assignment` no longer reports cases inside `quote()` (#209).

### Documentation

- Added section on Neovim to the [Editors](https://jarl.etiennebacher.com/howto/editors) page (#188, @bjyberg).
- Added page "Tutorial: add a new rule" (#183).

## 0.1.2

::: {.callout-note icon=false title="Released on 2025-11-23" .low-opacity}
:::

### Features

- Added support for `list2df` rule (#179).
- Added support for `browser` rule (#185, @jonocarroll).
- Added support for `system_file` rule (#186).

### Fixes

- (Hopefully) Fixed wrong printing of ANSI characters in multiple terminals on Windows (#179, thanks @novica for the report).

### Documentation

- Added sections on RStudio and Helix to the [Editors](https://jarl.etiennebacher.com/howto/editors) page.
- Added installation instructions using Scoop on Windows.

## 0.1.1

::: {.callout-note icon=false title="Released on 2025-11-20" .low-opacity}
:::

### Fixes

- Fix discovery of `jarl.toml` by the Jarl extension (#175, thanks @DavisVaughan for the report).
- Rule `duplicated_argument` no longer reports `cli_` functions where multiple arguments have the same name (#176, thanks @DavisVaughan for the report).

### Documentation

- The docs of `assignment` rule now explain how to change the preferred assignment operator.

## 0.1.0

::: {.callout-note icon=false title="Released on 2025-11-19" .low-opacity}
:::

First release (announced)
