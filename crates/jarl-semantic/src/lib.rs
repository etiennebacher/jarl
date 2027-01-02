//! Semantic information for jarl's lint rules, computed once per file.
//!
//! Lint rules need to know whether a definition is used. `SemanticInfo`
//! answers that question, so rules don't have to walk oak's `SemanticIndex`
//! themselves. A rule calls `info.is_definition_used(scope, def_id)`, in the
//! same way that ruff's rules call `Binding::is_unused()`.

use std::collections::HashSet;

use air_r_parser::RParserOptions;
use air_r_syntax::{
    AnyRArgumentName, AnyRExpression, RArgument, RBinaryExpression, RCall, RForStatement,
    RIfStatement, RStringValue, RSyntaxKind, RSyntaxNode,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxNodeCast, TextRange, TextSize, WalkEvent};
use oak_core::syntax_ext::{AnyRSelectorExt, RIdentifierExt};
use oak_semantic::DefinitionId;
use oak_semantic::effects::BoundArguments;
use oak_semantic::semantic_index::{
    Definition, DefinitionKind, ScopeId, SemanticCallKind, SemanticIndex,
};

/// Cache of the semantic indices built for `source()` targets during one run.
/// The keys are absolute paths.
///
/// Two parts of jarl build the index of a `source()` target:
/// - the resolver, to find the names the target defines;
/// - [`SemanticInfo`], to find the names the target reads.
///
/// Several files often source the same helper. Without this cache, jarl would
/// parse and index that helper once for each of them. Cloning the cache shares
/// the same map, so every resolver and `SemanticInfo` in a run should hold a
/// clone of one cache.
///
/// The cache only makes jarl faster. It never changes which names resolve,
/// because cycle detection still runs separately for each `source()` chain
/// (see the resolver's `visited` set).
///
/// There is one exception. In a cyclic `source()` graph, an index can first be
/// built while the cycle cuts the chain short. The cache stores that truncated
/// index, and a later file then sees it instead of a full one. This case is
/// rare, and the cycle tests cover it.
///
/// In fix mode, jarl rewrites files on disk between iterations. Callers must
/// therefore use a new cache for each iteration, just as they stop reusing
/// per-file indices (`use_cached_index`).
#[derive(Clone, Default)]
pub struct SourceIndexCache {
    inner: std::sync::Arc<
        std::sync::Mutex<
            std::collections::HashMap<std::path::PathBuf, std::sync::Arc<SemanticIndex>>,
        >,
    >,
}

impl std::fmt::Debug for SourceIndexCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceIndexCache")
            .field("entries", &self.inner.lock().unwrap().len())
            .finish()
    }
}

impl SourceIndexCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the cached index for `key` (an absolute path), if one was
    /// already built.
    ///
    /// This releases the lock before it returns, so the caller can build an
    /// index and insert it without a deadlock. If two threads miss the same
    /// key at the same time, both build the index. This is fine: both builds
    /// give the same result, so it doesn't matter which one is stored last.
    pub fn get(&self, key: &std::path::Path) -> Option<std::sync::Arc<SemanticIndex>> {
        self.inner.lock().unwrap().get(key).cloned()
    }

    pub fn insert(&self, key: std::path::PathBuf, index: std::sync::Arc<SemanticIndex>) {
        self.inner.lock().unwrap().insert(key, index);
    }
}

/// Return the semantic index of a `source()` target. Use the cached index if
/// there is one. Otherwise, parse the file, build its index and cache it.
///
/// - `key` is the absolute path used as the cache key.
/// - `path` is the path as written in the `source()` call. This is the path
///   that is read.
/// - `resolver` creates the imports resolver that follows the target's own
///   `source()` calls.
///
/// Both parts of `source()` handling call this function, so each target is
/// parsed and indexed only once. This function doesn't decide whether to
/// follow a target. [`JarlImportsResolver::resolve_source`] decides that with
/// its `visited` set, and both callers only reach this function for targets
/// that it accepted.
fn source_target_index(
    cache: &SourceIndexCache,
    key: &std::path::Path,
    path: &std::path::Path,
    resolver: impl FnOnce(&std::path::Path) -> JarlImportsResolver,
) -> Option<std::sync::Arc<SemanticIndex>> {
    if let Some(index) = cache.get(key) {
        return Some(index);
    }
    let contents = std::fs::read_to_string(path).ok()?;
    let parsed = air_r_parser::parse(&contents, RParserOptions::default());
    if parsed.has_errors() {
        return None;
    }
    let index = std::sync::Arc::new(oak_semantic::build_index(&parsed.tree(), resolver(path)));
    cache.insert(key.to_path_buf(), std::sync::Arc::clone(&index));
    Some(index)
}

/// Semantic information about one file, used by the lint rules.
///
/// It combines oak's [`SemanticIndex`] with extra passes over the syntax
/// tree. jarl builds it once per file.
pub struct SemanticInfo<'a> {
    index: &'a SemanticIndex,
    /// The root syntax node of the file. We need it to turn the `AstPtr`
    /// references stored in [`DefinitionKind`] back into nodes.
    root: RSyntaxNode,
    /// The shared cache of `source()` target indices for this run.
    source_cache: SourceIndexCache,
    /// Assignments inside an `||` or `&&` expression, such as
    /// `cond || (x <- 2)`. Each entry is `(name, assignment range)`.
    /// [`Self::precompute_short_circuit_defs`] resolves them.
    short_circuit_defs: Vec<(String, TextRange)>,
    /// Assignments of the same name in different arguments of one call, such
    /// as `ifelse(cond, w <- 1, w <- 2)`. Each entry is
    /// `(name, argument range)`. [`Self::precompute_branching_defs`] resolves
    /// them.
    ///
    /// The call may evaluate some of these arguments and skip others, so the
    /// assignments are alternatives, not redefinitions. None of them is dead.
    branching_defs: Vec<(String, TextRange)>,
    /// Every assignment in the file, as `(name, assignment range)`, in
    /// document order. [`Self::collect_ast_passes`] collects them in a single
    /// walk.
    ///
    /// Two checks need to know which names a subtree assigns: the one for
    /// branching arguments and the one for short-circuit operands. They read
    /// this list instead of walking the subtree again, which would cost one
    /// walk per nesting level. Because the list is in document order,
    /// [`assignments_in`] can use a binary search on it.
    assignments: Vec<(String, TextRange)>,
    /// The argument ranges of each call that has two or more arguments.
    /// Arguments of the same call share a group id.
    /// [`Self::resolve_assignment_groups`] matches them against
    /// `assignments`.
    branching_args: Vec<(u32, TextRange)>,
    /// Ranges of `||` and `&&` expressions, such as `cond || (x <- 2)`.
    /// [`Self::resolve_assignment_groups`] matches them against
    /// `assignments`.
    short_circuit_ranges: Vec<TextRange>,
    /// Code that runs again on each iteration of a loop.
    /// [`Self::precompute_loop_back_edges`] uses these ranges.
    ///
    /// For `while` and `repeat`, this is the whole statement, because the
    /// condition runs on each iteration. For `for`, this is only the body.
    loop_ranges: Vec<TextRange>,
    /// Reads that oak's index doesn't record, collected by the AST pass. Each
    /// entry is `(name, read range)`. They come from:
    /// - string interpolation (`glue("{x}")`, cli markup, custom delimiters);
    /// - interpolation of a string stored in a variable
    ///   (`msg <- "{x}"; glue(msg)`);
    /// - lookups by name (`do.call("f", …)`, data.table's `..cols`);
    /// - custom infix operators;
    /// - names that a `source()`d file reads from the caller's environment.
    ///
    /// [`Self::precompute_positional_uses`] resolves each read to the
    /// definition visible at its position. So a read doesn't keep alive a
    /// reassignment of the same name that comes later in the same scope.
    positional_uses: Vec<(String, TextRange)>,
    /// Calls that interpolate their arguments, such as `glue(msg)` and
    /// `cli_abort(msg)`. Each entry is `(call, interpolation style)`.
    /// [`Self::collect_interpolated_variable_uses`] looks up the variables
    /// passed to these calls.
    interpolating_calls: Vec<(RCall, InterpolationFlavor)>,
    /// Code that R parses but never evaluates. An identifier in one of these
    /// ranges is neither a definition nor a use.
    ///
    /// These ranges come from two sources:
    /// - Quoting calls that oak's effects registry doesn't cover: `Quote(…)`,
    ///   `expression(…)` and `alist(…)`. Oak handles `quote()`, `bquote()`
    ///   and `substitute()` itself: their arguments never enter the index, so
    ///   they need no range here.
    /// - Ranges that the caller marks as unevaluated (see
    ///   [`SemanticInfo::build`]). This is how jarl skips an Rmd or Qmd chunk
    ///   with `eval = FALSE`.
    nse_ranges: Vec<TextRange>,
    /// Packages that this file can use. A package is available if:
    /// - the file attaches it with `library()` or `require()`;
    /// - it is listed in DESCRIPTION, when linting package code;
    /// - the file calls one of its functions with `pkg::fn()`.
    ///
    /// jarl only recognises a package's idioms, such as `{x}` interpolation or
    /// data.table's `..name`, when that package is available. For example, a
    /// file that never mentions cli doesn't get cli's markup rules.
    available_packages: HashSet<String>,
    /// Ranges of formulas written with `~` as a binary operator, such as
    /// `y ~ x`.
    formula_ranges: Vec<TextRange>,
    /// Expressions that run in an environment that the call then returns, as
    /// in `within(data, expr)`. A binding created there becomes part of the
    /// result. It is not a local temporary.
    returned_env_ranges: Vec<TextRange>,
    /// Function definitions inside a [`Self::returned_env_ranges`] entry. Such
    /// a function runs in its own frame, so its local variables are ordinary
    /// temporaries again, and jarl still lints them.
    returned_env_functions: Vec<TextRange>,
    /// Whether any package that provides `{...}` interpolation is available.
    /// If none is, jarl skips the ancestor walk that [`interpolation_flavor`]
    /// does for each string literal.
    has_any_interpolation_package: bool,
    /// Definitions that some use reaches. [`SemanticInfo::is_definition_used`]
    /// reads this set.
    ///
    /// [`Self::precompute_reaching_uses`] fills it with the uses that oak
    /// records, including uses of free variables in nested closures. The later
    /// passes in [`SemanticInfo::build`] add the uses that oak misses.
    reaching_used: HashSet<(ScopeId, DefinitionId)>,
}

