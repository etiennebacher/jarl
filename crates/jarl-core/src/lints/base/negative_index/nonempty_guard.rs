use crate::utils::{Formals, StatementsExt, get_arg, get_arg_by_name};
use air_r_syntax::*;
use biome_rowan::{AstNode, AstSeparatedList, TextSize, WalkEvent};
use oak_core::syntax_ext::RIdentifierExt;

use super::literal_index::{
    IndexValue, Reference, call_name_and_package, classify, constant_value,
    has_single_reference_argument, is_call_to, is_positive_index_sequence, reference,
    unparenthesized,
};
use super::variable_index::{VariableIndex, written_name};

/// What is known about a negated variable where it is used.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IndexStatus {
    /// The variable can't be empty or zero.
    Safe,
    /// The variable is zero.
    Zero,
    /// The variable is empty.
    Empty,
    /// Nothing is known.
    Unknown,
}

pub(super) fn check_reference_index(
    unary: &RUnaryExpression,
    reference: Reference,
    variables: &VariableIndex,
) -> anyhow::Result<IndexStatus> {
    let target = Target {
        name: reference.text,
        root: reference.root,
        position: unary.range().start(),
        variables,
    };

    let scopes = target.scopes(unary)?;

    // A length check accepts zero values. Check the assignment first so
    // `idx <- c(0, 0); if (length(idx)) x[-idx]` still warns.
    if let Some(value) = target.assigned_value(&scopes)? {
        match classify(&value)? {
            IndexValue::Zero => return Ok(IndexStatus::Zero),
            IndexValue::Empty => return Ok(IndexStatus::Empty),
            IndexValue::Positive | IndexValue::NonZero => return Ok(IndexStatus::Safe),
            IndexValue::Other | IndexValue::Unknown => {}
        }
    }
    target.guarded_index(&scopes)
}

/// The ancestors of a use within its function, and the function where the
/// walk stopped with the end of the range where later writes matter.
struct Scopes {
    ancestors: Vec<Scope>,
    function: Option<(RFunctionDefinition, TextSize)>,
}

struct Scope {
    node: RSyntaxNode,
    /// The end of the range where later writes matter.
    end: TextSize,
    /// For a statement list, the last statement that writes the reference
    /// before `end`.
    last_write: Option<AnyRExpression>,
}

/// A negated reference and the position where it is used.
struct Target<'a> {
    /// The reference, such as `idx` or `obj$idx`.
    name: String,
    /// The variable whose writes can change the reference, such as `obj`.
    root: String,
    position: TextSize,
    variables: &'a VariableIndex,
}

