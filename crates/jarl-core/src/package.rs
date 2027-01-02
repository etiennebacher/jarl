use biome_rowan::TextRange;
use oak_semantic::semantic_index::{ScopeId, SemanticIndex};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::checker::DEFAULT_PACKAGES;
use crate::config::Config;
use crate::description::Description;
use crate::fs::has_r_extension;
pub use crate::lints::base::duplicated_function_definition::duplicated_function_definition::is_in_r_package;
use crate::lints::base::duplicated_function_definition::duplicated_function_definition::{
    compute_duplicates_from_shared, scan_top_level_assignments,
};
use crate::lints::base::unused_argument::signature::functions_used_as_values;
use crate::lints::base::unused_function::unused_function::{
    collect_files, compute_unused_from_shared, function_reads, has_cpp_extension, local_reads,
};
use crate::namespace::Namespace;
use crate::rule_set::Rule;
use crate::utils::scan_symbols;
use air_r_parser::RParserOptions;

/// Scope of a file within an R package, determining how its definitions
/// are checked for unused functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileScope {
    /// R/ — definitions checked against all files; export check applies.
    R,
    /// tests/ — definitions checked only within tests/.
    Tests,
    /// inst/tinytest/ or inst/tests/ — definitions checked only within this scope.
    Inst,
    /// src/ — C/C++ files; no definition checking.
    Src,
}

/// Pre-computed package metadata from DESCRIPTION + NAMESPACE.
/// One instance per package root.
#[derive(Clone, Debug, Default)]
pub struct PackageContext {
    /// The package's name, from the `Package` field of DESCRIPTION.
    pub name: Option<String>,
    /// Parsed NAMESPACE, `None` when the package has no NAMESPACE file.
    pub namespace: Option<Namespace>,
    pub loaded_packages: Vec<String>,
    /// The R version this package guarantees, from `Depends: R (>= x.y.z)`.
    /// Resolved per package rather than per run: a tree can hold several
    /// packages with different floors, and each one's files must be checked
    /// against its own. `None` when DESCRIPTION states no usable version.
    pub minimum_r_version: Option<(u32, u32, u32)>,
}

/// Per-file package classification, computed upfront by
/// `summarize_package_info()`.
#[derive(Clone, Debug)]
pub enum FilePackageInfo {
    InPackage {
        package_root: PathBuf,
        scope: FileScope,
    },
    /// A file that isn't part of a package's loadable sources, so its
    /// `library()` calls are scanned from the file itself rather than taken
    /// from DESCRIPTION. It may still exist inside a package (e.g. data-raw) so
    /// we still need to check the R version.
    Script { package_root: Option<PathBuf> },
}

/// Shared per-file data collected during the single parallel scan.
pub(crate) struct SharedFileData {
    pub root_key: String,
    pub rel_path: PathBuf,
    /// Absolute path to the package root (directory containing DESCRIPTION).
    pub package_root: PathBuf,
    pub assignments: Vec<(String, TextRange, u32, u32)>,
    /// Word counts from the raw text. Empty for an R/ file that has
    /// `function_reads`.
    pub symbol_counts: HashMap<String, usize>,
    /// For an R/ file that parses, the names it reads according to its syntax
    /// tree (see [`crate::lints::base::unused_function::unused_function::function_reads`]).
    pub function_reads: Option<HashSet<String>>,
    /// For an R/ file that parses, the names it uses as values (see
    /// [`functions_used_as_values`]).
    pub value_uses: HashSet<String>,
    pub scope: FileScope,
}