impl<'a> SemanticInfo<'a> {
    /// Build the semantic information for one file.
    ///
    /// This first runs the AST pass, which collects extra uses, NSE ranges
    /// and formula ranges. It then works out which definitions each use
    /// reaches, from oak's use-def maps.
    ///
    /// `unevaluated` lists ranges that the caller already knows never run.
    /// The AST pass adds its own ranges to these. Callers that lint plain R
    /// code pass an empty list. The Rmd and Qmd path passes the chunks marked
    /// `eval = FALSE`.
    pub fn build(
        root: &RSyntaxNode,
        expressions: &[RSyntaxNode],
        index: &'a SemanticIndex,
        source_cache: &SourceIndexCache,
        loaded_packages: &[String],
        unevaluated: &[TextRange],
    ) -> Self {
        // A `pkg::fn()` call uses a package without attaching it. So we count
        // these packages too, in addition to the ones the caller found from
        // `library()` calls and DESCRIPTION.
        let mut available_packages: HashSet<String> = loaded_packages.iter().cloned().collect();
        available_packages.extend(
            index
                .namespace_accesses()
                .iter()
                .map(|access| access.package().to_string()),
        );
        let has_any_interpolation_package = INTERPOLATION_PACKAGES
            .iter()
            .any(|package| available_packages.contains(*package));
        let mut this = Self {
            index,
            root: root.clone(),
            source_cache: source_cache.clone(),
            short_circuit_defs: Vec::new(),
            branching_defs: Vec::new(),
            assignments: Vec::new(),
            branching_args: Vec::new(),
            short_circuit_ranges: Vec::new(),
            loop_ranges: Vec::new(),
            positional_uses: Vec::new(),
            interpolating_calls: Vec::new(),
            nse_ranges: unevaluated.to_vec(),
            available_packages,
            formula_ranges: Vec::new(),
            returned_env_ranges: Vec::new(),
            returned_env_functions: Vec::new(),
            has_any_interpolation_package,
            reaching_used: HashSet::new(),
        };
        this.collect_ast_passes(expressions);
        this.resolve_assignment_groups();
        this.collect_sourced_file_uses();
        this.collect_interpolated_variable_uses();
        let scopes: Vec<ScopeId> = this.scope_ids().collect();
        this.precompute_reaching_uses(&scopes);
        // This must run before `precompute_positional_uses`, which empties
        // `positional_uses`. The loop pass also reads that list, because an
        // interpolation inside a loop runs again on the next iteration.
        this.precompute_loop_back_edges(&scopes);
        this.precompute_positional_uses();
        this.precompute_branching_defs();
        this.precompute_short_circuit_defs();
        this
    }

    pub fn root(&self) -> &RSyntaxNode {
        &self.root
    }

