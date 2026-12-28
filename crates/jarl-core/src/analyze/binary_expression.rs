use crate::checker::Checker;
use crate::rule_set::Rule;
use air_r_syntax::RBinaryExpression;

use crate::lints::base::any_is_na::any_is_na::any_is_na_2;
use crate::lints::base::assignment::assignment::assignment;
use crate::lints::base::class_equals::class_equals::class_equals;
use crate::lints::base::empty_assignment::empty_assignment::empty_assignment;
use crate::lints::base::equals_na::equals_na::equals_na;
use crate::lints::base::equals_nan::equals_nan::equals_nan;
use crate::lints::base::equals_null::equals_null::equals_null;
use crate::lints::base::implicit_assignment::implicit_assignment::implicit_assignment;
use crate::lints::base::is_numeric::is_numeric::is_numeric;
use crate::lints::base::keyword_quote::keyword_quote::keyword_quote_assignment;
use crate::lints::base::list_comparison::list_comparison::list_comparison;
use crate::lints::base::nested_pipe::nested_pipe::nested_pipe;
use crate::lints::base::nzchar::nzchar::nzchar;
use crate::lints::base::one_call_pipe::one_call_pipe::one_call_pipe;
use crate::lints::base::pipe_call::pipe_call::pipe_call;
use crate::lints::base::pipe_consistency::pipe_consistency::pipe_consistency;
use crate::lints::base::pipe_return::pipe_return::pipe_return;
use crate::lints::base::redundant_equals::redundant_equals::redundant_equals;
use crate::lints::base::redundant_sign_check::redundant_sign_check::redundant_sign_check;
use crate::lints::base::seq::seq::seq;
use crate::lints::base::string_boundary::string_boundary::string_boundary;
use crate::lints::base::undesirable_operator::undesirable_operator::undesirable_operator_binary;
use crate::lints::base::vector_logic::vector_logic::vector_logic;
use crate::lints::base::yoda_condition::yoda_condition::yoda_condition;

pub fn binary_expression(r_expr: &RBinaryExpression, checker: &mut Checker) -> anyhow::Result<()> {
    if checker.is_rule_enabled(Rule::AnyIsNa) {
        checker.report_diagnostic(any_is_na_2(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::Assignment) {
        checker.report_diagnostic(assignment(
            r_expr,
            checker.rule_options.assignment.operator,
        )?);
    }
    if checker.is_rule_enabled(Rule::ClassEquals) {
        checker.report_diagnostic(class_equals(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::VectorLogic) {
        checker.report_diagnostic(vector_logic(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::EmptyAssignment) {
        checker.report_diagnostic(empty_assignment(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::EqualsNa) {
        checker.report_diagnostic(equals_na(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::EqualsNaN) {
        checker.report_diagnostic(equals_nan(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::EqualsNull) {
        checker.report_diagnostic(equals_null(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::ImplicitAssignment) {
        checker.report_diagnostic(implicit_assignment(r_expr, checker)?);
    }
    if checker.is_rule_enabled(Rule::IsNumeric) {
        checker.report_diagnostic(is_numeric(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::KeywordQuote) {
        checker.report_diagnostic(keyword_quote_assignment(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::ListComparison) {
        checker.report_diagnostic(list_comparison(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::NestedPipe) {
        checker.report_diagnostic(nested_pipe(r_expr, checker)?);
    }
    if checker.is_rule_enabled(Rule::NzChar) {
        checker.report_diagnostic(nzchar(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::OneCallPipe) {
        checker.report_diagnostic(one_call_pipe(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::PipeCall) {
        checker.report_diagnostic(pipe_call(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::PipeConsistency) {
        checker.report_diagnostic(pipe_consistency(
            r_expr,
            checker.rule_options.pipe_consistency.pipe,
        )?);
    }
    if checker.is_rule_enabled(Rule::PipeReturn) {
        checker.report_diagnostic(pipe_return(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::RedundantEquals) {
        checker.report_diagnostic(redundant_equals(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::RedundantSignCheck) {
        checker.report_diagnostic(redundant_sign_check(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::Seq) {
        checker.report_diagnostic(seq(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::StringBoundary) {
        checker.report_diagnostic(string_boundary(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::UndesirableOperator) {
        checker.report_diagnostic(undesirable_operator_binary(
            r_expr,
            &checker.rule_options.undesirable_operator,
        )?);
    }
    if checker.is_rule_enabled(Rule::YodaCondition) {
        checker.report_diagnostic(yoda_condition(r_expr)?);
    }
    Ok(())
}