/// Pre-computed cross-file analysis results for an R package.
///
/// Separated from `Config` so that user settings and analysis results
/// live in different structs (following Ruff's pattern).
#[derive(Clone, Debug, Default)]
pub struct PackageAnalysis {
    /// Per-file duplicate top-level assignment data.
    /// Keyed by relativized file path. Value is a list of `(name, lhs_range,
    /// help)` triples where `help` points to the first definition.
    pub duplicate_assignments: HashMap<PathBuf, Vec<(String, TextRange, String)>>,
    /// Per-file unused internal function data.
    /// Keyed by relativized file path. Value is a list of `(name, lhs_range,
    /// help)` triples for functions that are defined but never called and not
    /// exported.
    pub unused_functions: HashMap<PathBuf, Vec<(String, TextRange, String)>>,
    /// Names exported by each package's NAMESPACE, with `exportPattern()`
    /// expanded against all top-level definitions in that package.
    pub namespace_exports: HashMap<PathBuf, HashSet<String>>,
    /// Names that the R/ files of a package use as values, such as `f` in
    /// `lapply(x, f)`. Keyed by the relativized path of each R/ file. All the
    /// R/ files of a package share the same set. Empty unless
    /// `unused_argument` runs.
    pub value_uses: HashMap<PathBuf, Arc<HashSet<String>>>,
    /// Per-file set of top-level object names that are read from *another*
    /// file. Keyed by relativized file path. All of a package's R files share
    /// one namespace, so a top-level binding defined in one file and used in
    /// another is not unused; the same holds for a binding in a script that
    /// another file `source()`s and then reads. `unused_object` consults this
    /// to avoid flagging such cross-file-used objects. Computed in
    /// [`crate::db::AnalysisDb::cross_file_used_objects`].
    pub cross_file_used: HashMap<PathBuf, HashSet<String>>,
    /// Per-file semantic index built during the cross-file pass, keyed by
    /// relativized path. The parallel lint pass reuses these instead of
    /// rebuilding each file's index. Empty unless `unused_object` runs.
    pub file_indices: HashMap<PathBuf, Arc<SemanticIndex>>,
    /// Memo of `source()` target indices populated during the cross-file
    /// pass and shared with the lint pass (lint-only mode; fix mode uses a
    /// fresh cache since it rewrites files between iterations).
    pub source_index_cache: jarl_semantic::SourceIndexCache,
}

/// The entries of [`PackageAnalysis`] for a single file. Bundled so the
/// document-level checks take one argument instead of one per cross-file map.
#[derive(Clone, Debug, Default)]
pub struct PackageFileAnalysis {
    pub duplicate_assignments: Vec<(String, TextRange, String)>,
    pub unused_functions: Vec<(String, TextRange, String)>,
    /// Top-level names read from outside the code being linted. For an R file
    /// that is [`PackageAnalysis::cross_file_used`]; for an Rmd/Qmd document,
    /// where only the R chunks are linted, it is instead the names read by the
    /// rest of the document (see [`crate::check`]). Both are the same question
    /// for `unused_object`: is this top-level binding read somewhere the file's
    /// own analysis can't see?
    pub cross_file_used: HashSet<String>,
    /// See [`PackageAnalysis::value_uses`].
    pub value_uses: Arc<HashSet<String>>,
}

impl PackageFileAnalysis {
    /// Pull the entries for `file` out of the package-wide analysis.
    pub fn for_file(pkg: &PackageAnalysis, file: &Path) -> Self {
        Self {
            duplicate_assignments: pkg
                .duplicate_assignments
                .get(file)
                .cloned()
                .unwrap_or_default(),
            unused_functions: pkg.unused_functions.get(file).cloned().unwrap_or_default(),
            cross_file_used: pkg.cross_file_used.get(file).cloned().unwrap_or_default(),
            value_uses: pkg.value_uses.get(file).cloned().unwrap_or_default(),
        }
    }
}

