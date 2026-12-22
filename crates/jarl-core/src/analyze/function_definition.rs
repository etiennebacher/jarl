use crate::checker::Checker;
use crate::rule_set::Rule;
use air_r_syntax::RFunctionDefinition;

use crate::lints::base::cyclomatic_complexity::cyclomatic_complexity::cyclomatic_complexity;
use crate::lints::base::function_argument::function_argument::function_argument;
use crate::lints::base::function_return::function_return::function_return;
use crate::lints::base::terminal_close::terminal_close::terminal_close;
use crate::lints::base::unreachable_code::unreachable_code::unreachable_code;

pub fn function_definition(
    func: &RFunctionDefinition,
    checker: &mut Checker,
) -> anyhow::Result<()> {
    if checker.is_rule_enabled(Rule::CyclomaticComplexity) {
        let diagnostic = cyclomatic_complexity(func, checker)?;
        checker.report_diagnostic(diagnostic);
    }
    if checker.is_rule_enabled(Rule::FunctionArgument) {
        for diagnostic in function_argument(func)? {
            checker.report_diagnostic(Some(diagnostic));
        }
    }
    if checker.is_rule_enabled(Rule::FunctionReturn) {
        let diagnostics = function_return(func, checker.rule_options.function_return.mode)?;
        for diagnostic in diagnostics {
            checker.report_diagnostic(Some(diagnostic));
        }
    }
    if checker.is_rule_enabled(Rule::TerminalClose) {
        checker.report_diagnostic(terminal_close(func)?);
    }
    if checker.is_rule_enabled(Rule::UnreachableCode) {
        let diagnostics = unreachable_code(func, checker)?;
        for diagnostic in diagnostics {
            checker.report_diagnostic(Some(diagnostic));
        }
    }

    Ok(())
}