    /// Iterate over all scopes in source order. The file scope comes first.
    /// Oak's index guarantees this order.
    pub fn scope_ids(&self) -> impl Iterator<Item = ScopeId> + '_ {
        self.index.scope_ids()
    }

    // ── High-level queries ────────────────────────────────────────────

    /// Return `true` if some use reaches this definition. A use can be:
    /// - a read that oak's index records;
    /// - a read that the AST pass collected, such as a string interpolation;
    /// - a read on the next iteration of a loop.
    ///
    /// Each of these reads resolves through the scope chain. So only a read
    /// that can actually see the definition keeps it alive.
    pub fn is_definition_used(&self, scope_id: ScopeId, def_id: DefinitionId) -> bool {
        self.reaching_used.contains(&(scope_id, def_id))
    }

    /// Return the name range of the last assignment of `name` that comes
    /// before `range` and can reach it. This doesn't check whether the value
    /// is read in between. `range` must be the range of an assignment of
    /// `name`; otherwise this returns `None`.
    ///
    /// Rules use this to report an assignment that silently overwrites a
    /// value the author may have wanted to keep.
    pub fn last_assignment_before(&self, name: &str, range: TextRange) -> Option<TextRange> {
        let (scope, current_id) = self.index.scope_ids().find_map(|scope| {
            self.index
                .definitions(scope)
                .iter()
                .find(|(_, def)| {
                    self.definition_syntax_range(def) == Some(range)
                        && self.index.symbols(scope).symbol(def.symbol()).name() == name
                })
                .map(|(id, _)| (scope, id))
        })?;

        self.index
            .ancestor_scope_ids(scope)
            .filter_map(|owner| Some((owner, self.index.symbols(owner).id(name)?)))
            .flat_map(|(owner, symbol_id)| {
                self.index
                    .definitions(owner)
                    .iter()
                    .filter(move |(def_id, def)| {
                        !(owner == scope && *def_id == current_id)
                            && def.symbol() == symbol_id
                            && def.range().start() < range.start()
                            && matches!(
                                def.kind(),
                                DefinitionKind::Assignment(_)
                                    | DefinitionKind::SuperAssignment(_)
                                    | DefinitionKind::Assign { .. }
                            )
                            && !self.is_in_nse(def.range())
                            && self.assignment_reaches(range, def.range())
                    })
                    .map(|(_, def)| def.range())
            })
            .max_by_key(|previous| previous.start())
    }

    /// Return `false` if `current` and `previous` are in different branches
    /// of the same `if`, because one can't reach the other. Return `true`
    /// otherwise.
    ///
    /// This stays conservative for other control flow. For example, an
    /// assignment inside a branch can reach code after the branch, because
    /// the branch may have run.
    fn assignment_reaches(&self, current: TextRange, previous: TextRange) -> bool {
        self.root
            .descendants()
            .filter_map(RIfStatement::cast)
            .all(|if_statement| {
                let consequence = if_statement
                    .consequence()
                    .ok()
                    .map(|expression| expression.syntax().text_trimmed_range());
                let alternative = if_statement
                    .else_clause()
                    .and_then(|clause| clause.alternative().ok())
                    .map(|expression| expression.syntax().text_trimmed_range());

                let current_branch = Self::branch_for_range(current, consequence, alternative);
                let previous_branch = Self::branch_for_range(previous, consequence, alternative);
                current_branch.is_none()
                    || previous_branch.is_none()
                    || current_branch == previous_branch
            })
    }

    fn definition_syntax_range(&self, def: &Definition) -> Option<TextRange> {
        match def.kind() {
            DefinitionKind::Assignment(pointer) | DefinitionKind::SuperAssignment(pointer) => {
                Some(pointer.to_node(&self.root).syntax().text_trimmed_range())
            }
            DefinitionKind::Assign { node, .. } => {
                Some(node.to_node(&self.root).syntax().text_trimmed_range())
            }
            _ => None,
        }
    }

    // ── Low-level predicates (combine them in new rules) ──────────────

    pub fn is_in_formula(&self, range: TextRange) -> bool {
        in_any_range(range, &self.formula_ranges)
    }

    /// Return `true` if this file can use `package`. jarl only recognises a
    /// package's idioms when this is true.
    pub fn package_available(&self, package: &str) -> bool {
        self.available_packages.contains(package)
    }

    /// Return `true` if `range` is in code that R captures without running,
    /// such as the arguments of `expression(...)` or `alist(...)`. An
    /// assignment or a read there doesn't affect the real binding.
    ///
    /// This only covers the quoting calls that oak's effects registry doesn't
    /// model. The arguments of `quote()`, `bquote()` and `substitute()` never
    /// enter the index in the first place. It also covers the ranges that the
    /// caller marked as unevaluated, such as Rmd chunks with `eval = FALSE`.
    pub fn is_in_nse(&self, range: TextRange) -> bool {
        in_any_range(range, &self.nse_ranges)
    }

    /// Return `true` if `range` is in an expression whose assignments are the
    /// result of the enclosing call.
    ///
    /// For example, `within(data, expr)` runs `expr` in an environment built
    /// from `data`, and returns what that environment holds. Each binding
    /// that `expr` creates comes back as a column. So these bindings are the
    /// point of the call, not dead stores.
    ///
    /// `if` and `for` bodies inside `expr` share that environment. A function
    /// defined there gets its own frame, so its local variables are excluded.
    pub fn is_in_returned_env(&self, range: TextRange) -> bool {
        in_any_range(range, &self.returned_env_ranges)
            && !in_any_range(range, &self.returned_env_functions)
    }

    fn branch_for_range(
        range: TextRange,
        consequence: Option<TextRange>,
        alternative: Option<TextRange>,
    ) -> Option<bool> {
        if consequence.is_some_and(|branch| branch.contains_range(range)) {
            Some(true)
        } else if alternative.is_some_and(|branch| branch.contains_range(range)) {
            Some(false)
        } else {
            None
        }
    }

    // ── Internal: AST pass ────────────────────────────────────────────

    fn collect_ast_passes(&mut self, expressions: &[RSyntaxNode]) {
        for expr in expressions {
            for node in expr.descendants() {
                self.visit_node(&node);
            }
        }
    }

    fn visit_node(&mut self, node: &RSyntaxNode) {
        match node.kind() {
            RSyntaxKind::R_STRING_VALUE => self.collect_string_interpolation(node),
            RSyntaxKind::R_CALL => {
                if let Some(call) = node.clone().cast::<RCall>() {
                    self.visit_call(&call);
                }
            }
            RSyntaxKind::R_IDENTIFIER => self.collect_dotdot_identifier(node),
            RSyntaxKind::R_BINARY_EXPRESSION => {
                if let Some(bin) = node.clone().cast::<RBinaryExpression>() {
                    self.visit_binary(&bin);
                }
            }
            // R evaluates a `while` condition on each iteration, so we record
            // the whole statement. R evaluates a `for` sequence only once,
            // before the loop starts, so we only record the body.
            RSyntaxKind::R_WHILE_STATEMENT | RSyntaxKind::R_REPEAT_STATEMENT => {
                self.loop_ranges.push(node.text_trimmed_range());
            }
            RSyntaxKind::R_FOR_STATEMENT => {
                if let Some(body) = node
                    .clone()
                    .cast::<RForStatement>()
                    .and_then(|stmt| stmt.body().ok())
                {
                    self.loop_ranges.push(body.syntax().text_trimmed_range());
                }
            }
            _ => {}
        }
    }

    /// Record data.table's `..cols` syntax as a read of `cols`.
    ///
    /// Only identifier nodes reach this function. The lexer reserves
    /// `R_DOT_DOT_I` for `..` followed by digits (`..1`), so `..cols` is a
    /// plain identifier.
    fn collect_dotdot_identifier(&mut self, node: &RSyntaxNode) {
        // In `dt[, ..cols]`, the `..` prefix tells data.table to look up
        // `cols` in the calling frame. Without data.table, `..cols` is an
        // ordinary identifier, and reading it doesn't read `cols`.
        if !self.package_available("data.table") {
            return;
        }
        let Some(token) = node.first_token() else {
            return;
        };
        let text = token.text_trimmed();
        if let Some(stripped) = text.strip_prefix("..")
            && stripped
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '.')
        {
            // The lookup happens where `..cols` is written, so it reads the
            // binding visible at that position.
            self.positional_uses
                .push((stripped.to_string(), node.text_trimmed_range()));
        }
    }

    fn collect_string_interpolation(&mut self, node: &RSyntaxNode) {
        // A string only contains code when it's passed to an interpolating
        // call. In `message("{x}")`, `{x}` is literal text and reads nothing.
        // The package that provides the call must also be available, so
        // `glue("{x}")` in a file that never mentions glue stays literal too.
        // The package check is the cheapest, so it comes first.
        if !self.has_any_interpolation_package {
            return;
        }
        let Some((flavor, package)) = interpolation_flavor(node) else {
            return;
        };
        if !self.package_available(package) {
            return;
        }
        let Some(content) = string_literal_value(node) else {
            return;
        };
        // The read happens where the string is, so identifiers in it resolve
        // to the definitions visible at this position.
        let read_range = node.text_trimmed_range();
        // This scan uses glue's default delimiters.
        // `collect_custom_glue_interpolation` handles calls that change
        // them with `.open` and `.close`.
        self.collect_flavored_interpolation(&content, flavor, ("{", "}"), read_range);
    }

    /// Collect the identifiers that `content` reads when a call interpolates
    /// it. `flavor` is the interpolation style of that call.
    ///
    /// `open` and `close` are glue's delimiters. cli strings ignore them,
    /// because cli always uses `{` and `}`.
    fn collect_flavored_interpolation(
        &mut self,
        content: &str,
        flavor: InterpolationFlavor,
        (open, close): (&str, &str),
        read_range: TextRange,
    ) {
        match flavor {
            // cli's inline markup (`{.field {x}}`) mixes styling with
            // interpolation. So cli strings need a scan that understands the
            // markup, not the plain glue scan.
            InterpolationFlavor::CliMarkup => self.collect_cli_interpolation(content, read_range),
            InterpolationFlavor::Glue => {
                for segment in scan_interpolation_segments(content, open, close) {
                    self.collect_interpolation_reads(segment, read_range);
                }
            }
        }
    }

    /// Collect the identifiers that a cli-formatted string reads.
    ///
    /// cli uses glue's `{...}` interpolation, and adds inline markup of the
    /// form `{.class content}`. The `.class` and the literal `content` are
    /// styling, not R code. But a `{...}` nested inside the content is still
    /// interpolated. So `{.field {x}}` reads `x`, but `{.field x}` doesn't.
    ///
    /// This function scans the content of each markup span again,
    /// recursively. It parses the other segments as R code.
    fn collect_cli_interpolation(&mut self, content: &str, read_range: TextRange) {
        for segment in scan_interpolation_segments(content, "{", "}") {
            if let Some(inner) = cli_markup_content(segment) {
                self.collect_cli_interpolation(inner, read_range);
            } else {
                self.collect_interpolation_reads(segment, read_range);
            }
        }
    }

    /// Collect the reads in glue calls that use custom delimiters.
    ///
    /// glue functions can change the interpolation delimiters with `.open`
    /// and `.close`, as in `glue("<x>", .open = "<", .close = ">")`.
    /// [`Self::collect_string_interpolation`] only looks for the default `{}`.
    /// So when a call sets custom delimiters, this function scans its unnamed
    /// string arguments again with those delimiters, and records the
    /// identifiers as positional uses.
    ///
    /// It scans the string contents without the quotes, not the raw token
    /// text. Otherwise, a custom delimiter like `(` or `)` would clash with
    /// the parentheses of a raw string such as `r"(...)"`.
    fn collect_custom_glue_interpolation(&mut self, call_name: &str, args: &[RArgument]) {
        let Some(package) = glue_interpolation_package(call_name) else {
            return;
        };
        if !self.package_available(package) {
            return;
        }
        // Do nothing unless the call changes a delimiter.
        // `collect_string_interpolation` already handles the default case.
        let (open, close) = glue_delimiters(args);
        if open == "{" && close == "}" {
            return;
        }
        for arg in args {
            if arg.name_clause().is_some() {
                continue;
            }
            let Some(value) = arg.value() else {
                continue;
            };
            let value = value.syntax();
            if value.kind() != RSyntaxKind::R_STRING_VALUE {
                continue;
            }
            let Some(content) = string_literal_value(value) else {
                continue;
            };
            let read_range = value.text_trimmed_range();
            for segment in scan_interpolation_segments(&content, &open, &close) {
                self.collect_interpolation_reads(segment, read_range);
            }
        }
    }

    /// Collect the reads in strings that are stored in a variable before a call
    /// interpolates them, as in `msg <- "hi {foo}"; cli_abort(msg)`.
    ///
    /// R only reads `foo` when `cli_abort()` runs, not when it assigns `msg`.
    /// So we record the read where `msg` is passed to the call. It resolves to
    /// the definition of `foo` visible there.
    fn collect_interpolated_variable_uses(&mut self) {
        for (call, flavor) in std::mem::take(&mut self.interpolating_calls) {
            let args = call_args(&call);
            let (open, close) = glue_delimiters(&args);
            let identifiers = args
                .iter()
                .filter_map(|arg| arg.value())
                .flat_map(|value| value.syntax().descendants())
                .filter(|node| node.kind() == RSyntaxKind::R_IDENTIFIER);
            for identifier in identifiers {
                let read_range = identifier.text_trimmed_range();
                for content in self.strings_reaching(read_range.start()) {
                    self.collect_flavored_interpolation(
                        &content,
                        flavor,
                        (&open, &close),
                        read_range,
                    );
                }
            }
        }
    }

    /// Return the string literals that can be part of the value of the
    /// variable read at `pos`. Return an empty list if there is no variable
    /// read at `pos`.
    ///
    /// The value can use other variables, so we follow those too. For example,
    /// in `msg <- "a"; msg <- c(msg, "b"); glue(msg)`, the `msg` passed to
    /// `glue()` gives `a` and `b`.
    ///
    /// We skip two parts of a value:
    /// - Function definitions. Their strings are in the function's code, not
    ///   in the value.
    /// - Interpolating calls. In `msg <- glue("{x}")`, glue already replaced
    ///   `{x}`. So a later call that receives `msg` doesn't read `x` again.
    fn strings_reaching(&self, pos: TextSize) -> Vec<String> {
        let mut strings = Vec::new();
        let mut pending = vec![pos];
        // In a loop, a definition can depend on itself, as in
        // `msg <- c(msg, "a")`. So we visit each definition only once.
        let mut visited: HashSet<(ScopeId, DefinitionId)> = HashSet::new();
        while let Some(pos) = pending.pop() {
            let Some((scope, use_id, _)) = self.index.use_at(pos) else {
                continue;
            };
            for (def_scope, def_id) in self.index.reaching_definitions(scope, use_id) {
                if !visited.insert((def_scope, def_id)) {
                    continue;
                }
                let def = &self.index.definitions(def_scope)[def_id];
                let Some(value) = definition_value(def, &self.root) else {
                    continue;
                };
                let mut preorder = value.preorder();
                while let Some(event) = preorder.next() {
                    let WalkEvent::Enter(node) = event else {
                        continue;
                    };
                    match node.kind() {
                        RSyntaxKind::R_FUNCTION_DEFINITION => preorder.skip_subtree(),
                        RSyntaxKind::R_CALL => {
                            if let Some(call) = node.cast::<RCall>()
                                && self.available_interpolation(&call).is_some()
                            {
                                preorder.skip_subtree();
                            }
                        }
                        RSyntaxKind::R_STRING_VALUE => strings.extend(string_literal_value(&node)),
                        RSyntaxKind::R_IDENTIFIER => {
                            pending.push(node.text_trimmed_range().start());
                        }
                        _ => {}
                    }
                }
            }
        }
        strings
    }

    /// Return the interpolation style of `call`, if this file can use the
    /// package that provides the called function.
    fn available_interpolation(&self, call: &RCall) -> Option<InterpolationFlavor> {
        let (flavor, package) = call_interpolation(&call_name(call)?)?;
        self.package_available(package).then_some(flavor)
    }

    /// Parse the code inside a glue-style `{...}` as R code, and record what
    /// it reads as positional uses at `read_range`.
    ///
    /// We build a semantic index for the snippet, instead of only looking for
    /// identifiers. So the snippet is treated like any other code:
    /// - a member name (`x$a`, `pkg::x`) is not a read;
    /// - a name that the snippet defines itself, as in
    ///   `{sapply(v, function(a) a)}`, doesn't read anything outside it.
    fn collect_interpolation_reads(&mut self, src: &str, read_range: TextRange) {
        let parsed = air_r_parser::parse(src, RParserOptions::default());
        if parsed.has_errors() {
            return;
        }
        // A snippet can't call `source()` or attach a package, so it needs no
        // resolver.
        let index = oak_semantic::build_index(&parsed.tree(), oak_semantic::NoopImportsResolver);
        self.positional_uses
            .extend(free_uses(&index).map(|name| (name, read_range)));
    }

    fn visit_binary(&mut self, bin: &RBinaryExpression) {
        // Every assignment is a binary expression, so this pass sees each one
        // exactly once, however many enclosing calls later ask what a subtree
        // assigns. We record it before the operator checks below, because
        // they can return early.
        let range = bin.syntax().text_trimmed_range();
        if let Some(name) = assignment_lhs_name(bin.syntax()) {
            self.assignments.push((name, range));
        }

        let Ok(op) = bin.operator() else {
            return;
        };
        let op_text = op.text_trimmed();
        // A formula is a binary expression with the `~` operator. Inside a
        // formula, `=` is not an assignment: it is the syntax for a named
        // argument. We record the formula's range so that these `=` aren't
        // treated as definitions.
        //
        // But reads in a formula still use the bindings. In
        // `X <- 2; lm(1 ~ X)`, R looks up `X` when it evaluates the formula.
        // So we don't add the formula to `nse_ranges`.
        if op_text == "~" {
            self.formula_ranges.push(bin.syntax().text_trimmed_range());
            return;
        }

        // Oak doesn't count `a %op% b` as a use of the `%op%` binding. So a
        // custom operator that is only ever used this way would look unused.
        // To fix this, we record the operator name as a read at the call
        // site. Only user-defined `%...%` bindings can match: R's built-in
        // operators have no local definition to keep alive.
        if op_text.starts_with('%') && op_text.ends_with('%') {
            self.positional_uses
                .push((op_text.to_string(), op.text_trimmed_range()));
        }

        // `&&` and `||` may skip their right operand. In `cond || (x <- 2)`,
        // the assignment may never run, so earlier definitions of `x` must
        // stay alive. We record the expression here, and
        // `precompute_short_circuit_defs` later finds the earlier definitions
        // it keeps alive.
        //
        // `&` and `|` don't skip anything: they always evaluate both
        // operands. An assignment inside them always runs, and replaces
        // earlier definitions.
        if op_text == "||" || op_text == "&&" {
            self.short_circuit_ranges.push(range);
        }
    }

    /// Record the argument ranges of this call as one group, for
    /// [`Self::resolve_assignment_groups`]. A call needs at least two
    /// arguments for one of them to be an alternative to another.
    fn collect_branching_argument_ranges(&mut self, args: &[RArgument]) {
        if args.len() < 2 {
            return;
        }
        let group = self.branching_args.last().map_or(0, |(id, _)| id + 1);
        self.branching_args.extend(
            args.iter()
                .filter_map(|arg| arg.value())
                .map(|value| (group, value.syntax().text_trimmed_range())),
        );
    }

    fn visit_call(&mut self, call: &RCall) {
        let args = call_args(call);

        self.collect_branching_argument_ranges(&args);

        let Some(name) = call_name(call) else {
            return;
        };

        self.collect_custom_glue_interpolation(&name, &args);
        if let Some(flavor) = self.available_interpolation(call) {
            self.interpolating_calls.push((call.clone(), flavor));
        }

        match name.as_str() {
            // Quoting calls that oak's effects registry doesn't cover.
            //
            // Oak covers `quote`, `bquote` and `substitute`: it drops their
            // quoted arguments from the index. It still records the parts
            // that R evaluates as real uses: the `.()` holes in `bquote`, and
            // the symbols that `substitute` replaces from its frame.
            //
            // Only the quoted `expr` argument is NSE. R evaluates any other
            // argument normally, so its identifiers stay real uses.
            "Quote" => {
                let bound = BoundArguments::new(call, &["expr"]);
                if let Some(expr) = bound.as_ref().and_then(|b| b.get("expr")) {
                    self.nse_ranges.push(expr.syntax().text_trimmed_range());
                }
            }
            // `expression(...)` and `alist(...)` quote every argument: they
            // store the values without evaluating them. So in `alist(x <- 1)`,
            // the assignment is captured code, not a real definition of `x`.
            "expression" | "alist" => {
                for arg in &args {
                    if let Some(value) = arg.value() {
                        self.nse_ranges.push(value.syntax().text_trimmed_range());
                    }
                }
            }
            // `within(data, expr)` evaluates `expr` in an environment built
            // from `data`, and returns what that environment holds. So an
            // assignment in `expr` is part of the call's result. Only `expr`
            // is treated this way: R evaluates `data` normally.
            "within" => {
                let bound = BoundArguments::new(call, &["data", "expr"]);
                if let Some(expr) = bound.as_ref().and_then(|b| b.get("expr")) {
                    let node = expr.syntax();
                    self.returned_env_ranges.push(node.text_trimmed_range());
                    self.returned_env_functions.extend(
                        node.descendants()
                            .filter(|d| d.kind() == RSyntaxKind::R_FUNCTION_DEFINITION)
                            .map(|d| d.text_trimmed_range()),
                    );
                }
            }
            // These functions look up a function by name, where they are
            // called. So the string reads the binding visible there, just like
            // an identifier would.
            "do.call" | "match.fun" | "Recall" | "getFunction" => {
                if let Some(value) = args.first().and_then(|arg| arg.value())
                    && let Some(s) = string_literal_value(value.syntax())
                {
                    self.positional_uses
                        .push((s, value.syntax().text_trimmed_range()));
                }
            }
            _ => {}
        }
    }

    /// Record the free uses of every file that this file loads with
    /// `source()`. See [`free_uses`] for what "free" means.
    ///
    /// Oak provides the `source()` calls: while building the index, it
    /// already extracted each path and resolved it to a URL. If we looked for
    /// `source()` calls by name here instead, we would skip the checks that
    /// oak applies:
    /// - A local function named `source`
    ///   (`source <- function(x) invisible(x)`) is not R's `source()`, and
    ///   reads nothing.
    /// - A `local =` argument that isn't a literal
    ///   (`source("helper.R", local = new.env())`) runs the target in an
    ///   environment that this file's bindings never reach.
    ///
    /// `resolved` is `None` when oak couldn't find the target. This happens
    /// with:
    /// - a computed path;
    /// - a missing or unparseable file;
    /// - a way of sourcing a whole directory that the resolver doesn't
    ///   support;
    /// - a target that the `source()` chain already visited.
    ///
    /// We skip these targets. Otherwise, we would read files that the chain's
    /// cycle check rejected.
    fn collect_sourced_file_uses(&mut self) {
        let targets: Vec<(std::path::PathBuf, TextRange)> = self
            .index
            .semantic_calls()
            .iter()
            .filter_map(|call| match call.kind() {
                SemanticCallKind::Source { resolved, .. } => {
                    resolved.as_ref().map(|url| (url, call.range()))
                }
                _ => None,
            })
            .filter_map(|(url, range)| Some((url.to_file_path().ok()?, range)))
            .collect();
        for (target, call_range) in &targets {
            self.import_uses_from_sourced_file(target, *call_range);
        }
    }

    /// Record the free uses of a `source()` target as reads of this file's
    /// bindings at `call_range`. See [`free_uses`] for what "free" means.
    ///
    /// R's `source()` runs the target in the caller's environment. So when the
    /// sourced script reads a name without defining it first, it reads a
    /// binding of this file: the one visible at the `source()` call, because
    /// that is where the script runs.
    ///
    /// We use the target's semantic index, instead of collecting raw
    /// identifiers. This keeps out things that aren't reads of the caller's
    /// bindings:
    /// - a member name (`df$x`, `pkg::x`) is never a use;
    /// - a read that reaches a definition in the target itself
    ///   (`x <- 2; print(x)`) stays inside the target.
    fn import_uses_from_sourced_file(&mut self, target: &std::path::Path, call_range: TextRange) {
        // The resolver usually built this index already, while indexing the
        // current file, so this is normally a cache hit. Building it here is
        // a fallback for a target that came from somewhere else.
        //
        // The target's own `source()` calls add Import definitions to its
        // index. So a read that a deeper file satisfies doesn't count as free
        // here. The cross-file pass credits that deeper file instead.
        let Some(index) = source_target_index(&self.source_cache, target, target, |path| {
            JarlImportsResolver::with_cache(path, self.source_cache.clone())
        }) else {
            return;
        };
        self.positional_uses
            .extend(free_uses(&index).map(|name| (name, call_range)));
    }

    // ── Internal: reach / closure analysis ────────────────────────────

    /// Mark every definition that a non-NSE use reaches, in every scope.
    ///
    /// For a local read, `reaching_definitions` returns the local definitions
    /// that reach it. For a free variable in a nested closure, it returns the
    /// definitions in the enclosing scopes that the closure captures. So one
    /// pass over all uses covers both cases.
    ///
    /// We skip uses inside an NSE argument (`expression(x)`, …), because they
    /// don't read a binding.
    fn precompute_reaching_uses(&mut self, scopes: &[ScopeId]) {
        let index = self.index;
        for &scope_id in scopes {
            for (use_id, u) in index.uses(scope_id).iter() {
                if self.is_in_nse(u.range()) {
                    continue;
                }
                for (def_scope, def_id) in index.reaching_definitions(scope_id, use_id) {
                    self.mark_reaching_definition_used(def_scope, def_id);
                }
            }
        }
    }

    /// Mark a definition as used, because a real read reaches it.
    ///
    /// Oak doesn't model some quoting calls, such as `expression()`. In
    /// `expression(x <- 2)`, the assignment is quoted code that never runs.
    /// But in oak's dataflow, it still hides an earlier real definition of
    /// `x`. So a later real read resolves to the quoted definition, instead of
    /// the binding it actually reads. In that case, we find the closest
    /// earlier real definition of the same symbol, and mark that one as used.
    fn mark_reaching_definition_used(&mut self, def_scope: ScopeId, def_id: DefinitionId) {
        let def = &self.index.definitions(def_scope)[def_id];
        if !self.is_in_nse(def.range()) {
            self.reaching_used.insert((def_scope, def_id));
            return;
        }
        if let Some(real_id) = self.preceding_real_definition(def_scope, def) {
            self.reaching_used.insert((def_scope, real_id));
        }
    }

    /// Return the closest definition of `target`'s symbol in `scope` that
    /// starts before `target` and is not in quoted code.
    fn preceding_real_definition(
        &self,
        scope: ScopeId,
        target: &Definition,
    ) -> Option<DefinitionId> {
        let symbol = target.symbol();
        let cutoff = target.range().start();
        let mut best: Option<(DefinitionId, TextRange)> = None;
        for (id, def) in self.index.definitions(scope).iter() {
            if def.symbol() != symbol || def.range().start() >= cutoff {
                continue;
            }
            if self.is_in_nse(def.range()) {
                continue;
            }
            if best.is_none_or(|(_, best_range)| def.range().start() > best_range.start()) {
                best = Some((id, def.range()));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Model the jump back to the top of a loop.
    ///
    /// At the end of each iteration, the loop jumps back to its start. So a
    /// use that comes earlier in the loop can read an assignment from the
    /// previous iteration. This happens:
    /// - in the condition: `while (x) { x <- f() }`;
    /// - in earlier statements of the body:
    ///   `for (i in is) { g(x); x <- h(i) }`.
    ///
    /// Oak reads the file from top to bottom, and only links a definition to
    /// the uses that come after it. So it misses these reads.
    ///
    /// For each use inside a loop, we mark the definitions of the same name
    /// that come after the use but are still inside the loop. These are what
    /// the next iteration reads. We don't mark a definition that the loop
    /// never reads again. So `for (x in 1:3) { y <- x + 1 }` still reports
    /// `y`.
    ///
    /// This covers both kinds of reads: the ones in oak's index, and the
    /// positional ones from the AST pass. An interpolation is a read like any
    /// other. So in `for (i in 1:3) { print(glue("{x}")); x <- i }`, the next
    /// iteration reads `x` too.
    fn precompute_loop_back_edges(&mut self, scopes: &[ScopeId]) {
        if self.loop_ranges.is_empty() {
            return;
        }
        let index = self.index;
        // Collect the back edges first, because marking them needs a mutable
        // `self`.
        let mut back_edges: Vec<(String, ScopeId, TextSize, TextRange)> = Vec::new();
        for &scope_id in scopes {
            let symbols = index.symbols(scope_id);
            for (_, u) in index.uses(scope_id).iter() {
                if self.is_in_nse(u.range()) {
                    continue;
                }
                let name = symbols.symbol(u.symbol()).name();
                self.queue_back_edges(&mut back_edges, name, scope_id, u.range());
            }
        }
        // Interpolation reads are not in oak's list of uses.
        // `precompute_positional_uses` resolves them later, but it only looks
        // at definitions before the read. So we add their back edges here.
        for (name, read_range) in &self.positional_uses {
            let (read_scope, _) = index.scope_at(read_range.start());
            self.queue_back_edges(&mut back_edges, name, read_scope, *read_range);
        }
        for (name, scope_id, pos, loop_range) in back_edges {
            self.mark_lookup(&name, scope_id, |def, _| {
                // The next iteration reads the definitions that come after the
                // use and are still inside the loop. The first iteration reads
                // the definitions before the use. These define the name, but
                // the back edge doesn't mark them.
                let back_edge =
                    def.range().start() >= pos && loop_range.contains_range(def.range());
                (back_edge || def.range().start() < pos, back_edge)
            });
        }
    }

    /// Add one back edge for each loop that contains the read of `name` at
    /// `range`. With nested loops, each enclosing loop can jump back to the
    /// read, so all of them count.
    fn queue_back_edges(
        &self,
        queue: &mut Vec<(String, ScopeId, TextSize, TextRange)>,
        name: &str,
        scope: ScopeId,
        range: TextRange,
    ) {
        for loop_range in self
            .loop_ranges
            .iter()
            .filter(|loop_range| loop_range.contains_range(range))
        {
            queue.push((name.to_string(), scope, range.start(), *loop_range));
        }
    }

    /// Turn the ranges recorded by the AST pass into the `(name, range)` pairs
    /// that the later steps use. This looks up what each range assigns in
    /// `assignments`, instead of walking the range again.
    ///
    /// **Branching arguments.** R evaluates arguments lazily, so a call can
    /// evaluate one argument and skip others. In
    /// `ifelse(cond, w <- 1, w <- 2)` and `switch(x, a = w <- 1, b = w <- 2)`,
    /// the assignments are branches, not a sequence. But oak reads the
    /// arguments in order. So the second assignment hides the first one, and
    /// a later read of `w` only keeps the last branch alive.
    ///
    /// To work around this, when two or more arguments of one call assign the
    /// same name, we treat these assignments as alternatives. None of them is
    /// dead. We store the argument ranges, so this only exempts these
    /// assignments, not every binding of the name in the file. We detect this
    /// from the arguments themselves, not from a list of function names. So
    /// user-defined functions that branch are covered too.
    ///
    /// Assignments repeated inside one argument (`f({w <- 1; w <- 2})`) really
    /// do run in sequence, so jarl still reports them. This is why an argument
    /// counts at most once for each name.
    ///
    /// **Short-circuit operands.** In `cond || (x <- 2)`, the assignment may
    /// not run. We record every assignment inside the expression, for
    /// [`Self::precompute_short_circuit_defs`].
    fn resolve_assignment_groups(&mut self) {
        let assignments = std::mem::take(&mut self.assignments);
        for range in std::mem::take(&mut self.short_circuit_ranges) {
            self.short_circuit_defs.extend(
                assignments_in(&assignments, range)
                    .map(|(name, assigned)| (name.clone(), *assigned)),
            );
        }

        let branching_args = std::mem::take(&mut self.branching_args);
        for group in branching_args.chunk_by(|(a, _), (b, _)| a == b) {
            // For each name, the ranges of the arguments that assign it. The
            // names are borrowed from `assignments`, so looking up a name
            // doesn't allocate.
            let mut assigning_args: std::collections::HashMap<&str, Vec<TextRange>> =
                std::collections::HashMap::new();
            for (_, arg_range) in group {
                for (name, _) in assignments_in(&assignments, *arg_range) {
                    let ranges = assigning_args.entry(name.as_str()).or_default();
                    // We visit arguments in order. So if the range is the same
                    // as the last one, this argument assigns the name again.
                    if ranges.last() != Some(arg_range) {
                        ranges.push(*arg_range);
                    }
                }
            }
            for (name, ranges) in assigning_args {
                // If only one argument assigns the name, it's an ordinary
                // definition. They are only alternatives if two or more
                // arguments assign the name.
                if ranges.len() < 2 {
                    continue;
                }
                self.branching_defs
                    .extend(ranges.into_iter().map(|range| (name.to_string(), range)));
            }
        }
    }

    /// Keep alive the assignments that a call spreads over several arguments
    /// (see [`Self::resolve_assignment_groups`]). Only the definitions inside
    /// those arguments are exempt. A binding of the same name elsewhere in
    /// the file is still reported.
    fn precompute_branching_defs(&mut self) {
        let defs = std::mem::take(&mut self.branching_defs);
        for (name, range) in &defs {
            self.mark_definitions_in_range(name, *range);
        }
    }

    /// Mark every definition of `name` inside `range` as used, in any scope.
    /// So an assignment in a closure inside the range counts too.
    fn mark_definitions_in_range(&mut self, name: &str, range: TextRange) {
        let index = self.index;
        let mut marked: Vec<(ScopeId, DefinitionId)> = Vec::new();
        for scope in index.scope_ids() {
            let Some(symbol_id) = index.symbols(scope).id(name) else {
                continue;
            };
            marked.extend(
                index
                    .definitions(scope)
                    .iter()
                    .filter(|(_, def)| {
                        def.symbol() == symbol_id && range.contains_range(def.range())
                    })
                    .map(|(def_id, _)| (scope, def_id)),
            );
        }
        self.reaching_used.extend(marked);
    }

    /// Model a short-circuit operand that doesn't run.
    ///
    /// After `cond || (x <- 2)`, a read of `x` may still see the value that
    /// `x` had before. Oak reads the code in order, and resolves that read to
    /// the conditional definition only. So when some read reaches the
    /// conditional definition, we also mark the earlier definitions that the
    /// read may reach. These are exactly the definitions that a positional
    /// read at the assignment would mark.
    ///
    /// If nothing reads the conditional definition, it keeps nothing alive.
    /// So `if (cond && (y <- 1) > 2)` still reports `y`.
    ///
    /// This runs last, because the read that justifies it may be an
    /// interpolation, which [`Self::precompute_positional_uses`] resolves.
    fn precompute_short_circuit_defs(&mut self) {
        let defs = std::mem::take(&mut self.short_circuit_defs);
        for (name, range) in &defs {
            if self.short_circuit_def_is_used(name, *range) {
                self.mark_positional_use(name, range.start());
            }
        }
    }

    /// Return `true` if some use reaches the definition created by the
    /// assignment of `name` at `range`.
    fn short_circuit_def_is_used(&self, name: &str, range: TextRange) -> bool {
        let index = self.index;
        let (scope, _) = index.scope_at(range.start());
        let Some(symbol_id) = index.symbols(scope).id(name) else {
            return false;
        };
        index.definitions(scope).iter().any(|(def_id, def)| {
            def.symbol() == symbol_id
                && range.contains_range(def.range())
                && self.reaching_used.contains(&(scope, def_id))
        })
    }

    /// Resolve each positional read, such as an interpolation, to the
    /// definitions it uses, and add them to `reaching_used`. This does for
    /// positional reads what [`Self::precompute_reaching_uses`] does for
    /// oak's uses.
    ///
    /// It runs after the AST pass, so the NSE ranges it checks are complete.
    fn precompute_positional_uses(&mut self) {
        let uses = std::mem::take(&mut self.positional_uses);
        for (name, read_range) in &uses {
            self.mark_positional_use(name, read_range.start());
        }
    }

    /// Mark the definitions that a positional read of `name` at `pos` resolves
    /// to.
    ///
    /// Unlike a general "this name is used" flag, a positional read doesn't
    /// keep alive a later reassignment of the name in the same scope. We walk
    /// outward from the scope of the read, until we find a scope that defines
    /// `name` before the read:
    /// - In the scope of the read, we mark every definition that comes before
    ///   the read. Several can reach it through branches, for example an
    ///   `if`/`else` that assigns in both arms. A later reassignment is
    ///   excluded, so jarl still reports it. If no definition comes before the
    ///   read, R looks in the enclosing scope, so we keep walking.
    /// - In an enclosing scope, the read is a closure capture that runs later.
    ///   So the order in the file doesn't matter, and we keep every definition
    ///   of the name in that scope alive.
    fn mark_positional_use(&mut self, name: &str, pos: TextSize) {
        let (read_scope, _) = self.index.scope_at(pos);
        self.mark_lookup(name, read_scope, |def, captured| {
            let reaches = captured || def.range().start() < pos;
            (reaches, reaches)
        });
    }

    /// Walk outward from `scope`, like a normal name lookup, and mark the
    /// definitions of `name` that a read in `scope` uses.
    ///
    /// `classify` is called for each non-NSE definition of `name` in the
    /// scope being checked. Its second argument says whether that scope
    /// encloses the scope of the read. It returns two booleans:
    /// - whether the definition means that this scope defines `name`;
    /// - whether the read reaches the definition.
    ///
    /// These two can differ for a loop back edge. A definition before the read
    /// defines the name, because the first iteration reads it. But the next
    /// iteration doesn't read it again.
    ///
    /// The walk stops at the first scope that defines `name`, because that
    /// definition hides any outer definition of the same name. A scope that
    /// only mentions `name` without defining it doesn't stop the walk.
    fn mark_lookup(
        &mut self,
        name: &str,
        scope: ScopeId,
        classify: impl Fn(&Definition, bool) -> (bool, bool),
    ) {
        let index = self.index;
        for owner in index.ancestor_scope_ids(scope) {
            let Some(symbol_id) = index.symbols(owner).id(name) else {
                continue;
            };
            let captured = owner != scope;
            let mut binds = false;
            let mut reached: Vec<DefinitionId> = Vec::new();
            for (def_id, def) in index.definitions(owner).iter() {
                if def.symbol() != symbol_id || self.is_in_nse(def.range()) {
                    continue;
                }
                let (def_binds, def_reached) = classify(def, captured);
                binds |= def_binds;
                if def_reached {
                    reached.push(def_id);
                }
            }
            if !binds {
                continue;
            }
            self.reaching_used
                .extend(reached.into_iter().map(|def_id| (owner, def_id)));
            return;
        }
    }
}

// ── Helper functions (some are also used by jarl-core) ───────────────────

/// Return the assignments inside `range`.
///
/// `assignments` is in document order, because the AST pass adds them as it
/// walks the tree. So the matching assignments form one contiguous run, and we
/// can find its start with a binary search instead of scanning the whole list.
fn assignments_in(
    assignments: &[(String, TextRange)],
    range: TextRange,
) -> impl Iterator<Item = &(String, TextRange)> {
    let first = assignments.partition_point(|(_, assigned)| assigned.start() < range.start());
    assignments[first..]
        .iter()
        .take_while(move |(_, assigned)| assigned.start() < range.end())
        .filter(move |(_, assigned)| range.contains_range(*assigned))
}

/// Return the names that `index` reads without defining them first. These
/// reads use a binding from outside the indexed code.
///
/// "Free" means "not always defined before the read", not "never defined". If
/// the code defines a name only in some cases (`if (cond) x <- 2; x`), the
/// read uses the outer binding when the branch doesn't run. So it counts as
/// free, even though the conditional definition reaches the read.
fn free_uses(index: &SemanticIndex) -> impl Iterator<Item = String> {
    let mut names = Vec::new();
    for scope in index.scope_ids() {
        let symbols = index.symbols(scope);
        for (use_id, use_site) in index.uses(scope).iter() {
            if !index.use_is_bound(scope, use_id) {
                names.push(symbols.symbol(use_site.symbol()).name().to_string());
            }
        }
    }
    names.into_iter()
}

fn in_any_range(target: TextRange, ranges: &[TextRange]) -> bool {
    ranges.iter().any(|r| r.contains_range(target))
}

/// Return the code between each outermost pair of `open` and `close`
/// delimiters, as glue would interpolate it.
///
/// - Doubled delimiters (`{{` and `}}` by default) are glue's escapes for
///   literal characters, so we skip them.
/// - We track nested delimiters, so `{f({x})}` returns the whole `f({x})`.
/// - If `open` and `close` are the same (for example both `|`), we can't tell
///   them apart, so nesting is impossible. The first delimiter after an
///   opening one always closes it.
fn scan_interpolation_segments<'t>(text: &'t str, open: &str, close: &str) -> Vec<&'t str> {
    let mut segments = Vec::new();
    if open.is_empty() || close.is_empty() {
        return segments;
    }
    let escaped_open = format!("{open}{open}");
    let escaped_close = format!("{close}{close}");
    let mut i = 0;
    while i < text.len() {
        let slice = &text[i..];
        // Doubled delimiters are glue's escapes for literal characters.
        if slice.starts_with(&escaped_open) {
            i += escaped_open.len();
            continue;
        }
        if slice.starts_with(&escaped_close) {
            i += escaped_close.len();
            continue;
        }
        if slice.starts_with(open) {
            let start = i + open.len();
            let mut depth = 1usize;
            let mut end = start;
            while end < text.len() && depth > 0 {
                let rest = &text[end..];
                // When `open == close`, a delimiter can only close the current
                // segment. If we treated it as a nested opening delimiter, the
                // count would never get back to zero.
                if open != close && rest.starts_with(open) {
                    depth += 1;
                    end += open.len();
                } else if rest.starts_with(close) {
                    depth -= 1;
                    if depth > 0 {
                        end += close.len();
                    }
                } else {
                    end += next_char_len(text, end);
                }
            }
            if depth == 0 && end > start {
                segments.push(&text[start..end]);
            }
            // Skip the closing delimiter. `end` points to its start.
            i = end + close.len();
        } else {
            i += next_char_len(text, i);
        }
    }
    segments
}