/// Classify every file and pre-compute per-package metadata in one pass.
///
/// For each R-package file the function identifies its package root and scope.
/// For each unique package root it reads DESCRIPTION and NAMESPACE once,
/// building a [`PackageContext`] that downstream code can use without
/// touching the filesystem again.
pub fn summarize_package_info(
    paths: &[PathBuf],
) -> (
    HashMap<PathBuf, PackageContext>,
    HashMap<PathBuf, FilePackageInfo>,
) {
    // Cache is_in_r_package per unique parent directory.
    let r_dirs: HashSet<PathBuf> = paths
        .iter()
        .filter(|p| has_r_extension(p))
        .filter_map(|p| p.parent().map(|d| d.to_path_buf()))
        .collect();

    let dir_is_package: HashMap<PathBuf, bool> = r_dirs
        .into_iter()
        .map(|dir| {
            let in_pkg = dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "R")
                && dir.parent().is_some_and(|p| p.join("DESCRIPTION").exists());
            (dir, in_pkg)
        })
        .collect();

    let mut file_info: HashMap<PathBuf, FilePackageInfo> = HashMap::new();
    let mut package_roots: HashSet<PathBuf> = HashSet::new();

    // Insert file info under both the original path and its relativized form,
    // since downstream code may look up by either.
    let mut insert_info = |path: &PathBuf, info: FilePackageInfo| {
        let rel = PathBuf::from(air_fs::relativize_path(path));
        file_info.insert(path.clone(), info.clone());
        if rel != *path {
            file_info.insert(rel, info);
        }
    };

    for path in paths {
        if !has_r_extension(path) {
            // An Rmd/Qmd document is never package code (see `get_checks_rmd`),
            // so no package root governs it.
            insert_info(path, FilePackageInfo::Script { package_root: None });
            continue;
        }

        // Check if this file is in an R/ directory inside a package.
        let in_pkg = path
            .parent()
            .and_then(|d| dir_is_package.get(d))
            .copied()
            .unwrap_or(false);

        if in_pkg && let Some(pkg_root) = path.parent().and_then(|r| r.parent()) {
            let pkg_root = pkg_root.to_path_buf();
            package_roots.insert(pkg_root.clone());
            insert_info(
                path,
                FilePackageInfo::InPackage { package_root: pkg_root, scope: FileScope::R },
            );
            continue;
        }

        // Not in R/ — check if the file is under a recognized package
        // subdirectory (tests/, inst/tinytest, inst/tests, src/).
        // Files in other directories (data-raw/, vignettes/, etc.) are
        // treated as scripts so that their `library()` calls are scanned.
        if let Some(pkg_root) = find_package_root(path) {
            let scope = file_scope_from_path(path);
            if is_known_package_scope(path, &pkg_root) {
                package_roots.insert(pkg_root.clone());
                insert_info(
                    path,
                    FilePackageInfo::InPackage { package_root: pkg_root, scope },
                );
            } else {
                // Not a loadable source, but still inside the package, so its
                // DESCRIPTION is what bounds the R version it may use.
                package_roots.insert(pkg_root.clone());
                insert_info(
                    path,
                    FilePackageInfo::Script { package_root: Some(pkg_root) },
                );
            }
        } else {
            insert_info(path, FilePackageInfo::Script { package_root: None });
        }
    }

    // Build a PackageContext for each unique package root.
    let mut contexts: HashMap<PathBuf, PackageContext> = HashMap::new();
    for root in &package_roots {
        let mut packages: Vec<String> = DEFAULT_PACKAGES.iter().map(|s| s.to_string()).collect();
        let mut namespace = None;
        let mut minimum_r_version = None;
        let mut name = None;

        // Only `Depends`. Those packages are attached to the search path when
        // the package is attached, so bare names from them really do resolve.
        // `Imports` does not attach anything: code in `R/` reaches an imported
        // package only through `::` or a NAMESPACE `import()`/`importFrom()`
        // directive, both of which are picked up below.
        let desc_path = root.join("DESCRIPTION");
        if let Ok(desc) = std::fs::read_to_string(&desc_path) {
            packages.extend(Description::get_package_deps(&desc, &["Depends"]));
            name = Description::get_package_name(&desc);
            // Same string, so the version costs no extra read or walk.
            minimum_r_version = Description::get_depend_r_version(&desc)
                .ok()
                .and_then(|versions| versions.first().cloned())
                .and_then(|version| crate::config::parse_r_version(version).ok());
        }

        let ns_path = root.join("NAMESPACE");
        if let Ok(ns) = std::fs::read_to_string(&ns_path) {
            let parsed = Namespace::parse(&ns);
            for pkg in &parsed.blanket_imports {
                if !packages.contains(pkg) {
                    packages.push(pkg.clone());
                }
            }
            namespace = Some(parsed);
        }

        contexts.insert(
            root.clone(),
            PackageContext {
                name,
                namespace,
                loaded_packages: packages,
                minimum_r_version,
            },
        );
    }

    (contexts, file_info)
}

