//! Whether a function uses one of its arguments.

use std::collections::HashSet;

use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList};
use jarl_semantic::SemanticInfo;
use oak_core::syntax_ext::RIdentifierExt;
use oak_semantic::DefinitionId;
use oak_semantic::semantic_index::{ScopeId, SemanticIndex};

use crate::utils::get_function_name;

/// Functions that store code without running it. The code can run later, so an
/// argument that only appears there may or may not be used.
const QUOTING_FUNCTIONS: &[&str] = &[
    "quote",
    "bquote",
    "Quote",
    "substitute",
    "expression",
    "alist",
    "expr",
    "exprs",
    "quo",
    "quos",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UsageStatus {
    /// Some code reads the argument.
    Used,
    /// Nothing reads the argument.
    Unused,
    /// No code reads the argument directly, but it can be read in a way that we
    /// can't follow. This happens in these cases:
    /// - the function calls a capturing function, such as `match.call()`;
    /// - the argument appears in quoted code, such as `quote(x + 1)`;
    /// - a call may or may not overwrite the argument before it is read.
    Unsure,
}

/// Return whether `function` uses its argument `name`, which `definition`
/// identifies in the semantic index.
pub(super) fn usage_status(
    info: &SemanticInfo<'_>,
    semantic: &SemanticIndex,
    definition: (ScopeId, DefinitionId),
    function: &RFunctionDefinition,
    name: &str,
    capturing_functions: &HashSet<String>,
) -> anyhow::Result<UsageStatus> {
    let (scope_id, definition_id) = definition;
    if info.is_definition_used(scope_id, definition_id)
        || is_read_in_defaults(function, name)?
        || is_read_from_env_pronoun(function, name)
    {
        return Ok(UsageStatus::Used);
    }
    if has_capturing_call(function, capturing_functions)?
        || is_in_quoted_code(function, name)
        || is_overwritten_in_call(info, semantic, definition)
    {
        return Ok(UsageStatus::Unsure);
    }
    Ok(UsageStatus::Unused)
}

/// Check whether the default value of a parameter mentions `name`. Oak reads
/// parameters from left to right, so it misses a default that reads a later
/// parameter, as in `function(x = y, y)`.
fn is_read_in_defaults(function: &RFunctionDefinition, name: &str) -> anyhow::Result<bool> {
    for parameter in function.parameters()?.items() {
        if let Some(default) = parameter?.default()
            && identifiers(default.syntax(), name).any(|identifier| is_read(&identifier))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Return `false` for a name that doesn't refer to a variable: an argument name
/// (`x` in `f(x = 1)`) or a member (`x` in `df$x` and `pkg::x`).
fn is_read(identifier: &RIdentifier) -> bool {
    let node = identifier.syntax();
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        RSyntaxKind::R_ARGUMENT_NAME_CLAUSE | RSyntaxKind::R_NAMESPACE_EXPRESSION => false,
        RSyntaxKind::R_EXTRACT_EXPRESSION => node.prev_sibling().is_none(),
        _ => true,
    }
}

/// Check whether the function reads `.env$name`. With this rlang pronoun,
/// `filter(df, x == .env$x)` reads the argument `x`.
fn is_read_from_env_pronoun(function: &RFunctionDefinition, name: &str) -> bool {
    identifiers(function.syntax(), name).any(|identifier| {
        identifier
            .syntax()
            .parent()
            .and_then(RExtractExpression::cast)
            .and_then(|extract| extract.left().ok())
            .is_some_and(|object| {
                matches!(object, AnyRExpression::RIdentifier(object) if object.name_text() == ".env")
            })
    })
}

/// Check whether the function calls one of `capturing_functions`. The call can
/// be in a default value, or in a nested function: `lapply(nms, function(n)
/// get(n))` can read the arguments of the outer function.
fn has_capturing_call(
    function: &RFunctionDefinition,
    capturing_functions: &HashSet<String>,
) -> anyhow::Result<bool> {
    for call in function.syntax().descendants().filter_map(RCall::cast) {
        let name = get_function_name(call.function()?);
        if !capturing_functions.contains(&name) {
            continue;
        }
        // `environment(fn)` returns the environment of another function.
        if name == "environment" && !call.arguments()?.items().is_empty() {
            continue;
        }
        return Ok(true);
    }
    Ok(false)
}

/// Check whether an argument of a call overwrites the parameter. R may not
/// evaluate this argument, so later code can still read the original value. For
/// example, `b` reads the parameter `y` here, but oak links it to `y <- 1`:
///
/// ```r
/// function(op, y) switch(op, a = y <- 1, b = y)
/// ```
fn is_overwritten_in_call(
    info: &SemanticInfo<'_>,
    semantic: &SemanticIndex,
    (scope_id, definition_id): (ScopeId, DefinitionId),
) -> bool {
    let definitions = semantic.definitions(scope_id);
    let symbol = definitions[definition_id].symbol();
    definitions
        .iter()
        .filter(|(id, definition)| *id != definition_id && definition.symbol() == symbol)
        .any(|(_, definition)| {
            info.root()
                .covering_element(definition.range())
                .ancestors()
                .take_while(|node| node.kind() != RSyntaxKind::R_FUNCTION_DEFINITION)
                .any(|node| node.kind() == RSyntaxKind::R_ARGUMENT)
        })
}

fn is_in_quoted_code(function: &RFunctionDefinition, name: &str) -> bool {
    identifiers(function.syntax(), name).any(|identifier| {
        identifier
            .syntax()
            .ancestors()
            .take_while(|ancestor| ancestor != function.syntax())
            .filter_map(RCall::cast)
            .filter_map(|call| call.function().ok())
            .any(|called| QUOTING_FUNCTIONS.contains(&get_function_name(called).as_str()))
    })
}

/// Return every identifier called `name` in `node`.
fn identifiers<'a>(
    node: &RSyntaxNode,
    name: &'a str,
) -> impl Iterator<Item = RIdentifier> + use<'a> {
    node.descendants()
        .filter_map(RIdentifier::cast)
        .filter(move |identifier| identifier.name_text() == name)
}