/// Return the length in bytes of the UTF-8 character that starts at `i`. `i`
/// must be on a character boundary. We use this to move forward without
/// splitting a multi-byte character.
fn next_char_len(text: &str, i: usize) -> usize {
    text[i..].chars().next().map_or(1, |c| c.len_utf8())
}

/// Return the contents, without quotes, of the string passed to the argument
/// `name`, as in `.open = "<"`. Return `None` if the argument is missing or is
/// not a string literal.
///
/// We match the argument by name only, without oak's `bind_arguments`. The
/// glue delimiters come after `...` in glue's signature. Oak's list of formals
/// stops at `...`, because R matches all later arguments by name only.
fn named_string_arg(args: &[RArgument], name: &str) -> Option<String> {
    let value = args
        .iter()
        .find(|arg| argument_name_is(arg, name))?
        .value()?;
    let node = value.syntax();
    if node.kind() != RSyntaxKind::R_STRING_VALUE {
        return None;
    }
    string_literal_value(node)
}

/// Return the opening and closing delimiters of a glue call. These are the
/// values of `.open` and `.close`, or `{` and `}` by default.
fn glue_delimiters(args: &[RArgument]) -> (String, String) {
    (
        named_string_arg(args, ".open").unwrap_or_else(|| "{".to_string()),
        named_string_arg(args, ".close").unwrap_or_else(|| "}".to_string()),
    )
}

