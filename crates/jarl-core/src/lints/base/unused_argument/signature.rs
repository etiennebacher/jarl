//! Functions whose arguments are chosen by the code that calls them. Their
//! author can't remove an unused argument, so we don't report it.

use std::collections::HashSet;

use air_r_syntax::*;
use biome_rowan::{AstNode, TextRange};
use oak_core::syntax_ext::RIdentifierExt;
use oak_semantic::semantic_index::SemanticIndex;

use crate::db::registered_s3_method;
use crate::lints::base::unused_function::unused_function::{is_assignment_target, local_reads};
use crate::utils::{StatementsExt, get_arg, get_function_name};

/// Functions that R calls when it loads or unloads a package.
const PACKAGE_HOOKS: &[&str] = &[
    ".onLoad",
    ".onAttach",
    ".onDetach",
    ".onUnload",
    ".Last.lib",
    ".First.lib",
];

/// Generics in the packages that R attaches at startup. This includes the
/// primitive functions that dispatch internally and the group generics.
#[rustfmt::skip]
const DEFAULT_GENERICS: &[&str] = &[
    "-", "!", "!=", "[", "[[", "[[<-", "[<-", "@", "@<-", "*", "/", "&", "%*%", "%/%", "%%", "^",
    "+", "<", "<=", "==", ">", ">=", "|", "$", "$<-",
    "Ops", "Math", "Summary", "Complex", "matrixOps",
    "abs", "add1", "aggregate", "AIC", "all", "all.equal", "anova", "any", "anyDuplicated", "anyNA",
    "aperm", "as.array", "as.call", "as.character", "as.complex", "as.data.frame", "as.Date",
    "as.dendrogram", "as.dist", "as.double", "as.environment", "as.expression", "as.function",
    "as.hclust", "as.integer", "as.list", "as.logical", "as.matrix", "as.null", "as.numeric",
    "as.POSIXct", "as.POSIXlt", "as.raw", "as.single", "as.table", "as.ts", "as.vector", "barplot",
    "BIC", "biplot", "boxplot", "by", "c", "case.names", "cbind", "ceiling", "chol",
    "chooseOpsMethod", "close", "coef", "coefficients", "conditionCall", "conditionMessage",
    "confint", "contour", "cut", "cycle", "density", "deriv", "determinant", "deviance",
    "df.residual", "diff", "difftime", "dim", "dim<-", "dimnames", "dimnames<-", "drop1",
    "droplevels", "duplicated", "edit", "effects", "end", "extractAIC", "family", "fitted",
    "fitted.values", "floor", "flush", "format", "formula", "getInitial", "head", "hist",
    "identify", "image", "influence", "is.array", "is.finite", "is.infinite", "is.matrix", "is.na",
    "is.na<-", "is.nan", "is.numeric", "isSymmetric", "julian", "kernapply", "labels", "lag",
    "length", "length<-", "levels", "levels<-", "lines", "log", "logLik", "max", "mean", "median",
    "merge", "min", "model.frame", "model.matrix", "months", "na.omit", "names", "names<-", "nobs",
    "open", "pairs", "persp", "plot", "points", "predict", "pretty", "print", "prod", "profile",
    "qr", "quantile", "quarters", "range", "rbind", "relevel", "reorder", "rep", "resid",
    "residuals", "rev", "round", "row.names", "row.names<-", "rowsum", "scale", "seq", "sequence",
    "sigma", "sign", "signif", "simulate", "solve", "sort", "sort_by", "split", "split<-", "sqrt",
    "stack", "start", "str", "subset", "sum", "summary", "t", "tail", "terms", "text", "time",
    "toBibtex", "toLatex", "toString", "transform", "trunc", "truncate", "type.convert", "unique",
    "units", "units<-", "unlist", "unstack", "update", "variable.names", "vcov", "weekdays",
    "weighted.mean", "weights", "window", "window<-", "with", "within", "xtfrm",
];