impl Target<'_> {
    /// Walk outward from the use, pairing each ancestor with the end of the
    /// range where later writes still matter. Inside a loop, a write after the
    /// use can affect the next iteration, so outside the loop the range ends
    /// with the loop. The walk stops at a function definition, unless the
    /// function is an argument of a call, such as `lapply(l, function(v) v[-idx])`.
    /// Such a function usually runs during the call and sees the same
    /// variable, so evidence outside it still applies.
    fn scopes(&self, unary: &RUnaryExpression) -> anyhow::Result<Scopes> {
        let mut scopes = Scopes { ancestors: Vec::new(), function: None };
        let mut end = self.position;
        for ancestor in unary.syntax().ancestors().skip(1) {
            if let Some(function) = RFunctionDefinition::cast(ancestor.clone()) {
                match self.calling_function(&function)? {
                    Some(call) => end = end.max(call.range().end()),
                    None => {
                        scopes.function = Some((function, end));
                        break;
                    }
                }
                continue;
            }
            let loop_end = matches!(
                ancestor.kind(),
                RSyntaxKind::R_FOR_STATEMENT
                    | RSyntaxKind::R_WHILE_STATEMENT
                    | RSyntaxKind::R_REPEAT_STATEMENT
            )
            .then(|| ancestor.text_trimmed_range().end());
            let last_write = match RStatementList::cast_ref(&ancestor) {
                Some(statements) => self.last_writing_statement(&statements, end)?,
                None => None,
            };
            scopes
                .ancestors
                .push(Scope { node: ancestor, end, last_write });
            if let Some(loop_end) = loop_end {
                end = end.max(loop_end);
            }
        }
        Ok(scopes)
    }

    /// Return the call that takes `function` as an argument, if the variable
    /// inside the function is the same as outside: it isn't a parameter and
    /// the function doesn't assign it.
    fn calling_function(&self, function: &RFunctionDefinition) -> anyhow::Result<Option<RCall>> {
        for parameter in function.parameters()?.items() {
            if let AnyRParameterName::RIdentifier(identifier) = parameter?.name()?
                && identifier.name_text() == self.root
            {
                return Ok(None);
            }
        }
        let body = function.body()?;
        if self.has_write(body.syntax(), body.range().end())? {
            return Ok(None);
        }
        Ok(argument_call(function))
    }

    /// Recognize `lapply(seq_along(x), function(i) x[-i])` and similar calls,
    /// which pass positive indices to the first parameter one at a time, like
    /// a `for` loop. A write after the use in one call doesn't affect the next
    /// call, so scan the body only up to `end`.
    fn is_positive_index_parameter(
        &self,
        function: &RFunctionDefinition,
        end: TextSize,
    ) -> anyhow::Result<bool> {
        let Some(first) = function.parameters()?.items().iter().next() else {
            return Ok(false);
        };
        let is_first = matches!(
            first?.name()?,
            AnyRParameterName::RIdentifier(identifier) if identifier.name_text() == self.name
        );
        let Some(call) = argument_call(function).filter(|_| is_first) else {
            return Ok(false);
        };
        let Some((name, package)) = call_name_and_package(&call)? else {
            return Ok(false);
        };
        let formals: Formals = match (name.as_str(), package.as_deref()) {
            ("lapply" | "sapply" | "vapply", None | Some("base")) => &["X", "FUN"],
            (
                "map" | "map_lgl" | "map_int" | "map_dbl" | "map_chr" | "map_vec" | "walk",
                None | Some("purrr"),
            ) => &[".x", ".f"],
            _ => return Ok(false),
        };
        let argument = |name| get_arg(&call, formals, name).and_then(|argument| argument.value());
        let (Some(data), Some(applied)) = (argument(formals[0]), argument(formals[1])) else {
            return Ok(false);
        };
        let body = function.body()?;
        Ok(unparenthesized(applied)?.syntax() == function.syntax()
            && is_positive_index_sequence(data)?
            && !self.has_write(body.syntax(), end)?)
    }

    /// Return the value of the last write before the use if it is a direct
    /// local assignment, as in `idx <- c(1, 3)`. Only the innermost write can
    /// hold the value. Replacement and conditional assignments can invalidate
    /// earlier values without proving a new one.
    fn assigned_value(&self, scopes: &Scopes) -> anyhow::Result<Option<AnyRExpression>> {
        let Some(statement) = scopes
            .ancestors
            .iter()
            .find_map(|scope| scope.last_write.as_ref())
        else {
            return Ok(None);
        };
        let AnyRExpression::RBinaryExpression(binary) = unparenthesized(statement.clone())? else {
            return Ok(None);
        };
        if binary.range().end() > self.position {
            return Ok(None);
        }
        let (target, value) = match binary.operator()?.kind() {
            RSyntaxKind::ASSIGN | RSyntaxKind::EQUAL => (binary.left()?, binary.right()?),
            RSyntaxKind::ASSIGN_RIGHT => (binary.right()?, binary.left()?),
            _ => return Ok(None),
        };
        Ok(reference(&target)
            .is_some_and(|reference| reference.text == self.name)
            .then_some(value))
    }

    /// Look for a guard or an enclosing condition that proves the variable is
    /// nonempty, zero, or empty.
    fn guarded_index(&self, scopes: &Scopes) -> anyhow::Result<IndexStatus> {
        let mut result = IndexStatus::Unknown;
        if let Some((function, end)) = &scopes.function
            && self.is_positive_index_parameter(function, *end)?
        {
            result = IndexStatus::Safe;
        }
        for scope in &scopes.ancestors {
            let status = if let Some(statements) = RStatementList::cast_ref(&scope.node) {
                if result == IndexStatus::Unknown && self.has_preceding_guard(&statements, scope)? {
                    IndexStatus::Safe
                } else {
                    IndexStatus::Unknown
                }
            } else if let Some(statement) = RForStatement::cast_ref(&scope.node) {
                if self.for_index_is_positive(&statement, scope.end)? {
                    IndexStatus::Safe
                } else {
                    IndexStatus::Unknown
                }
            } else if let Some((condition, branch, truth)) =
                enclosing_condition(&scope.node, self.position)?
            {
                self.branch_status(condition, branch, truth, scope.end)?
            } else {
                IndexStatus::Unknown
            };
            match status {
                IndexStatus::Zero | IndexStatus::Empty => return Ok(status),
                IndexStatus::Safe => result = IndexStatus::Safe,
                IndexStatus::Unknown => {}
            }
        }
        Ok(result)
    }

    /// A `for` loop rebinds its own index on each iteration. Scan only the
    /// body: a write after the use in this iteration doesn't affect the next
    /// binding.
    fn for_index_is_positive(
        &self,
        statement: &RForStatement,
        end: TextSize,
    ) -> anyhow::Result<bool> {
        let AnyRForVariable::RIdentifier(variable) = statement.variable()? else {
            return Ok(false);
        };
        if variable.name_text() != self.name {
            return Ok(false);
        }
        let body = statement.body()?;
        Ok(body.range().contains(self.position)
            && is_positive_index_sequence(statement.sequence()?)?
            && !self.has_write(body.syntax(), end)?)
    }

    /// Evidence from a condition applies only while the checked value is
    /// unchanged.
    fn branch_status(
        &self,
        condition: AnyRExpression,
        branch: AnyRExpression,
        truth: bool,
        end: TextSize,
    ) -> anyhow::Result<IndexStatus> {
        let status = self.condition_status(condition.clone(), truth, false)?;
        if status == IndexStatus::Unknown
            || self.has_write(condition.syntax(), condition.range().end())?
            || self.has_write(branch.syntax(), end)?
        {
            return Ok(IndexStatus::Unknown);
        }
        Ok(status)
    }

    /// Look backward for a guard, stopping at a write that would invalidate
    /// it. When the use is in a loop, `end` also includes writes that affect
    /// later iterations. A check after the use can't protect it.
    fn has_preceding_guard(
        &self,
        statements: &RStatementList,
        scope: &Scope,
    ) -> anyhow::Result<bool> {
        // A guard counts only if no later statement writes the variable. The
        // writing statement itself can still be a guard: writes on its exiting
        // path don't matter.
        let range = statements.syntax().text_trimmed_range();
        let lower = match &scope.last_write {
            Some(statement) => statement.range().start(),
            None => range.start(),
        };
        let mut upper = range.end().min(scope.end);
        while let Some(candidate) = self.variables.last_guard(&self.root, lower, upper) {
            let Some(statement) = statement_at(statements, candidate) else {
                upper = candidate;
                continue;
            };
            if statement.range().end() <= self.position {
                let guarded = match unparenthesized(statement.clone())? {
                    AnyRExpression::RIfStatement(statement) => {
                        self.is_early_exit_guard(&statement)?
                    }
                    AnyRExpression::RCall(call) => self.is_stopifnot_guard(&call)?,
                    _ => false,
                };
                if guarded {
                    return Ok(true);
                }
            }
            upper = statement.range().start();
        }
        Ok(false)
    }

    /// Find the last statement in `statements` that writes the variable
    /// before `end`. Use the index to jump between candidate statements
    /// instead of checking every statement.
    fn last_writing_statement(
        &self,
        statements: &RStatementList,
        end: TextSize,
    ) -> anyhow::Result<Option<AnyRExpression>> {
        let range = statements.syntax().text_trimmed_range();
        let mut upper = range.end().min(end);
        while let Some(candidate) = self.variables.last_write(&self.root, range.start(), upper) {
            let Some(statement) = statement_at(statements, candidate) else {
                upper = candidate;
                continue;
            };
            if self.has_write(statement.syntax(), end)? {
                return Ok(Some(statement));
            }
            upper = statement.range().start();
        }
        Ok(None)
    }

    /// An early exit protects later uses when the condition on the surviving
    /// path proves the variable is nonempty and that path keeps the variable.
    /// Writes in the exiting branch can't affect code after the `if`.
    fn is_early_exit_guard(&self, statement: &RIfStatement) -> anyhow::Result<bool> {
        let condition = statement.condition()?;
        if self.has_write(condition.syntax(), condition.range().end())? {
            return Ok(false);
        }
        let consequence = statement.consequence()?;
        let alternative = statement
            .else_clause()
            .map(|clause| clause.alternative())
            .transpose()?;

        // Select the path that can reach the next statement. For example,
        // `if (!length(idx)) stop("empty")` survives when the condition is false.
        let surviving_branch = if always_exits(consequence.clone())?
            && self.condition_status(condition.clone(), false, false)? == IndexStatus::Safe
        {
            alternative
        } else if let Some(alternative) = alternative
            && always_exits(alternative)?
            && self.condition_status(condition, true, false)? == IndexStatus::Safe
        {
            Some(consequence)
        } else {
            return Ok(false);
        };

        // A surviving branch can invalidate the check, as in
        // `if (!length(idx)) stop("empty") else idx <- f()`.
        match surviving_branch {
            Some(branch) => Ok(!self.has_write(branch.syntax(), branch.range().end())?),
            None => Ok(true),
        }
    }

    /// A successful assertion protects later statements only if an empty
    /// variable would fail it. `stopifnot(idx > 0)` accepts empty vectors,
    /// whereas `stopifnot(length(idx) > 0)` and `stopifnot(any(idx > 0))`
    /// reject them.
    fn is_stopifnot_guard(&self, call: &RCall) -> anyhow::Result<bool> {
        if !is_call_to(call, "stopifnot", "base")?
            || self.has_write(call.syntax(), call.range().end())?
        {
            return Ok(false);
        }
        let arguments = call.arguments()?.items();
        // These control how assertions are evaluated; they aren't ordinary
        // assertions. Don't infer facts for these call forms.
        if ["exprs", "exprObject", "local"]
            .iter()
            .any(|name| get_arg_by_name(&arguments, name).is_some())
        {
            return Ok(false);
        }
        let mut guarded = false;
        for argument in arguments {
            let Some(condition) = argument?.value() else {
                return Ok(false);
            };
            guarded |= self.condition_status(condition, true, true)? == IndexStatus::Safe;
        }
        Ok(guarded)
    }

    /// Determine what observing `truth` for this condition proves about the
    /// variable. Negation reverses the truth value. `allow_empty` marks
    /// assertions such as `stopifnot(idx > 0)`, which also accept `logical(0)`.
    fn condition_status(
        &self,
        condition: AnyRExpression,
        truth: bool,
        allow_empty: bool,
    ) -> anyhow::Result<IndexStatus> {
        match unparenthesized(condition)? {
            // Only a length of zero takes the false branch of `if (length(idx))`.
            AnyRExpression::RCall(call) => Ok(if self.is_length(&call)? {
                if truth {
                    IndexStatus::Safe
                } else {
                    IndexStatus::Empty
                }
            } else if truth && self.is_any_guard(&call)? {
                IndexStatus::Safe
            } else {
                IndexStatus::Unknown
            }),
            AnyRExpression::RUnaryExpression(unary)
                if unary.operator()?.kind() == RSyntaxKind::BANG =>
            {
                self.condition_status(unary.argument()?, !truth, allow_empty)
            }
            AnyRExpression::RBinaryExpression(binary) => {
                let operator = binary.operator()?.kind();
                if !matches!(operator, RSyntaxKind::AND2 | RSyntaxKind::OR2) {
                    return self.comparison_status(&binary, truth, allow_empty);
                }
                // Short-circuit operators always return a scalar, even inside
                // `stopifnot()`, so their operands can't pass as empty results.
                let left = self.condition_status(binary.left()?, truth, false)?;
                let right = || self.condition_status(binary.right()?, truth, false);
                // A false `&&` or a true `||` can come from either operand, so
                // both must support the same conclusion. A true `&&` or a false
                // `||` needs both operands, so either one is enough.
                let requires_both = matches!(
                    (operator, truth),
                    (RSyntaxKind::AND2, false) | (RSyntaxKind::OR2, true)
                );
                if requires_both {
                    return Ok(if left != IndexStatus::Unknown && left == right()? {
                        left
                    } else {
                        IndexStatus::Unknown
                    });
                }
                if left == IndexStatus::Zero {
                    return Ok(left);
                }
                Ok(match right()? {
                    IndexStatus::Unknown => left,
                    status => status,
                })
            }
            _ => Ok(IndexStatus::Unknown),
        }
    }

    /// Recognize comparisons of the variable or its length with a number. A
    /// direct comparison can prove the variable is zero or rule out zero. A
    /// length comparison tells whether the variable is or can be empty.
    fn comparison_status(
        &self,
        binary: &RBinaryExpression,
        truth: bool,
        allow_empty: bool,
    ) -> anyhow::Result<IndexStatus> {
        let left = unparenthesized(binary.left()?)?;
        let right = unparenthesized(binary.right()?)?;
        let operator = binary.operator()?.kind();
        let (expression, number, number_on_left) = if let Some(number) = constant_value(&right) {
            (left, number, false)
        } else if let Some(number) = constant_value(&left) {
            (right, number, true)
        } else {
            return Ok(IndexStatus::Unknown);
        };
        // The result of the comparison when the other side is `value`. Keep
        // the operand order: `length(idx) > 1` becomes `0 > 1`, while
        // `1 < length(idx)` becomes `1 < 0`.
        let result_at = |value: f64| {
            let (left, right) = if number_on_left {
                (number, value)
            } else {
                (value, number)
            };
            match operator {
                RSyntaxKind::EQUAL2 => Some(left == right),
                RSyntaxKind::NOT_EQUAL => Some(left != right),
                RSyntaxKind::LESS_THAN => Some(left < right),
                RSyntaxKind::LESS_THAN_OR_EQUAL_TO => Some(left <= right),
                RSyntaxKind::GREATER_THAN => Some(left > right),
                RSyntaxKind::GREATER_THAN_OR_EQUAL_TO => Some(left >= right),
                _ => None,
            }
        };
        let Some(zero_result) = result_at(0.0) else {
            return Ok(IndexStatus::Unknown);
        };
        match expression {
            // A direct vector comparison can pass `stopifnot()` with an empty
            // result. `if` and a true `any()` need at least one result.
            expression
                if !allow_empty
                    && reference(&expression)
                        .is_some_and(|reference| reference.text == self.name) =>
            {
                let is_exact_zero = number == 0.0
                    && matches!(
                        (operator, truth),
                        (RSyntaxKind::EQUAL2, true) | (RSyntaxKind::NOT_EQUAL, false)
                    );
                Ok(if is_exact_zero {
                    IndexStatus::Zero
                } else if zero_result == truth {
                    IndexStatus::Unknown
                } else {
                    IndexStatus::Safe
                })
            }
            AnyRExpression::RCall(call) if self.is_length(&call)? => {
                // A length outside zero, one, and two can't decide alone:
                // `length(idx) != 1` is also true for a length of two.
                Ok(if zero_result != truth {
                    IndexStatus::Safe
                } else if result_at(1.0) != Some(truth) && result_at(2.0) != Some(truth) {
                    IndexStatus::Empty
                } else {
                    IndexStatus::Unknown
                })
            }
            _ => Ok(IndexStatus::Unknown),
        }
    }

    /// A true `any()` needs at least one true element. Accept only one data
    /// argument: another argument could make it true while the variable is
    /// empty.
    fn is_any_guard(&self, call: &RCall) -> anyhow::Result<bool> {
        if !is_call_to(call, "any", "base")? {
            return Ok(false);
        }
        let arguments = call.arguments()?.items();
        let na_rm = get_arg_by_name(&arguments, "na.rm");
        let conditions: Vec<RArgument> = arguments
            .iter()
            .filter_map(Result::ok)
            .filter(|argument| na_rm.as_ref() != Some(argument))
            .collect();
        match conditions.as_slice() {
            [argument] => match argument.value() {
                Some(condition) => {
                    Ok(self.condition_status(condition, true, false)? == IndexStatus::Safe)
                }
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }

    /// Recognize the length of the variable, including `base::length(x = idx)`.
    fn is_length(&self, call: &RCall) -> anyhow::Result<bool> {
        Ok(is_call_to(call, "length", "base")? && has_single_reference_argument(call, &self.name)?)
    }

    /// Check whether `node` writes the variable before `end`. Writes in nested
    /// function definitions don't run when the function is defined. When the
    /// scan stops inside `else`, the matching `then` branch can't run on that
    /// path. A scan through the end of a loop still considers both branches,
    /// because either can run on an earlier iteration.
    fn has_write(&self, node: &RSyntaxNode, end: TextSize) -> anyhow::Result<bool> {
        // Skip the walk when no write of the variable can start in this range.
        if !self
            .variables
            .may_write(&self.root, node.text_trimmed_range(), end)
        {
            return Ok(false);
        }
        let mut walk = node.preorder();
        let mut consequence_to_skip = None;
        while let Some(event) = walk.next() {
            let WalkEvent::Enter(node) = event else {
                continue;
            };
            if node.text_trimmed_range().start() >= end {
                break;
            }
            if consequence_to_skip.as_ref() == Some(&node) {
                walk.skip_subtree();
                consequence_to_skip = None;
                continue;
            }
            if let Some(statement) = RIfStatement::cast_ref(&node)
                && let Some(else_clause) = statement.else_clause()
                && let Ok(alternative) = else_clause.alternative()
                && alternative.range().contains(end)
                && let Ok(consequence) = statement.consequence()
            {
                consequence_to_skip = Some(consequence.into_syntax());
            }
            if RFunctionDefinition::can_cast(node.kind()) {
                walk.skip_subtree();
                continue;
            }
            if written_name(&node).as_deref() != Some(self.root.as_str()) {
                continue;
            }
            // An assignment containing the use hasn't written its result yet:
            // `if (length(idx) > 0) idx <- x[-idx]` still has the checked value.
            // A `for` loop is different: it writes its variable before the body.
            if !RForStatement::can_cast(node.kind()) && node.text_trimmed_range().end() > end {
                continue;
            }
            return Ok(true);
        }
        Ok(false)
    }
}

/// Return the condition that controls the branch of `ancestor` containing
/// `position`, with the truth value that leads to that branch. The `while`
/// condition is true each time its body starts. The right side of `&&` runs
/// only when the left side is true, and the right side of `||` only when it
/// is false. A use in the condition itself hasn't passed the check yet.
fn enclosing_condition(
    ancestor: &RSyntaxNode,
    position: TextSize,
) -> anyhow::Result<Option<(AnyRExpression, AnyRExpression, bool)>> {
    if let Some(statement) = RIfStatement::cast_ref(ancestor) {
        let consequence = statement.consequence()?;
        if consequence.range().contains(position) {
            return Ok(Some((statement.condition()?, consequence, true)));
        }
        if let Some(else_clause) = statement.else_clause() {
            let alternative = else_clause.alternative()?;
            if alternative.range().contains(position) {
                return Ok(Some((statement.condition()?, alternative, false)));
            }
        }
    } else if let Some(statement) = RWhileStatement::cast_ref(ancestor) {
        let body = statement.body()?;
        if body.range().contains(position) {
            return Ok(Some((statement.condition()?, body, true)));
        }
    } else if let Some(binary) = RBinaryExpression::cast_ref(ancestor) {
        let truth = match binary.operator()?.kind() {
            RSyntaxKind::AND2 => true,
            RSyntaxKind::OR2 => false,
            _ => return Ok(None),
        };
        let right = binary.right()?;
        if right.range().contains(position) {
            return Ok(Some((binary.left()?, right, truth)));
        }
    }
    Ok(None)
}

/// Return the call that takes `function` as an argument, as in
/// `lapply(l, function(v) v)`.
fn argument_call(function: &RFunctionDefinition) -> Option<RCall> {
    function
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| !RParenthesizedExpression::can_cast(node.kind()))
        .filter(|node| RArgument::can_cast(node.kind()))?
        .ancestors()
        .find_map(RCall::cast)
}