/// Packages with functions that interpolate `{...}` in their string arguments.
/// Keep this list in sync with [`glue_interpolation_package`] and
/// [`is_cli_markup_function`], which decide which package applies.
const INTERPOLATION_PACKAGES: &[&str] = &["glue", "stringr", "cli"];

/// The interpolation dialect a string literal is written in.
#[derive(Clone, Copy)]
enum InterpolationFlavor {
    /// glue's plain `{...}` interpolation.
    Glue,
    /// glue interpolation plus cli's inline markup spans (`{.field {x}}`).
    CliMarkup,
}

/// Return the interpolation style that applies to `node`, and the package
/// that provides it. Return `None` if no enclosing call interpolates its
/// arguments: a string is only code when it is passed to a glue, stringr or
/// cli function.
///
/// This checks all enclosing calls, not only the closest one. So a message
/// string inside a `c(...)` vector of bullets still counts.
fn interpolation_flavor(node: &RSyntaxNode) -> Option<(InterpolationFlavor, &'static str)> {
    node.ancestors()
        .filter_map(|ancestor| ancestor.cast::<RCall>())
        .find_map(|call| call_interpolation(&call_name(&call)?))
}

/// Return the interpolation style of the function `name`, and the package
/// that provides it. Return `None` if the function doesn't interpolate its
/// arguments.
fn call_interpolation(name: &str) -> Option<(InterpolationFlavor, &'static str)> {
    if is_cli_markup_function(name) {
        return Some((InterpolationFlavor::CliMarkup, "cli"));
    }
    glue_interpolation_package(name).map(|package| (InterpolationFlavor::Glue, package))
}

