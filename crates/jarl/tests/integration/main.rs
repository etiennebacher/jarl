/// Integration tests for the Jarl CLI
///
/// Directory structure inspired by:
/// https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html
///
/// Resolves problems with:
/// - Compilation times, by only having 1 integration test binary
/// - Dead code analysis of integration test helpers https://github.com/rust-lang/rust/issues/46379
mod add_jarl_ignore;
mod allow_dirty;
mod allow_no_vcs;
mod comments;
mod config;
mod edge_cases;
mod exclude;
mod help;
mod helpers;
mod incompatible_args;
mod jarl;
mod min_r_version;
mod no_default_exclude;
mod output_format;
mod per_file_ignores;
mod rmd;
mod roxygen;
mod rule;
mod rules;
mod shell_completion;
mod statistics;
mod stdin;
mod syntax_errors;
mod toml;
mod toml_hierarchical;
mod toml_rule_args;
mod undesirable_operator;
mod unused_argument;
mod unused_function;
mod unused_object;