/// What the file and its package tell us about the functions called by other
/// code.
pub(super) struct ImposedSignatures<'a> {
    /// Names that the file uses as values (see [`functions_used_as_values`]).
    value_uses: HashSet<String>,
    /// Names that the R/ files of the package use as values.
    package_value_uses: &'a HashSet<String>,
    /// Generics defined in the file, found from `UseMethod("name")`.
    generics: HashSet<String>,
    /// Names in the NAMESPACE file. This includes the generics listed in
    /// `S3method()`.
    namespace_exports: &'a HashSet<String>,
}

impl<'a> ImposedSignatures<'a> {
    pub(super) fn new(
        root: &RSyntaxNode,
        semantic: &SemanticIndex,
        package_value_uses: &'a HashSet<String>,
        namespace_exports: &'a HashSet<String>,
    ) -> anyhow::Result<Self> {
        let mut generics = HashSet::new();
        for node in root.descendants() {
            if let Some(call) = RCall::cast(node)
                && get_function_name(call.function()?) == "UseMethod"
                && let Some(generic) = get_arg(&call, &["generic", "object"], "generic")
                && let Some(AnyRExpression::AnyRValue(AnyRValue::RStringValue(generic))) =
                    generic.value()
            {
                generics.insert(generic.inner_string_text()?.to_string());
            }
        }
        Ok(Self {
            value_uses: functions_used_as_values(root, &local_reads(root, semantic)),
            package_value_uses,
            generics,
            namespace_exports,
        })
    }

    /// Check whether the author of `function` can freely choose its arguments.
    /// This is not the case for:
    /// - a function that isn't assigned to a name, such as
    ///   `lapply(x, function(i) 1)` or a method in a list;
    /// - a named function used as a value, as in `lapply(x, f)`;
    /// - an S3 method, which must accept the arguments of its generic;
    /// - a package hook, such as `.onLoad()`.
    pub(super) fn is_free(&self, function: &RFunctionDefinition) -> anyhow::Result<bool> {
        let Some(name) = assigned_name(function)? else {
            return Ok(false);
        };
        // Another file can only see the functions defined at the top level.
        let is_used_as_value = self.value_uses.contains(&name)
            || (self.package_value_uses.contains(&name) && !is_nested(function));
        Ok(!is_used_as_value
            && !PACKAGE_HOOKS.contains(&name.as_str())
            && !self.is_s3_method(&name))
    }

    /// Check whether `name` is a generic followed by a dot and a class. Both
    /// parts can contain dots, so try each dot.
    fn is_s3_method(&self, name: &str) -> bool {
        name.match_indices('.').any(|(position, _)| {
            let generic = &name[..position];
            DEFAULT_GENERICS.contains(&generic)
                || self.generics.contains(generic)
                || self.namespace_exports.contains(generic)
        })
    }
}

/// Return the names that `root` uses without calling them directly. If one of
/// them is a function, other code chooses the arguments it receives. For
/// example, this returns `f` for:
/// - `lapply(x, f)`;
/// - `g <- f`, or `g <- if (a) f else NULL`;
/// - `function(callback = f) 1`;
/// - `do.call("f", args)`.
///
/// This also returns the methods registered with `s3_register()`, because their
/// generic chooses the arguments. See [`registered_s3_method`].
///
/// Skip `local_reads`, which are the reads of local variables and parameters.
pub(crate) fn functions_used_as_values(
    root: &RSyntaxNode,
    local_reads: &HashSet<TextRange>,
) -> HashSet<String> {
    let mut names = HashSet::new();
    for node in root.descendants() {
        if let Some(identifier) = RIdentifier::cast_ref(&node) {
            if is_value(&node) && !local_reads.contains(&node.text_trimmed_range()) {
                names.insert(identifier.name_text());
            }
        } else if let Some(call) = RCall::cast(node)
            && let Some(name) =
                function_named_in_do_call(&call).or_else(|| registered_s3_method(&call))
        {
            names.insert(name);
        }
    }
    names
}