/// Compute all package-level analysis for the given paths.
///
/// Performs a single parallel scan over all R-package files, reading each file
/// once and calling `scan_top_level_assignments` once (plus `scan_symbols` for
/// the unused-function rule on files without a syntax tree). The results are
/// then dispatched to
/// the duplicate and unused-function checkers.
pub fn make_package_analysis(
    paths: &[PathBuf],
    config: &Config,
    namespaces: &HashMap<PathBuf, Namespace>,
) -> PackageAnalysis {
    let rules = &config.rules_to_apply;
    let check_duplicates = rules.contains(&Rule::DuplicatedFunctionDefinition);
    let check_unused = rules.contains(&Rule::UnusedFunction);
    let check_unused_object = rules.contains(&Rule::UnusedObject);
    let check_unused_argument = rules.contains(&Rule::UnusedArgument);

    if !check_duplicates && !check_unused && !check_unused_object && !check_unused_argument {
        return PackageAnalysis::default();
    }

    // File discovery comes from oak's scan of each package root rather than a
    // second filesystem walk here. The scan already enumerated every `R/` file
    // (gitignore-aware, applying R's flat-`R/` load rule) and the package's
    // other R sources. Diagnostics are only emitted for files in `config.paths`,
    // so `R/` files outside the lint set still feed cross-file analysis without
    // producing warnings. `src/` C/C++ files aren't R, so oak doesn't see them;
    // we walk those directly for the unused-function check.
    let db = crate::db::AnalysisDb::build(paths, &config.project_roots);
    let mut all_files: Vec<(PathBuf, FileScope)> = Vec::new();
    for package in db.packages() {
        for r_file in package.r_files {
            all_files.push((r_file, FileScope::R));
        }
        if check_unused {
            for script in package.scripts {
                if let Some(scope) = package_test_scope(&package.root, &script) {
                    all_files.push((script, scope));
                }
            }
            let src_dir = package.root.join("src");
            if src_dir.is_dir() {
                for file in collect_files(&src_dir, has_cpp_extension) {
                    all_files.push((file, FileScope::Src));
                }
            }
        }
    }

    // Reuse the database scanned above: find top-level objects read from
    // another file, and keep the per-file indices for the lint pass to reuse.
    // Loose scripts have no package root for the db to scan, so the lint set
    // itself is their file universe: hand them over directly and they resolve
    // against each other through `source()` edges.
    let cross_file = if check_unused_object {
        db.cross_file_used_objects(&loose_script_paths(paths))
    } else {
        crate::db::CrossFileAnalysis::default()
    };

    // Single parallel scan: read each file once. All R files get
    // scan_top_level_assignments; Src files only get scan_symbols.
    let shared_data: Vec<SharedFileData> = all_files
        .par_iter()
        .filter_map(|(path, scope)| {
            let content = std::fs::read_to_string(path).ok()?;
            let rel_path = PathBuf::from(air_fs::relativize_path(path));
            // Reuse the cross-file pass when it ran. Otherwise index only R/
            // files: that pass would also index every other file of the
            // project, which the other rules don't need.
            let needs_reads = check_unused || check_unused_argument;
            let (function_reads, value_uses) = if !needs_reads || *scope != FileScope::R {
                (None, None)
            } else if check_unused_object {
                (
                    cross_file.function_reads.get(&rel_path).cloned(),
                    cross_file.value_uses.get(&rel_path).cloned(),
                )
            } else {
                let parsed = air_r_parser::parse(&content, RParserOptions::default());
                let reads = (!parsed.has_errors()).then(|| {
                    let index = oak_semantic::build_index(
                        &parsed.tree(),
                        oak_semantic::NoopImportsResolver,
                    );
                    let root = parsed.syntax();
                    let locals = local_reads(&root, &index);
                    (
                        function_reads(&content, &root, &locals),
                        functions_used_as_values(&root, &locals),
                    )
                });
                reads.unzip()
            };
            let value_uses = value_uses.unwrap_or_default();
            let symbol_counts = if check_unused && function_reads.is_none() {
                scan_symbols(&content)
            } else {
                HashMap::new()
            };

            let assignments = match scope {
                FileScope::Src => Vec::new(),
                _ => scan_top_level_assignments(&content),
            };

            if *scope == FileScope::R {
                let r_dir = path.parent()?;
                let package_root = r_dir.parent()?.to_path_buf();
                let root_key = air_fs::relativize_path(r_dir);
                Some(SharedFileData {
                    root_key,
                    rel_path,
                    package_root,
                    assignments,
                    symbol_counts,
                    function_reads,
                    value_uses,
                    scope: FileScope::R,
                })
            } else {
                // Extra file: figure out the package root. The file is
                // somewhere under root/tests/, root/inst/, or root/src/.
                let package_root = find_package_root(path)?;
                let r_dir = package_root.join("R");
                let root_key = air_fs::relativize_path(&r_dir);
                Some(SharedFileData {
                    root_key,
                    rel_path,
                    package_root,
                    assignments,
                    symbol_counts,
                    function_reads,
                    value_uses,
                    scope: *scope,
                })
            }
        })
        .collect();

    let duplicate_assignments = if check_duplicates {
        compute_duplicates_from_shared(&shared_data)
    } else {
        HashMap::new()
    };

    let unused_functions = if check_unused {
        compute_unused_from_shared(
            &shared_data,
            &config.rule_options.unused_function,
            namespaces,
        )
    } else {
        HashMap::new()
    };

    let value_uses = if check_unused_argument {
        collect_value_uses(&shared_data)
    } else {
        HashMap::new()
    };

    // `scan_top_level_assignments` only collects functions; use the semantic
    // indices here so `exportPattern()` also covers ordinary objects.
    let namespace_exports = if check_unused_object {
        let mut all_defined_names: HashMap<PathBuf, Vec<String>> = HashMap::new();
        let top_level = ScopeId::from(0);
        for file in shared_data.iter().filter(|file| file.scope == FileScope::R) {
            let Some(index) = cross_file.indices.get(&file.rel_path) else {
                continue;
            };
            let symbols = index.symbols(top_level);
            all_defined_names
                .entry(file.package_root.clone())
                .or_default()
                .extend(
                    index
                        .definitions(top_level)
                        .iter()
                        .map(|(_, def)| symbols.symbol(def.symbol()).name().to_string()),
                );
        }

        namespaces
            .iter()
            .map(|(root, ns)| {
                let names: Vec<&str> = all_defined_names
                    .get(root)
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .collect();
                (root.clone(), ns.exported(names))
            })
            .collect()
    } else {
        HashMap::new()
    };

    PackageAnalysis {
        duplicate_assignments,
        unused_functions,
        namespace_exports,
        value_uses,
        cross_file_used: cross_file.used,
        file_indices: cross_file.indices,
        source_index_cache: cross_file.source_index_cache,
    }
}