/// Return the package that provides `name`, if `name` interpolates its string
/// arguments the way glue does. Return `None` otherwise.
///
/// This covers glue and stringr, but not their helpers that don't interpolate
/// (`as_glue`, `glue_collapse`, `str_c`, …). `str_interp()` uses `${...}`
/// instead of `{...}`, but scanning for `{` and `}` still finds its
/// expressions. [`call_name`] turns namespaced calls such as `glue::glue` into
/// the bare name.
fn glue_interpolation_package(name: &str) -> Option<&'static str> {
    match name {
        "glue" | "glue_data" | "glue_col" | "glue_data_col" | "glue_safe" | "glue_data_safe"
        | "glue_sql" | "glue_data_sql" => Some("glue"),
        "str_glue" | "str_glue_data" | "str_interp" => Some("stringr"),
        _ => None,
    }
}

/// Return `true` for cli functions that interpolate their text arguments with
/// inline markup. Functions that don't interpolate (`cli_verbatim`,
/// `cli_code`, `cli_bullets_raw`) are not included. [`call_name`] turns
/// namespaced calls such as `cli::cli_abort` into the bare name.
fn is_cli_markup_function(name: &str) -> bool {
    matches!(
        name,
        "cli_abort"
            | "cli_warn"
            | "cli_inform"
            | "cli_alert"
            | "cli_alert_success"
            | "cli_alert_info"
            | "cli_alert_warning"
            | "cli_alert_danger"
            | "cli_text"
            | "cli_h1"
            | "cli_h2"
            | "cli_h3"
            | "cli_li"
            | "cli_ul"
            | "cli_ol"
            | "cli_dl"
            | "cli_bullets"
            | "cli_par"
            | "cli_progress_message"
            | "cli_progress_step"
            | "format_inline"
            | "format_error"
            | "format_warning"
            | "format_message"
    )
}