/// Return `false` if the identifier `node` is called, assigned to, or doesn't
/// refer to a variable, such as `x` in `f(x = 1)` and `df$x`.
fn is_value(node: &RSyntaxNode) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        RSyntaxKind::R_ARGUMENT_NAME_CLAUSE
        | RSyntaxKind::R_PARAMETER
        | RSyntaxKind::R_EXTRACT_EXPRESSION
        | RSyntaxKind::R_NAMESPACE_EXPRESSION => false,
        // The arguments have their own parent, so this is the called function.
        RSyntaxKind::R_CALL => false,
        RSyntaxKind::R_BINARY_EXPRESSION => {
            !is_assignment_target(&parent, node) && !is_called_by_pipe(&parent, node)
        }
        _ => true,
    }
}

/// Check whether `node` is `f` in `x %>% f`, which calls `f(x)`.
fn is_called_by_pipe(parent: &RSyntaxNode, node: &RSyntaxNode) -> bool {
    RBinaryExpression::cast_ref(parent).is_some_and(|pipe| {
        pipe.operator()
            .is_ok_and(|operator| operator.text_trimmed() == "%>%")
            && pipe.right().is_ok_and(|right| right.syntax() == node)
    })
}

/// Return `f` for `do.call("f", args)`.
fn function_named_in_do_call(call: &RCall) -> Option<String> {
    if get_function_name(call.function().ok()?) != "do.call" {
        return None;
    }
    match get_arg(call, &["what"], "what")?.value()? {
        AnyRExpression::AnyRValue(AnyRValue::RStringValue(name)) => {
            Some(name.inner_string_text().ok()?.to_string())
        }
        _ => None,
    }
}

/// Check whether `function` is defined inside another function.
fn is_nested(function: &RFunctionDefinition) -> bool {
    function
        .syntax()
        .ancestors()
        .skip(1)
        .any(|node| node.kind() == RSyntaxKind::R_FUNCTION_DEFINITION)
}

/// Return the name that `function` is assigned to, as in `f <- function() 1` or
/// `"f<-" <- function(x, value) x`.
fn assigned_name(function: &RFunctionDefinition) -> anyhow::Result<Option<String>> {
    let Some(assignment) = function.syntax().parent().and_then(RBinaryExpression::cast) else {
        return Ok(None);
    };
    let target = match assignment.operator()?.kind() {
        RSyntaxKind::ASSIGN | RSyntaxKind::SUPER_ASSIGN | RSyntaxKind::EQUAL => {
            assignment.left()?
        }
        _ => return Ok(None),
    };
    Ok(match target {
        AnyRExpression::RIdentifier(identifier) => Some(identifier.name_text()),
        AnyRExpression::AnyRValue(AnyRValue::RStringValue(string)) => {
            Some(string.inner_string_text()?.to_string())
        }
        _ => None,
    })
}

/// Check whether the function has no real body. This is the case if the body:
/// - is empty or is `NULL`;
/// - only calls one of `stopping_functions`;
/// - calls `.Defunct()` in one of its own statements, even after other code:
///   `function(x) { msg <- "Removed."; .Defunct(msg = msg) }`. A call nested in
///   another statement, such as an `if`, doesn't count.
pub(super) fn is_placeholder(
    function: &RFunctionDefinition,
    stopping_functions: &HashSet<String>,
) -> anyhow::Result<bool> {
    let body = match function.body()? {
        AnyRExpression::RBracedStatements(braced) => {
            let statements: Vec<_> = braced.expressions().into_iter().collect();
            for statement in &statements {
                if let AnyRExpression::RCall(call) = statement
                    && get_function_name(call.function()?) == ".Defunct"
                {
                    return Ok(true);
                }
            }
            match <[_; 1]>::try_from(statements) {
                Ok([statement]) => statement,
                Err(statements) => return Ok(statements.is_empty()),
            }
        }
        body => body,
    };
    Ok(match body {
        AnyRExpression::RNullExpression(_) => true,
        AnyRExpression::RCall(call) => {
            let name = get_function_name(call.function()?);
            stopping_functions.contains(&name)
                || matches!(name.as_str(), "deprecate_stop" | ".NotYetImplemented")
        }
        _ => false,
    })
}
