use std::collections::HashSet;

use air_r_syntax::RFunctionDefinition;
use biome_rowan::AstNode;
use jarl_semantic::SemanticInfo;
use oak_semantic::semantic_index::{DefinitionKind, SemanticIndex};

use super::signature::{ImposedSignatures, is_placeholder};
use super::usage_status::{UsageStatus, usage_status};
use crate::checker::Checker;
use crate::diagnostic::{Diagnostic, Fix, ViolationData};
use crate::rule_set::Rule;

/// <!-- docs: start -->
/// Version added: unreleased
///
/// ## What it does
///
/// Checks for function arguments that are never used in the function.
///
/// ## Why is this bad?
///
/// An unused argument is misleading: users can set it, but this has no effect.
/// It is often a leftover from a previous version of the function, or a sign
/// that the function ignores a value by mistake.
///
/// An argument that is always overwritten before being read is also reported,
/// because the value passed by the user is lost.
///
/// No automatic fix is provided because removing an argument also requires
/// updating the calls to this function.
///
/// ## Details
///
/// Jarl can't always know whether an argument is used. No argument is reported
/// if the function calls `match.call()`, `environment()`, `UseMethod()`,
/// `get()`, or another function that can read arguments without naming them. The
/// list of those functions can be customised, see the configuration options
/// below. Arguments that appear in quoted code, such as `quote(x + 1)`, are not
/// reported either.
///
/// In a function that passes `...` to another function, an unused argument can be
/// there on purpose, to keep it out of `...`. Jarl can't detect this intention, so
/// it reports the argument.
///
/// Some functions must accept arguments that they don't need. Therefore, this
/// rule ignores:
///
/// - functions that are not assigned to a name, such as
///   `lapply(x, function(i) 1)`;
/// - functions used without being called directly, such as `f` in
///   `lapply(x, f)`, `g <- f`, `function(callback = f)`, or
///   `do.call("f", args)`. In a package, this can be in any file of the `R/`
///   folder. Otherwise, it must be in the same file;
/// - S3 methods, such as `print.foo()`. The generic must come from a package
///   attached by default in R, be defined in the same file, or appear in the
///   NAMESPACE file. Methods registered with `s3_register()`, such as
///   `vctrs::s3_register("dplyr::filter", "my_class")`, are also ignored;
/// - package hooks, such as `.onLoad()`;
/// - functions whose body is empty, is `NULL`, or only throws an error, such as
///   `function(x) stop("Not implemented")`. To add functions that throw an error,
///   use the option `extend-stopping-functions` of the rule
///   [`unreachable_code`](unreachable_code.md);
/// - functions that call `.Defunct()`, unless this call is nested in other code
///   such as `if`.
///
/// The `...` argument is never reported.
///
/// ## Example
///
/// ```r
/// add <- function(x, y, na.rm = FALSE) {
///   x + y
/// }
/// ```
///
/// Use instead:
///
/// ```r
/// add <- function(x, y) {
///   x + y
/// }
/// ```
/// <!-- docs: end -->
pub fn unused_argument(
    info: &SemanticInfo<'_>,
    semantic: &SemanticIndex,
    package_value_uses: &HashSet<String>,
    checker: &mut Checker,
) -> anyhow::Result<()> {
    let capturing_functions = &checker.rule_options.unused_argument.capturing_functions;
    let stopping_functions = &checker.rule_options.unreachable_code.stopping_functions;
    // Walking the whole file is only useful if an argument looks unused.
    let mut signatures: Option<ImposedSignatures> = None;
    let mut diagnostics = Vec::new();

    for scope_id in info.scope_ids() {
        for (definition_id, definition) in semantic.definitions(scope_id).iter() {
            let DefinitionKind::Parameter(parameter) = definition.kind() else {
                continue;
            };
            let name = semantic
                .symbols(scope_id)
                .symbol(definition.symbol())
                .name();
            if name == "..." || info.is_in_nse(definition.range()) {
                continue;
            }
            let Some(function) = parameter
                .to_node(info.root())
                .syntax()
                .ancestors()
                .find_map(RFunctionDefinition::cast)
            else {
                continue;
            };

            let status = usage_status(
                info,
                semantic,
                (scope_id, definition_id),
                &function,
                name,
                capturing_functions,
            )?;
            match status {
                UsageStatus::Used | UsageStatus::Unsure => continue,
                UsageStatus::Unused => {}
            }

            if signatures.is_none() {
                signatures = Some(ImposedSignatures::new(
                    info.root(),
                    semantic,
                    package_value_uses,
                    &checker.namespace_exports,
                )?);
            }
            let is_free = match &signatures {
                Some(signatures) => signatures.is_free(&function)?,
                None => false,
            };
            if !is_free || is_placeholder(&function, stopping_functions)? {
                continue;
            }

            diagnostics.push(Diagnostic::new(
                ViolationData::new(
                    Rule::UnusedArgument,
                    format!("Argument `{name}` is never used."),
                    None,
                ),
                definition.range(),
                Fix::empty(),
            ));
        }
    }

    for diagnostic in diagnostics {
        checker.report_diagnostic(Some(diagnostic));
    }
    Ok(())
}
