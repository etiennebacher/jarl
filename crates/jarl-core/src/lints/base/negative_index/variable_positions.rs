//! Per-file positions where each variable is written or may be checked,
//! so that each use only inspects the statements that matter.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use air_r_syntax::*;
use biome_rowan::{AstNode, TextRange, TextSize};
use oak_core::syntax_ext::RIdentifierExt;

use super::syntax::{always_exits, is_call_to, unparenthesized};
use crate::utils::{get_arg, get_arg_by_position};

/// Positions in a file where each variable is written or may be checked.
///
/// Walking back through every earlier statement for each negative index takes
/// time proportional to the file size for each index. This index is built once
/// per file, so the checks can jump to the few statements that matter.
pub(super) struct VariablePositions {
    root: RSyntaxNode,
    /// Starts of assignments and `for` loops that write each variable.
    writes: HashMap<String, Vec<TextSize>>,
    /// Starts of `if` statements with a branch that always exits and whose
    /// condition uses each variable, and of `stopifnot()` calls whose
    /// arguments use it. Only these can be guards before the use.
    guards: HashMap<String, Vec<TextSize>>,
}

impl VariablePositions {
    /// Returns the index for the file containing `node`. Each thread keeps
    /// the index of the last file it checked, and builds a new one when
    /// `node` belongs to another file.
    pub(super) fn for_node(node: &RSyntaxNode) -> Rc<Self> {
        thread_local! {
            static LAST: RefCell<Option<Rc<VariablePositions>>> = const { RefCell::new(None) };
        }
        let root = node.ancestors().last().unwrap_or_else(|| node.clone());
        LAST.with_borrow_mut(|last| match last {
            Some(index) if index.root == root => Rc::clone(index),
            _ => Rc::clone(last.insert(Rc::new(Self::build(root)))),
        })
    }

    fn build(root: RSyntaxNode) -> Self {
        let mut writes: HashMap<String, Vec<TextSize>> = HashMap::new();
        let mut guards: HashMap<String, Vec<TextSize>> = HashMap::new();
        for node in root.descendants() {
            let start = node.text_trimmed_range().start();
            if let Some(name) = written_name(&node) {
                writes.entry(name).or_default().push(start);
            }
            if let Some(checked) = guard_part(&node) {
                let mut names: Vec<String> = checked
                    .descendants()
                    .filter_map(RIdentifier::cast)
                    .map(|identifier| identifier.name_text())
                    .collect();
                names.sort_unstable();
                names.dedup();
                for name in names {
                    guards.entry(name).or_default().push(start);
                }
            }
        }
        for positions in writes.values_mut().chain(guards.values_mut()) {
            positions.sort_unstable();
        }
        Self { root, writes, guards }
    }

    /// Checks whether a write of any of `names` can start inside `range` and before
    /// `end`. A `false` result is exact. A `true` result still needs a full
    /// check, because the write may be in a nested function or may not have
    /// happened yet.
    pub(super) fn may_write(&self, names: &[String], range: TextRange, end: TextSize) -> bool {
        self.last_write(names, range.start(), range.end().min(end))
            .is_some()
    }

    /// The last start of a write of any of `names` in `lower..upper`.
    pub(super) fn last_write(
        &self,
        names: &[String],
        lower: TextSize,
        upper: TextSize,
    ) -> Option<TextSize> {
        let writes = names.iter().filter_map(|name| self.writes.get(name));
        writes
            .filter_map(|positions| last_in(positions, lower, upper))
            .max()
    }

    /// The last start of a possible guard on any of `names` in `lower..upper`.
    pub(super) fn last_guard(
        &self,
        names: &[String],
        lower: TextSize,
        upper: TextSize,
    ) -> Option<TextSize> {
        let guards = names.iter().filter_map(|name| self.guards.get(name));
        guards
            .filter_map(|positions| last_in(positions, lower, upper))
            .max()
    }
}

/// The last of the sorted `positions` in `lower..upper`.
fn last_in(positions: &[TextSize], lower: TextSize, upper: TextSize) -> Option<TextSize> {
    let below_upper = positions.partition_point(|position| *position < upper);
    positions[..below_upper]
        .last()
        .copied()
        .filter(|position| *position >= lower)
}

/// Returns the part of `node` that can check a variable when `node` is a
/// possible guard: the condition of an `if` with a branch that always exits,
/// or the call of a `stopifnot()`.
fn guard_part(node: &RSyntaxNode) -> Option<RSyntaxNode> {
    if let Some(statement) = RIfStatement::cast_ref(node) {
        let alternative = statement
            .else_clause()
            .and_then(|clause| clause.alternative().ok());
        let exits = always_exits(statement.consequence().ok()?).unwrap_or(false)
            || alternative.is_some_and(|branch| always_exits(branch).unwrap_or(false));
        return exits.then(|| statement.condition().ok().map(AstNode::into_syntax))?;
    }
    let call = RCall::cast_ref(node)?;
    is_call_to(&call, "stopifnot", "base")
        .ok()?
        .then(|| call.into_syntax())
}

/// Returns the variable that `node` writes, if `node` is an assignment, an
/// `assign()` call with a literal name, or a `for` loop. A `for` loop assigns
/// its index variable on each iteration.
pub(super) fn written_name(node: &RSyntaxNode) -> Option<String> {
    if let Some(for_statement) = RForStatement::cast_ref(node) {
        return match for_statement.variable().ok()? {
            AnyRForVariable::RIdentifier(identifier) => Some(identifier.name_text()),
            _ => None,
        };
    }
    if let Some(call) = RCall::cast_ref(node) {
        if !is_call_to(&call, "assign", "base").ok()? {
            return None;
        }
        let name = get_arg(&call, &["x", "value"], "x")?.value()?;
        return match name {
            AnyRExpression::AnyRValue(AnyRValue::RStringValue(string)) => {
                Some(string.inner_string_text().ok()?.to_string())
            }
            _ => None,
        };
    }
    let binary = RBinaryExpression::cast_ref(node)?;
    let operator = binary.operator().ok()?;
    let target = match operator.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL => {
            binary.left().ok()?
        }
        RSyntaxKind::ASSIGN_RIGHT | RSyntaxKind::SUPER_ASSIGN_RIGHT => binary.right().ok()?,
        // magrittr's assignment pipe writes its result back to the left side.
        RSyntaxKind::SPECIAL if operator.text_trimmed() == "%<>%" => binary.left().ok()?,
        _ => return None,
    };
    modified_name(target).ok().flatten()
}

/// Replacing part of an object, or calling a replacement function on it, can
/// also change its length. Follow the modified object rather than its indices.
fn modified_name(expression: AnyRExpression) -> anyhow::Result<Option<String>> {
    let object = match unparenthesized(expression)? {
        AnyRExpression::RIdentifier(identifier) => return Ok(Some(identifier.name_text())),
        AnyRExpression::RSubset(subset) => subset.function()?,
        AnyRExpression::RSubset2(subset) => subset.function()?,
        AnyRExpression::RExtractExpression(extract) => extract.left()?,
        AnyRExpression::RCall(call) => {
            let Some(object) =
                get_arg_by_position(&call.arguments()?.items(), 1).and_then(|arg| arg.value())
            else {
                return Ok(None);
            };
            object
        }
        _ => return Ok(None),
    };
    modified_name(object)
}
