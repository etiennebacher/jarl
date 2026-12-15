use crate::checker::Checker;
use crate::rule_set::Rule;
use crate::utils::{get_function_name, get_function_namespace_prefix};
use air_r_syntax::RCall;

use crate::lints::base::all_equal::all_equal::all_equal;
use crate::lints::base::any_duplicated::any_duplicated::any_duplicated;
use crate::lints::base::any_is_na::any_is_na::any_is_na;
use crate::lints::base::apply_paste::apply_paste::apply_paste;
use crate::lints::base::class_equals::class_equals::class_identical;
use crate::lints::base::condition_call::condition_call::condition_call;
use crate::lints::base::condition_message::condition_message::condition_message;
use crate::lints::base::deparse1::deparse1::deparse1;
use crate::lints::base::download_file::download_file::download_file;
use crate::lints::base::duplicated_arguments::duplicated_arguments::duplicated_arguments;
use crate::lints::base::fixed_regex::fixed_regex::fixed_regex;
use crate::lints::base::glue::glue::glue;
use crate::lints::base::grepv::grepv::grepv;
use crate::lints::base::if_not_else::if_not_else::if_not_else_call;
use crate::lints::base::keyword_quote::keyword_quote::keyword_quote_call;
use crate::lints::base::length_levels::length_levels::length_levels;
use crate::lints::base::length_test::length_test::length_test;
use crate::lints::base::lengths::lengths::lengths;
use crate::lints::base::list2df::list2df::list2df;
use crate::lints::base::literal_coercion::literal_coercion::literal_coercion;
use crate::lints::base::matrix_apply::matrix_apply::matrix_apply;
use crate::lints::base::missing_argument::missing_argument::missing_argument;
use crate::lints::base::null_list::null_list::null_list;
use crate::lints::base::outer_negation::outer_negation::outer_negation;
use crate::lints::base::redundant_ifelse::redundant_ifelse::redundant_ifelse;
use crate::lints::base::rep_times_ignored::rep_times_ignored::rep_times_ignored;
use crate::lints::base::sample_int::sample_int::sample_int;
use crate::lints::base::seq2::seq2::seq2;
use crate::lints::base::sprintf::sprintf::sprintf;
use crate::lints::base::stopifnot_all::stopifnot_all::stopifnot_all;
use crate::lints::base::strings_as_factors::strings_as_factors::strings_as_factors;
use crate::lints::base::system_file::system_file::system_file;
use crate::lints::base::too_many_unnamed_arguments::too_many_unnamed_arguments::too_many_unnamed_arguments;
use crate::lints::base::undesirable_function::undesirable_function::undesirable_function;
use crate::lints::base::undesirable_operator::undesirable_operator::undesirable_operator_call;
use crate::lints::base::unnecessary_anonymous_function::unnecessary_anonymous_function::unnecessary_anonymous_function;
use crate::lints::base::which_grepl::which_grepl::which_grepl;
use crate::lints::base::yoda_condition::yoda_condition::yoda_test;

use crate::lints::dplyr::dplyr_filter_out::dplyr_filter_out::dplyr_filter_out;
use crate::lints::dplyr::dplyr_group_by_ungroup::dplyr_group_by_ungroup::dplyr_group_by_ungroup;

use crate::lints::testthat::expect_length::expect_length::expect_length;
use crate::lints::testthat::expect_match::expect_match::expect_match;
use crate::lints::testthat::expect_named::expect_named::expect_named;
use crate::lints::testthat::expect_no_match::expect_no_match::expect_no_match;
use crate::lints::testthat::expect_not::expect_not::expect_not;
use crate::lints::testthat::expect_null::expect_null::expect_null;
use crate::lints::testthat::expect_s3_class::expect_s3_class::expect_s3_class;
use crate::lints::testthat::expect_s4_class::expect_s4_class::expect_s4_class;
use crate::lints::testthat::expect_true_false::expect_true_false::expect_true_false;
use crate::lints::testthat::expect_type::expect_type::expect_type;