/// Gather the names that the R/ files of each package use as values. Give every
/// file the names of its whole package, because these files share a namespace.
fn collect_value_uses(shared_data: &[SharedFileData]) -> HashMap<PathBuf, Arc<HashSet<String>>> {
    let r_files = || shared_data.iter().filter(|file| file.scope == FileScope::R);

    let mut by_package: HashMap<&Path, HashSet<String>> = HashMap::new();
    for file in r_files() {
        by_package
            .entry(&file.package_root)
            .or_default()
            .extend(file.value_uses.iter().cloned());
    }
    let by_package: HashMap<&Path, Arc<HashSet<String>>> = by_package
        .into_iter()
        .map(|(root, names)| (root, Arc::new(names)))
        .collect();

    r_files()
        .filter_map(|file| {
            let names = by_package.get(file.package_root.as_path())?;
            Some((file.rel_path.clone(), Arc::clone(names)))
        })
        .collect()
}

/// The linted R files that live outside any R package (no `DESCRIPTION`
/// ancestor). These are invisible to the oak scan — which is bounded by
/// package roots — so the cross-file pass takes them straight from the lint
/// set. Package membership is cached per parent directory: siblings share
/// the walk up to the root.
fn loose_script_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut in_package_by_dir: HashMap<PathBuf, bool> = HashMap::new();
    paths
        .iter()
        .filter(|path| has_r_extension(path))
        .filter(|path| {
            let dir = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
            !*in_package_by_dir
                .entry(dir)
                .or_insert_with(|| find_package_root(path).is_some())
        })
        .cloned()
        .collect()
}

