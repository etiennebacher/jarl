# Jarl project instructions

## Repository structure

- `crates/`: the Rust code, in four crates.
  - `jarl`: the command-line tool. Its integration tests are in
    `tests/integration/`.
  - `jarl-core`: the linting engine. Each rule is in
    `src/lints/<group>/<rule_name>/`.
  - `jarl-semantic`: the semantic layer. It uses oak to find out which
    definitions are used.
  - `jarl-lsp`: the language server, used by the editor extensions.
- `editors/`: the extensions for VS Code and Positron (`code/`) and for Zed
  (`zed/`).
- `docs/`: the website, built with Quarto. `docs/make_docs.R` creates the
  rule pages in `docs/rules/` from the rule docs in the Rust code. Don't edit
  `docs/rules/` by hand.
- `python/`: the Python package (`jarl-linter`) that installs the
  command-line tool with `pip` or `uv`.
- `xtask/`: scripts that generate code. For now, they only regenerate
  `artifacts/jarl.schema.json`, the schema of `jarl.toml`.
- `ark/`: a local clone of oak, used through path dependencies. It is not
  part of this repository. Don't change it.
- `.github/workflows/`: the CI jobs, such as tests, Clippy, benchmarks,
  ecosystem checks and releases.

## `just` commands

Always run the matching `justfile` command when it applies:
- `just lint-fix`: after any change to Rust code. It applies Clippy's fixes,
  then runs `cargo fmt`.
- `just document --no-quarto`: after you add, rename or remove a rule, or
  change the rule docs between `<!-- docs: start -->` and
  `<!-- docs: end -->`. It updates the list of rules and the rule pages in
  `docs/rules/`, without building the website.
- `just gen-schema`: after you change the `jarl.toml` options, such as a
  rule's `*Options` type. It regenerates `artifacts/jarl.schema.json`.

Don't run these unless the user asks:
- `just set-rule-versions`, which is only for releases;
- `just install-binary` and the `*-positron-extension` commands, which
  install things on the user's machine.

## Tests

- Put the tests of each rule in its `mod.rs` file.
- For cases that should not be reported, you can loop over them and pass each
  one to `expect_no_lint()`.
- Don't write a custom `expect_lint()`. Test every case that should be
  reported with an inline snapshot.
- Put the snapshots of automatic fixes in separate snapshot files, not
  inline.
- Keep integration tests for general behaviour. Only test a single rule there
  if it is hard to test otherwise, for example because it needs a package
  structure.
- Don't use `\n` in the R code of a test. Break the lines in the string
  instead.

## Comments

Write code comments (`//`, `///`, `//!`) in plain language, following ISO
24495-1:2023. This doesn't apply to external documentation:
- the rule docs between `<!-- docs: start -->` and `<!-- docs: end -->`;
- the CLI help text;
- the files in `docs/`.

Follow these rules:
- Start a doc comment with what the item does, using a verb: "Return…",
  "Mark…", "Record…".
- Write one idea per sentence. Split long sentences instead of chaining
  clauses with dashes, semicolons or parentheses.
- Use lists for parallel items, such as cases, conditions or steps.
- Prefer common words over jargon: "cache" rather than "memo", "absolute path"
  rather than "absolutized", "visible" rather than "live".
- Use the active voice and say who does what: "Oak reads the file…", "We
  record…".
- Give a short R example when it makes a case clearer.
- Explain something once, and link to it elsewhere (``[`item`]``).
