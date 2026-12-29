use crate::checker::Checker;
use crate::rule_set::Rule;
use air_r_syntax::RSubset2;

use crate::lints::base::zero_indexing::zero_indexing::zero_indexing_2;

pub fn subset2(r_expr: &RSubset2, checker: &mut Checker) -> anyhow::Result<()> {
    if checker.is_rule_enabled(Rule::ZeroIndexing) {
        checker.report_diagnostic(zero_indexing_2(r_expr)?);
    }
    Ok(())
}