/// If `segment` is a cli inline markup span (`.class content`), return its
/// `content`, which is also interpolated. The `.class` and any literal text
/// are styling, not R code. Return `None` for plain interpolation segments,
/// such as `x`, `mean(x)`, or `.x` without a space after it.
fn cli_markup_content(segment: &str) -> Option<&str> {
    let rest = segment.strip_prefix('.')?;
    let class_len = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if class_len == 0 {
        return None;
    }
    // A markup span has whitespace between the class and its content.
    let after_class = rest[class_len..].strip_prefix(|c: char| c.is_whitespace())?;
    Some(after_class.trim_start())
}

/// Return the name of the called function, for a bare call (`f()`) or a
/// namespaced call (`pkg::f()`). Any backticks around the name are removed.
/// Return `None` if the function is computed.
///
/// jarl-core has its own `get_function_name` that does the same thing. They
/// can't share one function, because jarl-core depends on this crate, not the
/// other way round.
fn call_name(call: &RCall) -> Option<String> {
    match call.function().ok()? {
        AnyRExpression::RIdentifier(ident) => Some(ident.name_text()),
        AnyRExpression::RNamespaceExpression(ns) => ns.right().ok()?.identifier_text(),
        _ => None,
    }
}

/// Return the call's arguments, in order, as plain syntax nodes. Only the
/// callers that need the names and values extract them. This matters because
/// this function runs for every call in the file.
fn call_args(call: &RCall) -> Vec<RArgument> {
    let Ok(arguments) = call.arguments() else {
        return Vec::new();
    };
    arguments.items().iter().flatten().collect()
}

/// Return `true` if `arg` is written as `name = value`.
fn argument_name_is(arg: &RArgument, name: &str) -> bool {
    arg.name_clause()
        .and_then(|clause| clause.name().ok())
        .is_some_and(|arg_name| match arg_name {
            AnyRArgumentName::RIdentifier(ident) => ident.name_text() == name,
            _ => false,
        })
}

fn string_literal_value(node: &RSyntaxNode) -> Option<String> {
    node.clone()
        .cast::<RStringValue>()?
        .inner_string_text()
        .ok()
        .map(|t| t.text().to_string())
}

/// Return the expression that gives `def` its value:
/// - for an assignment, the assigned value;
/// - for a parameter, its default.
///
/// Return `None` for other definitions, such as `for` variables, and for
/// parameters without a default.
fn definition_value(def: &Definition, root: &RSyntaxNode) -> Option<RSyntaxNode> {
    let value = match def.kind() {
        DefinitionKind::Assignment(ptr) | DefinitionKind::SuperAssignment(ptr) => {
            let bin = ptr.to_node(root);
            let op = bin.operator().ok()?;
            if matches!(op.text_trimmed(), "->" | "->>") {
                bin.left().ok()?
            } else {
                bin.right().ok()?
            }
        }
        DefinitionKind::Parameter(ptr) => ptr.to_node(root).default()?.value().ok()?,
        DefinitionKind::Assign { value, .. } => value.as_ref()?.to_node(root),
        DefinitionKind::ForVariable(_) | DefinitionKind::Import { .. } => return None,
    };
    Some(value.into_syntax())
}