/// Determine the `FileScope` for a non-R/ file based on its path.
pub(crate) fn file_scope_from_path(path: &Path) -> FileScope {
    let components: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    for (i, comp) in components.iter().enumerate() {
        match comp.as_str() {
            "tests" => return FileScope::Tests,
            "inst" => {
                if let Some(next) = components.get(i + 1)
                    && (next == "tinytest" || next == "tests")
                {
                    return FileScope::Inst;
                }
            }
            "src" => return FileScope::Src,
            _ => {}
        }
    }
    // Fallback: treat unknown extra files as Tests scope
    FileScope::Tests
}

/// Classify an oak-discovered package script as a test-scope file, or `None`
/// when it isn't one the unused-function check considers. Mirrors exactly the
/// directories the previous filesystem walk collected — `tests/`,
/// `inst/tinytest/`, `inst/tests/` — so `data-raw/`, `vignettes/`, and other
/// `inst/` subdirectories are excluded rather than swept in.
fn package_test_scope(root: &Path, path: &Path) -> Option<FileScope> {
    let rel = path.strip_prefix(root).ok()?;
    let mut components = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    match components.next()?.as_str() {
        "tests" => Some(FileScope::Tests),
        "inst" => match components.next()?.as_str() {
            "tinytest" | "tests" => Some(FileScope::Inst),
            _ => None,
        },
        _ => None,
    }
}

/// Check whether a file is under a recognized package subdirectory
/// (tests/, inst/tinytest, inst/tests, src/) relative to the package root.
fn is_known_package_scope(path: &Path, package_root: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(package_root) else {
        return false;
    };
    let first = rel.components().next().and_then(|c| c.as_os_str().to_str());
    matches!(first, Some("R" | "tests" | "src" | "inst"))
}

/// Walk up from a file path to find the package root (directory containing DESCRIPTION).
pub(crate) fn find_package_root(path: &Path) -> Option<PathBuf> {
    package_root_from_dir(path.parent()?)
}

/// Walk up from a directory, `dir` included, to the nearest ancestor holding a
/// `DESCRIPTION`.
///
/// Separate from [`find_package_root`] because a directory the user named
/// directly (`jarl check .` from a package root) may *be* the package root,
/// while a file path's own directory never is.
pub(crate) fn package_root_from_dir(dir: &Path) -> Option<PathBuf> {
    let mut dir = dir;
    loop {
        if dir.join("DESCRIPTION").exists() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

/// Scan paths into `SharedFileData`, reading each file once. Used by tests
/// that need to call `compute_duplicates_from_shared` /
/// `compute_unused_from_shared` directly.
#[cfg(test)]
pub(crate) fn scan_r_package_paths(paths: &[PathBuf], with_symbols: bool) -> Vec<SharedFileData> {
    paths
        .iter()
        .filter(|p| has_r_extension(p))
        .filter(|p| is_in_r_package(p).unwrap_or(false))
        .filter_map(|path| {
            let r_dir = path.parent()?;
            let package_root = r_dir.parent()?.to_path_buf();
            let rel_path = PathBuf::from(air_fs::relativize_path(path));
            let root_key = air_fs::relativize_path(r_dir);
            let content = std::fs::read_to_string(path).ok()?;
            let assignments = scan_top_level_assignments(&content);
            let symbol_counts = if with_symbols {
                scan_symbols(&content)
            } else {
                HashMap::new()
            };
            Some(SharedFileData {
                root_key,
                rel_path,
                package_root,
                assignments,
                symbol_counts,
                function_reads: None,
                value_uses: HashSet::new(),
                scope: FileScope::R,
            })
        })
        .collect()
}