pub fn call(r_expr: &RCall, checker: &mut Checker) -> anyhow::Result<()> {
    // Extract function name and namespace prefix once and pass this info to the
    // checks.
    let function = r_expr.function()?;
    let fn_name = get_function_name(function.clone());
    let ns_prefix = get_function_namespace_prefix(function);
    let fn_name = fn_name.as_str();
    let ns_prefix = ns_prefix.as_deref();

    if checker.is_rule_enabled(Rule::AllEqual) {
        checker.report_diagnostic(all_equal(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::AnyDuplicated) {
        checker.report_diagnostic(any_duplicated(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::AnyIsNa) {
        checker.report_diagnostic(any_is_na(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::ApplyPaste) {
        checker.report_diagnostic(apply_paste(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::ClassEquals) {
        checker.report_diagnostic(class_identical(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::ConditionCall) {
        checker.report_diagnostic(condition_call(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::ConditionMessage) {
        checker.report_diagnostic(condition_message(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::Deparse1) {
        checker.report_diagnostic(deparse1(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::DownloadFile) {
        checker.report_diagnostic(download_file(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::EmptyList) {
        checker.report_diagnostic(null_list(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::DuplicatedArguments) {
        checker.report_diagnostic(duplicated_arguments(r_expr, checker)?);
    }
    if checker.is_rule_enabled(Rule::FixedRegex) {
        checker.report_diagnostic(fixed_regex(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::Glue) {
        checker.report_diagnostic(glue(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::Grepv) {
        checker.report_diagnostic(grepv(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::IfNotElse) {
        checker.report_diagnostic(if_not_else_call(r_expr, fn_name, checker)?);
    }
    if checker.is_rule_enabled(Rule::KeywordQuote) {
        for diagnostic in keyword_quote_call(r_expr)? {
            checker.report_diagnostic(Some(diagnostic));
        }
    }
    if checker.is_rule_enabled(Rule::LengthLevels) {
        checker.report_diagnostic(length_levels(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::LengthTest) {
        checker.report_diagnostic(length_test(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::Lengths) {
        checker.report_diagnostic(lengths(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::List2df) {
        checker.report_diagnostic(list2df(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::LiteralCoercion) {
        checker.report_diagnostic(literal_coercion(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::MatrixApply) {
        checker.report_diagnostic(matrix_apply(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::MissingArgument) {
        checker.report_diagnostic(missing_argument(r_expr, fn_name, checker)?);
    }
    if checker.is_rule_enabled(Rule::OuterNegation) {
        checker.report_diagnostic(outer_negation(r_expr, fn_name, ns_prefix)?);
    }
    if checker.is_rule_enabled(Rule::RedundantIfelse) {
        checker.report_diagnostic(redundant_ifelse(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::RepTimesIgnored) {
        checker.report_diagnostic(rep_times_ignored(r_expr)?);
    }
    if checker.is_rule_enabled(Rule::SampleInt) {
        checker.report_diagnostic(sample_int(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::Seq2) {
        checker.report_diagnostic(seq2(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::Sprintf) {
        checker.report_diagnostic(sprintf(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::StopifnotAll) {
        checker.report_diagnostic(stopifnot_all(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::StringsAsFactors) {
        checker.report_diagnostic(strings_as_factors(r_expr, fn_name, checker)?);
    }
    if checker.is_rule_enabled(Rule::SystemFile) {
        checker.report_diagnostic(system_file(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::TooManyUnnamedArguments) {
        checker.report_diagnostic(too_many_unnamed_arguments(r_expr, fn_name, checker)?);
    }
    if checker.is_rule_enabled(Rule::UndesirableFunction) {
        checker.report_diagnostic(undesirable_function(r_expr, fn_name, ns_prefix, checker)?);
    }
    if checker.is_rule_enabled(Rule::UndesirableOperator) {
        checker.report_diagnostic(undesirable_operator_call(
            r_expr,
            &checker.rule_options.undesirable_operator,
        )?);
    }
    if checker.is_rule_enabled(Rule::UnnecessaryAnonymousFunction) {
        checker.report_diagnostic(unnecessary_anonymous_function(r_expr, fn_name)?);
    }
    if checker.is_rule_enabled(Rule::WhichGrepl) {
        checker.report_diagnostic(which_grepl(r_expr, fn_name)?);
    }

    //
    // ------------- DPLYR -------------
    //
    if ns_prefix == Some("dplyr::") || checker.package_in_reach("dplyr") {
        if checker.is_rule_enabled(Rule::DplyrFilterOut) {
            checker.report_diagnostic(dplyr_filter_out(r_expr, fn_name, ns_prefix, checker)?);
        }
        if checker.is_rule_enabled(Rule::DplyrGroupByUngroup) {
            checker.report_diagnostic(dplyr_group_by_ungroup(r_expr, fn_name, ns_prefix, checker)?);
        }
    }

    //
    // ------------- TESTTHAT -------------
    //
    if ns_prefix == Some("testthat::") || checker.package_in_reach("testthat") {
        if checker.is_rule_enabled(Rule::TestthatExpectLength) {
            checker.report_diagnostic(expect_length(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectMatch) {
            checker.report_diagnostic(expect_match(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectNamed) {
            checker.report_diagnostic(expect_named(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectNoMatch) {
            checker.report_diagnostic(expect_no_match(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectNot) {
            checker.report_diagnostic(expect_not(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectNull) {
            checker.report_diagnostic(expect_null(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectS3Class) {
            checker.report_diagnostic(expect_s3_class(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectS4Class) {
            checker.report_diagnostic(expect_s4_class(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectType) {
            checker.report_diagnostic(expect_type(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::TestthatExpectTrueFalse) {
            checker.report_diagnostic(expect_true_false(r_expr, fn_name)?);
        }
        if checker.is_rule_enabled(Rule::YodaCondition) {
            checker.report_diagnostic(yoda_test(r_expr, fn_name)?);
        }
    }
    Ok(())
}