/// Return `true` if the value of this assignment is a function definition.
///
/// For chained assignments (`x <- y <- function() {}`), this follows the chain
/// to the innermost value. So every name in the chain counts as a function.
pub fn assignment_rhs_is_function_def(bin: &RBinaryExpression) -> bool {
    for child in bin.syntax().children() {
        match child.kind() {
            RSyntaxKind::R_FUNCTION_DEFINITION => return true,
            // The value is itself an assignment, as in
            // `x <- y <- function() {}`. Follow the chain to its value.
            RSyntaxKind::R_BINARY_EXPRESSION => {
                if let Some(inner) = child.cast::<RBinaryExpression>()
                    && assignment_lhs_name(inner.syntax()).is_some()
                    && assignment_rhs_is_function_def(&inner)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Return `true` if the target of this assignment is not a plain identifier,
/// for example `names(x)`, `x[1]` or `x$a`. The target is the left side of
/// `<-` and the right side of `->`.
pub fn assignment_lhs_is_complex(bin: &RBinaryExpression) -> bool {
    let Ok(op) = bin.operator() else {
        return false;
    };
    let lhs = if op.text_trimmed() == "->" || op.text_trimmed() == "->>" {
        bin.right().ok().map(|n| n.syntax().clone())
    } else {
        bin.left().ok().map(|n| n.syntax().clone())
    };
    match lhs {
        Some(node) => !matches!(node.kind(), RSyntaxKind::R_IDENTIFIER),
        None => false,
    }
}

/// Return the range of the name that `def` defines. Rules report the
/// definition at this range.
///
/// For an assignment, this is the target, if it is a plain identifier. Return
/// `None` for imports, and for assignments to anything other than a plain
/// identifier.
pub fn lhs_range_for_definition(def: &Definition, root: &RSyntaxNode) -> Option<TextRange> {
    let bin = match def.kind() {
        DefinitionKind::Assignment(ptr) | DefinitionKind::SuperAssignment(ptr) => ptr.to_node(root),
        DefinitionKind::Parameter(_) | DefinitionKind::ForVariable(_) => {
            return Some(def.range());
        }
        DefinitionKind::Import { .. } => return None,
        // A binding created by a call (`assign("x", …)`) or an operator
        // (`x %<>% f()`). Report it at the name expression.
        DefinitionKind::Assign { name, .. } => {
            return Some(name.to_node(root).syntax().text_trimmed_range());
        }
    };
    let op = bin.operator().ok()?;
    let lhs = if op.text_trimmed() == "->" || op.text_trimmed() == "->>" {
        bin.right().ok()?
    } else {
        bin.left().ok()?
    };
    let lhs_node = lhs.syntax();
    if lhs_node.kind() == RSyntaxKind::R_IDENTIFIER {
        Some(lhs_node.text_trimmed_range())
    } else {
        None
    }
}

/// Return the name assigned by `x <- …`, `x = …`, `… -> x`, `x <<- …` or
/// `… ->> x`. Return `None` for any other binary expression, or if the target
/// is not a plain identifier.
pub fn assignment_lhs_name(node: &RSyntaxNode) -> Option<String> {
    let bin = node.clone().cast::<RBinaryExpression>()?;
    let op = bin.operator().ok()?;
    let op_text = op.text_trimmed();
    let lhs = match op_text {
        "<-" | "<<-" | "=" => bin.left().ok()?,
        "->" | "->>" => bin.right().ok()?,
        _ => return None,
    };
    let node = lhs.syntax();
    if node.kind() == RSyntaxKind::R_IDENTIFIER {
        let ident = node.clone().cast::<air_r_syntax::RIdentifier>()?;
        Some(ident.name_text())
    } else {
        None
    }
}

/// Find the file that `source(path)` refers to, from the file being analyzed
/// (`current_file`).
///
/// An absolute `path` is used as it is. A relative `path` is tried from
/// several directories, closest first:
/// 1. the directory of the analyzed file, because helpers usually sit next to
///    the script;
/// 2. each parent directory, up to the current directory.
///
/// R itself resolves `source()` from `getwd()`. The directory that a script
/// runs from is usually somewhere between the file and the directory where
/// jarl was started. Trying every level finds files in layouts like
/// `jarl check foo`, where `foo/sub/a.R` sources a file in `foo/`. Oak's salsa
/// resolver starts from the workspace root for the same reason.
///
/// Lint paths are relative to the current directory, so walking their
/// parents up to `""` covers exactly these directories. The `path` itself has
/// no limit: a `../` in it can go above the current directory, as it would
/// when R runs the script.
fn resolve_sourced_path(current_file: &std::path::Path, path: &str) -> Option<std::path::PathBuf> {
    let candidate = std::path::Path::new(path);
    if candidate.is_absolute() {
        return Some(candidate.to_path_buf());
    }
    let file_dir = current_file.parent().unwrap_or(std::path::Path::new(""));
    let fallback = file_dir.join(candidate);

    if current_file.is_absolute() {
        // The parents of an absolute path don't stop at the current
        // directory: they go up to the filesystem root. So we only try the
        // file's directory, then the current directory.
        if fallback.is_file() {
            return Some(fallback);
        }
        if candidate.is_file() {
            return Some(candidate.to_path_buf());
        }
        return Some(fallback);
    }

    let mut dir = file_dir;
    loop {
        let resolved = dir.join(candidate);
        if resolved.is_file() {
            return Some(resolved);
        }
        if dir.as_os_str().is_empty() {
            // No directory between the file and the current directory has the
            // target. Return the path next to the file, so that all callers
            // fail in the same way when they read it.
            return Some(fallback);
        }
        dir = dir.parent().unwrap_or(std::path::Path::new(""));
    }
}

/// Packages whose effects jarl resolves even if the file doesn't attach them
/// with `library()`. Earlier packages hide later ones, so base comes last.
///
/// Effects drive oak's NSE model. For example, `quote()` drops its argument
/// from the index, `local()` opens a scope, and `x %<>% f()` defines `x`. jarl
/// doesn't require these packages to be attached, on purpose. For example, it
/// handles `test_that()` without `library(testthat)`.
///
/// S7 is left out on purpose. Resolving its `:=` operator would turn
/// data.table's column assignment (`DT[, x := y]`) into a variable definition.
/// S7 users still get its effects when they call `library(S7)`.
const DEFAULT_EFFECT_PACKAGES: &[&str] = &["magrittr", "rlang", "testthat", "shiny", "base"];

/// The `ImportsResolver` that jarl passes to oak's index builder. It handles
/// `source("path")` calls and resolves effects.
///
/// For a `source()` call, the resolver parses the target file. It builds the
/// target's `SemanticIndex` with another `JarlImportsResolver`, so chains of
/// `source()` calls resolve too. It returns the target's top-level
/// definitions in `SourceResolution.names`, including the ones the target
/// gets from its own `source()` calls. Oak then adds `DefinitionKind::Import`
/// entries at the `source()` call in the calling file's index.
///
/// This covers the names that a sourced file defines. The other side, the
/// names that a sourced file reads from the calling file, is handled by
/// [`SemanticInfo::import_uses_from_sourced_file`]. This is because
/// [`oak_semantic::SourceResolution`] only carries defined names.
pub struct JarlImportsResolver {
    current_file: std::path::PathBuf,
    /// Files already resolved along this `source()` chain, as absolute paths,
    /// including the analyzed file.
    ///
    /// The whole chain shares this set, so cyclic `source()` graphs end. Each
    /// file is resolved at most once per chain, and a repeated file adds no
    /// names. oak_db's cycle recovery on `File::exports` works the same way.
    visited: std::rc::Rc<std::cell::RefCell<HashSet<std::path::PathBuf>>>,
    /// Cache of the target indices already built during this run. We check it
    /// after the chain's cycle check. So it only avoids building an index
    /// twice, and never changes what a chain resolves.
    cache: SourceIndexCache,
}

impl JarlImportsResolver {
    pub fn new(current_file: impl Into<std::path::PathBuf>) -> Self {
        Self::with_cache(current_file, SourceIndexCache::new())
    }

    /// Create a resolver that shares `cache` with the rest of the run, so a
    /// helper sourced by many files is parsed and indexed only once.
    pub fn with_cache(
        current_file: impl Into<std::path::PathBuf>,
        cache: SourceIndexCache,
    ) -> Self {
        let current_file = current_file.into();
        let mut visited = HashSet::new();
        visited.insert(absolutize_path(&current_file));
        Self {
            current_file,
            visited: std::rc::Rc::new(std::cell::RefCell::new(visited)),
            cache,
        }
    }
}

impl oak_semantic::ImportsResolver for JarlImportsResolver {
    fn resolve_effects(
        &mut self,
        name: &str,
        attached: &[String],
    ) -> Option<oak_semantic::FunctionHandlers> {
        // `attached` lists packages in the order the file attaches them. A
        // later package hides an earlier one, and all of them hide the
        // default packages. So we check them from last to first, then the
        // defaults.
        attached
            .iter()
            .rev()
            .map(String::as_str)
            .chain(DEFAULT_EFFECT_PACKAGES.iter().copied())
            .find_map(|pkg| oak_semantic::effects::lookup(pkg, name))
            .copied()
    }

    fn resolve_source(&mut self, path: &str) -> Option<oak_semantic::SourceResolution> {
        let target = resolve_sourced_path(&self.current_file, path)?;
        let target_key = absolutize_path(&target);
        if !self.visited.borrow_mut().insert(target_key.clone()) {
            return None;
        }
        // Build the URL from the absolute path, so that other code (such as
        // the cross-file pre-pass) can turn it back into a file path. If
        // `Url::from_file_path` fails, build a `file:///` URL by hand, so that
        // unusual paths are still indexed.
        let url = url::Url::from_file_path(&target_key)
            .ok()
            .or_else(|| url::Url::parse(&format!("file:///{}", target_key.display())).ok())?;
        // Give the new resolver the chain's `visited` set. The target's own
        // `source()` calls add Import entries to its index, so its exports
        // below include the names it gets from deeper files.
        let sub_index = source_target_index(&self.cache, &target_key, &target, |path| {
            JarlImportsResolver {
                current_file: path.to_path_buf(),
                visited: std::rc::Rc::clone(&self.visited),
                cache: self.cache.clone(),
            }
        })?;
        let names: Vec<String> = sub_index.exports().keys().map(|s| s.to_string()).collect();
        // `library()` in a sourced file attaches the package to the global
        // search path, so the sourcing file sees the package too. Oak turns
        // these packages into `Attach` calls at the `source()` call. This
        // adds them to the caller's `attached_packages()`, and to the
        // `attached` list that `resolve_effects` checks.
        //
        // Only the packages that the target attaches when it loads count.
        // These already include the ones from its own `source()` calls.
        let packages: Vec<String> = sub_index
            .attached_packages()
            .into_iter()
            .map(str::to_string)
            .collect();
        Some(oak_semantic::SourceResolution { url, names, packages })
    }
}

/// Make `path` absolute from the current directory, without touching the
/// filesystem. This gives each `source()` target one key, however its path is
/// written, so that cycle detection and URLs agree.
///
/// `std::path::absolute` removes `.` but keeps `..`. So `sub/../a.R` and
/// `a.R` would get different keys. A file that sources itself through a path
/// with `..` would then get past the cycle check, with a new key at each
/// level of the chain. Removing `..` here gives both paths the same key.
///
/// We remove `..` from the text of the path, and don't use `canonicalize`.
/// The key is also the `file://` URL that the cross-file pass turns back into
/// a lint path. So it must stay the path as written, without resolving
/// symlinks. It must also work for files that don't exist.
///
/// The downside: when `..` follows a symlinked directory, the result is not
/// the path the OS would use. jarl still reads the file through the original
/// path, so this only affects the key.
fn absolutize_path(path: &std::path::Path) -> std::path::PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_parent_dirs(&absolute)
}

/// Remove `.` and `..` from `path` by editing its text, without checking the
/// filesystem.
///
/// When a `..` has no directory before it to remove:
/// - in a relative path, it is kept, because the path goes above its starting
///   directory;
/// - after the filesystem root, it is dropped, because `/..` is `/`.
fn normalize_parent_dirs(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;

    let mut normalized = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                } else if !normalized.has_root() {
                    normalized.push(component);
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}