/// Find the statement of `statements` that contains `position`.
fn statement_at(statements: &RStatementList, position: TextSize) -> Option<AnyRExpression> {
    let token = statements
        .syntax()
        .token_at_offset(position)
        .right_biased()?;
    let item = token
        .parent()?
        .ancestors()
        .find(|node| node.parent().as_ref() == Some(statements.syntax()))?;
    RExpressionStatement::cast(item)?.expression().ok()
}

/// Require an unconditional exit from this branch. Inspect only statements
/// that run here: a nested function, a loop, or an arbitrary call may contain
/// an exit without preventing the next statement from running.
pub(super) fn always_exits(expression: AnyRExpression) -> anyhow::Result<bool> {
    match unparenthesized(expression)? {
        AnyRExpression::RBreakExpression(_) | AnyRExpression::RNextExpression(_) => Ok(true),
        AnyRExpression::RCall(call) => is_exit_call(&call),
        AnyRExpression::RBracedStatements(braced) => {
            for expression in braced.expressions() {
                if always_exits(expression)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        AnyRExpression::RIfStatement(statement) => match statement.else_clause() {
            Some(else_clause) => Ok(always_exits(statement.consequence()?)?
                && always_exits(else_clause.alternative()?)?),
            None => Ok(false),
        },
        _ => Ok(false),
    }
}

fn is_exit_call(call: &RCall) -> anyhow::Result<bool> {
    let Some((name, package)) = call_name_and_package(call)? else {
        return Ok(false);
    };
    let expected_package = match name.as_str() {
        "return" | "stop" | ".Defunct" | "q" | "quit" => "base",
        "abort" => "rlang",
        "cli_abort" => "cli",
        "skip" => "testthat",
        _ => return Ok(false),
    };
    Ok(package
        .as_deref()
        .is_none_or(|actual| actual == expected_package))
}
