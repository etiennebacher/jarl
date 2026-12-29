//! Functions whose arguments are chosen by the code that calls them. Their
//! author can't remove an unused argument, so we don't report it.

use std::collections::HashSet;

use air_r_syntax::*;
use biome_rowan::AstNode;
use oak_core::syntax_ext::RIdentifierExt;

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

/// What the file tells us about the functions called by other code.
pub(super) struct ImposedSignatures<'a> {
    /// Names used as the value of an argument, such as `f` in `lapply(x, f)`.
    argument_values: HashSet<String>,
    /// Generics defined in the file, found from `UseMethod("name")`.
    generics: HashSet<String>,
    /// Names in the NAMESPACE file. This includes the generics listed in
    /// `S3method()`.
    namespace_exports: &'a HashSet<String>,
}

impl<'a> ImposedSignatures<'a> {
    pub(super) fn new(
        root: &RSyntaxNode,
        namespace_exports: &'a HashSet<String>,
    ) -> anyhow::Result<Self> {
        let mut argument_values = HashSet::new();
        let mut generics = HashSet::new();
        for node in root.descendants() {
            if let Some(argument) = RArgument::cast_ref(&node) {
                if let Some(AnyRExpression::RIdentifier(value)) = argument.value() {
                    argument_values.insert(value.name_text());
                }
            } else if let Some(call) = RCall::cast(node)
                && get_function_name(call.function()?) == "UseMethod"
                && let Some(generic) = get_arg(&call, &["generic", "object"], "generic")
                && let Some(AnyRExpression::AnyRValue(AnyRValue::RStringValue(generic))) =
                    generic.value()
            {
                generics.insert(generic.inner_string_text()?.to_string());
            }
        }
        Ok(Self { argument_values, generics, namespace_exports })
    }

    /// Check whether the author of `function` can freely choose its arguments.
    /// This is not the case for:
    /// - a function that isn't assigned to a name, such as
    ///   `lapply(x, function(i) 1)` or a method in a list;
    /// - a named function passed to another one, as in `lapply(x, f)`;
    /// - an S3 method, which must accept the arguments of its generic;
    /// - a package hook, such as `.onLoad()`.
    pub(super) fn is_free(&self, function: &RFunctionDefinition) -> anyhow::Result<bool> {
        let Some(name) = assigned_name(function)? else {
            return Ok(false);
        };
        Ok(!self.argument_values.contains(&name)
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

/// Check whether the function has no real body yet. This is the case if the
/// body is empty, is `NULL`, or only calls one of `stopping_functions`.
pub(super) fn is_placeholder(
    function: &RFunctionDefinition,
    stopping_functions: &HashSet<String>,
) -> anyhow::Result<bool> {
    let body = match function.body()? {
        AnyRExpression::RBracedStatements(braced) => {
            let mut statements = braced.expressions().into_iter();
            match (statements.next(), statements.next()) {
                (None, _) => return Ok(true),
                (Some(statement), None) => statement,
                _ => return Ok(false),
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
