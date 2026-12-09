//! Core linting integration for the Jarl LSP server
//!
//! This module provides the bridge between the LSP server and your Jarl linting engine.
//! It handles diagnostics, code actions, and fixes for automatic issue resolution.

use anyhow::{Result, anyhow};
use gen_lsp_types::{
    Code, Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location, Message,
    Position, Range, Uri,
};
use serde::{Deserialize, Serialize};

use std::path::{Path, PathBuf};

use crate::DIAGNOSTIC_SOURCE;
use crate::document::PositionEncoding;
use crate::session::DocumentSnapshot;
use crate::utils::should_exclude_file_based_on_settings;

use air_fs::relativize_path;
use air_workspace::resolve::PathResolver;
use jarl_core::check::{analyze_packages, get_checks, package_sibling_r_files};
use jarl_core::config::{ArgsConfig, build_config};
use jarl_core::diagnostic::Diagnostic as JarlDiagnostic;
use jarl_core::discovery::{DiscoveredSettings, discover_settings};
use jarl_core::error::ParseError;
use jarl_core::rule_set::Rule;

/// A single replacement making up a fix
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiagnosticEdit {
    /// The replacement content for the edit
    pub content: String,
    /// The start byte offset of the edit range
    pub start: usize,
    /// The end byte offset of the edit range
    pub end: usize,
}

/// Fix information that can be attached to a diagnostic for code actions
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiagnosticFix {
    /// The edits making up the fix, applied together. Empty when the
    /// diagnostic has no fix.
    pub edits: Vec<DiagnosticEdit>,
    /// Whether this fix is safe to apply automatically
    pub is_safe: bool,
    /// The name of the rule that produced this diagnostic
    pub rule_name: String,
    /// The start byte offset of the diagnostic range (for suppression insertion)
    pub diagnostic_start: usize,
    /// The end byte offset of the diagnostic range (for suppression insertion)
    pub diagnostic_end: usize,
}

/// Result of linting a document, including diagnostics and information about
/// hidden unused_function diagnostics.
pub struct LintOutput {
    pub diagnostics: Vec<Diagnostic>,
    /// Number of unused_function diagnostics hidden because the package-wide
    /// count exceeded `threshold-ignore`. Zero if none were hidden.
    pub unused_fn_hidden_count: usize,
    /// Package names whose cached metadata was refreshed because they changed
    /// on disk (e.g. after `install.packages()`). Empty most of the time.
    pub refreshed_packages: Vec<String>,
}

/// Main entry point for linting a document
///
/// Takes a document snapshot, runs your Jarl linter, and returns LSP diagnostics
/// for highlighting issues in the editor. The diagnostics include fix information
/// that can be used for code actions if needed.
pub fn lint_document(snapshot: &DocumentSnapshot) -> Result<LintOutput> {
    let content = snapshot.content();
    let file_path = snapshot.file_path();
    let encoding = snapshot.position_encoding();

    // Run the actual linting
    let LintInternalOutput {
        diagnostics: jarl_diagnostics,
        unused_fn_hidden_count,
        refreshed_packages,
    } = run_jarl_linting(content, file_path.as_deref(), snapshot)?;

    // Labels are only sent to clients that can show them.
    let related_information_uri = supports_related_information(snapshot).then(|| snapshot.uri());

    // Convert to LSP diagnostics with fix information
    let mut lsp_diagnostics = Vec::new();
    for jarl_diagnostic in jarl_diagnostics {
        let lsp_diagnostic = convert_to_lsp_diagnostic(
            &jarl_diagnostic,
            content,
            encoding,
            related_information_uri,
        )?;
        lsp_diagnostics.push(lsp_diagnostic);
    }

    Ok(LintOutput {
        diagnostics: lsp_diagnostics,
        unused_fn_hidden_count,
        refreshed_packages,
    })
}

struct LintInternalOutput {
    diagnostics: Vec<JarlDiagnostic>,
    unused_fn_hidden_count: usize,
    refreshed_packages: Vec<String>,
}

/// Run the Jarl linting engine on the given content
fn run_jarl_linting(
    content: &str,
    file_path: Option<&Path>,
    snapshot: &DocumentSnapshot,
) -> Result<LintInternalOutput> {
    let empty = LintInternalOutput {
        diagnostics: Vec::new(),
        unused_fn_hidden_count: 0,
        refreshed_packages: Vec::new(),
    };

    let file_path = match file_path {
        Some(path) => path,
        None => {
            tracing::warn!("No file path provided for linting");
            return Ok(empty);
        }
    };

    if file_path.to_str().is_none() {
        tracing::warn!("File path contains invalid UTF-8: {:?}", file_path);
        return Ok(empty);
    }

    // Discover settings from the actual file path.
    let actual_file_path = vec![file_path.to_string_lossy().to_string()];
    let mut resolver = PathResolver::new();
    for DiscoveredSettings { directory, settings, .. } in discover_settings(&actual_file_path, &[])?
    {
        resolver.add(&directory, settings);
        tracing::debug!("Discovered settings from directory: {:?}", directory);
    }

    // Check if the file should be excluded based on settings in jarl.toml
    // (`exclude` or `default-exclude`).
    if should_exclude_file_based_on_settings(file_path, &resolver) {
        tracing::debug!("Skipping linting for excluded file: {:?}", file_path);
        return Ok(empty);
    }

    let check_config = ArgsConfig {
        files: vec![file_path.to_path_buf()],
        fix: false,
        unsafe_fixes: false,
        fix_only: false,
        select: "".to_string(),
        extend_select: "".to_string(),
        ignore: "".to_string(),
        min_r_version: None,
        allow_dirty: false,
        allow_no_vcs: false,
    };

    let toml_settings = resolver.items().first().map(|item| item.value());
    let mut config = build_config(&check_config, toml_settings, vec![file_path.to_path_buf()])?;

    let mut refreshed_packages = Vec::new();
    if config.rules_to_apply.has_package_specific_rules() {
        let pkgs = config.rules_to_apply.pkg_names_from_category();
        // Get or create a per-project-root cache (spawns Rscript once per root).
        let package_cache = snapshot.get_or_create_package_cache(&pkgs);
        // Check if any tracked packages have changed on disk (cheap stat()).
        if let Some(ref cache) = package_cache {
            refreshed_packages = cache.refresh_if_stale(&pkgs);
        }
        config.package_cache = package_cache;
    }

    // Compute package-level analysis using the real file's sibling R files.
    let analysis_paths =
        package_sibling_r_files(file_path).unwrap_or_else(|| vec![file_path.to_path_buf()]);
    let (pkg, pkg_contexts, file_pkg_info) = analyze_packages(&analysis_paths, &config);

    // Call get_checks directly with the in-memory content and the real
    // (relativized) file path, avoiding the old tempfile round-trip.
    // `get_checks` resolves `[lint.per-file-ignores]` for the file itself.
    let rel_path = PathBuf::from(relativize_path(file_path));
    let mut diagnostics = match get_checks(
        content,
        &rel_path,
        &config,
        &pkg,
        &pkg_contexts,
        &file_pkg_info,
        // The buffer being linted is the in-memory editor content, which can
        // differ from the on-disk content the cached index was built from.
        false,
    ) {
        Ok(diagnostics) => diagnostics,
        Err(err) => {
            // The parser recovers from syntax errors and still collects
            // diagnostics on valid code. Return those diagnostics so the server
            // publishes an update and clears stale diagnostics like
            // `empty_file`.
            err.downcast::<ParseError>()?.diagnostics
        }
    };

    // Hide unused_function diagnostics when the package-wide count exceeds
    // the threshold, matching the CLI behaviour. The LSP never passes
    // `--select unused_function` so we only check the toml settings.
    let unused_fn_hidden_count = {
        let explicitly_selected = resolver.items().iter().any(|item| {
            let linter = &item.value().linter;
            linter
                .select
                .iter()
                .chain(linter.extend_select.iter())
                .flatten()
                .any(|s| s == "unused_function")
        });

        if explicitly_selected {
            0
        } else {
            let total_unused: usize = pkg.unused_functions.values().map(|v| v.len()).sum();
            let threshold = resolver
                .items()
                .iter()
                .map(|item| {
                    item.value()
                        .linter
                        .rule_options
                        .unused_function
                        .threshold_ignore
                })
                .min()
                .unwrap_or(50);

            if total_unused > threshold {
                diagnostics.retain(|d| d.message.rule != Rule::UnusedFunction);
                total_unused
            } else {
                0
            }
        }
    };

    tracing::debug!("Found {} diagnostics for file", diagnostics.len());
    Ok(LintInternalOutput {
        diagnostics,
        unused_fn_hidden_count,
        refreshed_packages,
    })
}

/// Whether the client displays `relatedInformation` on diagnostics.
fn supports_related_information(snapshot: &DocumentSnapshot) -> bool {
    snapshot
        .client_capabilities()
        .text_document
        .as_ref()
        .and_then(|text_document| text_document.publish_diagnostics.as_ref())
        .and_then(|publish| publish.diagnostics_capabilities.related_information)
        .unwrap_or(false)
}

/// Convert a Jarl diagnostic to LSP diagnostic format with fix information.
///
/// `related_information_uri` is the document URI when the client supports
/// related information: the diagnostic's labels then point at it.
fn convert_to_lsp_diagnostic(
    jarl_diag: &JarlDiagnostic,
    content: &str,
    encoding: PositionEncoding,
    related_information_uri: Option<&Uri>,
) -> Result<Diagnostic> {
    // Use the TextRange from the diagnostic for accurate positioning
    let text_range = jarl_diag.range;
    let start_offset = text_range.start().into();
    let end_offset = text_range.end().into();

    let start_pos = byte_offset_to_lsp_position(start_offset, content, encoding)?;
    let end_pos = byte_offset_to_lsp_position(end_offset, content, encoding)?;

    let range = Range::new(start_pos, end_pos);

    // TODO-etienne: don't have that
    // let severity = convert_severity(jarl_diag.severity);
    let severity = DiagnosticSeverity::Warning;

    // Extract fix information if available
    // Always include fix_data even if there's no actual fix, so we can access the rule_name
    let diagnostic_fix = DiagnosticFix {
        edits: jarl_diag
            .fix
            .edits
            .iter()
            .map(|edit| DiagnosticEdit {
                content: edit.content.clone(),
                start: edit.start(),
                end: edit.end(),
            })
            .collect(),
        is_safe: jarl_diag.has_safe_fix(),
        rule_name: jarl_diag.message.rule.name().to_string(),
        diagnostic_start: start_offset,
        diagnostic_end: end_offset,
    };
    let fix_data = Some(serde_json::to_value(diagnostic_fix).unwrap_or_default());

    // Build the LSP diagnostic with fix information
    // Combine body and suggestion for the message
    let message = if let Some(suggestion) = &jarl_diag.message.suggestion {
        format!("{} {}", jarl_diag.message.body, suggestion)
    } else {
        jarl_diag.message.body.clone()
    };

    let related_information = match related_information_uri {
        Some(uri) if !jarl_diag.labels.is_empty() => Some(
            jarl_diag
                .labels
                .iter()
                .map(|label| {
                    let start =
                        byte_offset_to_lsp_position(label.range.start().into(), content, encoding)?;
                    let end =
                        byte_offset_to_lsp_position(label.range.end().into(), content, encoding)?;
                    Ok(DiagnosticRelatedInformation {
                        location: Location::new(uri.clone(), Range::new(start, end)),
                        message: label.text.clone(),
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        ),
        _ => None,
    };

    let diagnostic = Diagnostic {
        range,
        severity: Some(severity),
        code: Some(Code::String(jarl_diag.message.rule.name().to_string())),
        code_description: None,
        source: Some(DIAGNOSTIC_SOURCE.to_string()),
        message: Message::String(message),
        related_information,
        tags: None,
        data: fix_data, // Include fix information for code actions when available
    };

    Ok(diagnostic)
}

/// Plain text of a diagnostic message
pub fn message_text(message: &Message) -> &str {
    match message {
        Message::String(text) => text,
        Message::MarkupContent(content) => &content.value,
    }
}

/// Convert byte offset to LSP Position (made public for code actions)
pub fn byte_offset_to_lsp_position(
    byte_offset: usize,
    content: &str,
    encoding: PositionEncoding,
) -> Result<Position> {
    if byte_offset > content.len() {
        return Err(anyhow!(
            "Byte offset {} is out of bounds (max {})",
            byte_offset,
            content.len()
        ));
    }

    // Find the line number and column by iterating through the content
    let mut line = 0;
    let mut line_start_offset = 0;

    // Iterate through the content to find line breaks
    for (i, ch) in content.char_indices() {
        if i >= byte_offset {
            // We've passed the target offset, so we're on the current line
            let column_byte_offset = byte_offset - line_start_offset;
            let line_content = &content[line_start_offset..];

            // Find the end of the current line
            let line_end = line_content.find('\n').unwrap_or(line_content.len());
            let line_str = &line_content[..line_end];

            // Convert byte offset within the line to the appropriate character offset
            let lsp_character = match encoding {
                PositionEncoding::UTF8 => column_byte_offset as u32,
                PositionEncoding::UTF16 => {
                    // Convert from byte offset to UTF-16 code unit offset
                    let prefix = &line_str[..column_byte_offset.min(line_str.len())];
                    prefix.chars().map(|c| c.len_utf16()).sum::<usize>() as u32
                }
                PositionEncoding::UTF32 => {
                    // Convert from byte offset to Unicode scalar value offset
                    let prefix = &line_str[..column_byte_offset.min(line_str.len())];
                    prefix.chars().count() as u32
                }
            };

            return Ok(Position::new(line as u32, lsp_character));
        }

        if ch == '\n' {
            line += 1;
            // The next line starts right after this newline character
            // char_indices gives us the byte offset of the current char,
            // so the next char starts at i + ch.len_utf8()
            line_start_offset = i + ch.len_utf8();
        }
    }

    // If we get here, the offset is at the very end of the file
    let column_byte_offset = byte_offset - line_start_offset;
    let line_content = &content[line_start_offset..];

    let lsp_character = match encoding {
        PositionEncoding::UTF8 => column_byte_offset as u32,
        PositionEncoding::UTF16 => {
            line_content.chars().map(|c| c.len_utf16()).sum::<usize>() as u32
        }
        PositionEncoding::UTF32 => line_content.chars().count() as u32,
    };

    Ok(Position::new(line as u32, lsp_character))
}

// /// Convert Jarl severity to LSP diagnostic severity
// fn convert_severity(severity: JarlSeverity) -> DiagnosticSeverity {
//     match severity {
//         JarlSeverity::Error => DiagnosticSeverity::ERROR,
//         JarlSeverity::Warning => DiagnosticSeverity::Warning,
//         JarlSeverity::Info => DiagnosticSeverity::INFORMATION,
//         JarlSeverity::Hint => DiagnosticSeverity::HINT,
//     }
// }

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::document::{DocumentKey, TextDocument};
    use crate::session::DocumentSnapshot;
    use gen_lsp_types::{ClientCapabilities, MarkupContent, MarkupKind, Uri};

    fn create_test_snapshot(file_path: &std::path::Path, content: &str) -> DocumentSnapshot {
        let uri = Uri::from_file_path(file_path).unwrap();
        let key = DocumentKey::from(uri);
        let document = TextDocument::new(content.to_string(), 1);

        DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        )
    }

    fn related_information_snapshot(
        file_path: &std::path::Path,
        content: &str,
        supported: bool,
    ) -> DocumentSnapshot {
        let uri = Uri::from_file_path(file_path).unwrap();
        let mut capabilities = ClientCapabilities::default();
        if supported {
            capabilities.text_document = Some(gen_lsp_types::TextDocumentClientCapabilities {
                publish_diagnostics: Some(gen_lsp_types::PublishDiagnosticsClientCapabilities {
                    diagnostics_capabilities: gen_lsp_types::DiagnosticsCapabilities {
                        related_information: Some(true),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        DocumentSnapshot::new(
            TextDocument::new(content.to_string(), 1),
            DocumentKey::from(uri),
            PositionEncoding::UTF8,
            capabilities,
        )
    }

    #[test]
    fn test_labels_become_related_information_when_supported() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        let content = "x <- 1\nx <- if (a) 2\n";
        std::fs::write(&file_path, content).unwrap();

        let snapshot = related_information_snapshot(&file_path, content, true);
        let output = lint_document(&snapshot).unwrap();
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|d| matches!(&d.code, Some(Code::String(c)) if c == "assignment_on_if_no_else"))
            .expect("assignment_on_if_no_else is reported");
        let related = diagnostic
            .related_information
            .as_ref()
            .expect("related information");
        assert_eq!(related.len(), 1);
        assert_eq!(related[0].message, "`x` was last assigned here");
        assert_eq!(
            related[0].location.range,
            Range::new(Position::new(0, 0), Position::new(0, 1))
        );
    }

    #[test]
    fn test_labels_are_dropped_when_unsupported() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        let content = "x <- 1\nx <- if (a) 2\n";
        std::fs::write(&file_path, content).unwrap();

        let snapshot = related_information_snapshot(&file_path, content, false);
        let output = lint_document(&snapshot).unwrap();
        assert!(
            output
                .diagnostics
                .iter()
                .all(|d| d.related_information.is_none())
        );
    }

    #[test]
    fn test_empty_document() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        std::fs::write(&file_path, "").unwrap();

        let snapshot = create_test_snapshot(&file_path, "");
        let output = lint_document(&snapshot).unwrap();
        assert_eq!(output.diagnostics.len(), 1);
        assert_eq!(
            message_text(&output.diagnostics[0].message),
            "This file is empty or only contains comments. Consider deleting the file."
        );
    }

    #[test]
    fn test_comment_only_document() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        let content = "# just a comment\n";
        std::fs::write(&file_path, content).unwrap();

        let snapshot = create_test_snapshot(&file_path, content);
        let output = lint_document(&snapshot).unwrap();
        assert_eq!(output.diagnostics.len(), 1);
        assert_eq!(
            output.diagnostics[0].code,
            Some(Code::String("empty_file".to_string()))
        );
    }

    #[test]
    fn test_syntax_error_does_not_report_empty_file() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");

        for content in ["1 +", "1 +\n", ";", ")", "# comment\n1 +\n"] {
            std::fs::write(&file_path, content).unwrap();
            let snapshot = create_test_snapshot(&file_path, content);
            let output = lint_document(&snapshot).unwrap();
            assert!(
                output.diagnostics.is_empty(),
                "expected no diagnostics for `{content}`, got: {:?}",
                output.diagnostics
            );
        }
    }

    #[test]
    fn test_syntax_error_preserves_valid_diagnostics_without_fixes() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        let content = "any(is.na(x))\n1 +\n";
        std::fs::write(&file_path, content).unwrap();

        let snapshot = create_test_snapshot(&file_path, content);
        let output = lint_document(&snapshot).unwrap();

        assert!(
            diagnostics_for_rule(&output.diagnostics, "empty_file").is_empty(),
            "did not expect empty_file diagnostic, got: {:?}",
            output.diagnostics
        );
        let hits = diagnostics_for_rule(&output.diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected one any_is_na diagnostic");
        let fix: DiagnosticFix =
            serde_json::from_value(hits[0].data.clone().expect("fix data")).unwrap();
        assert!(
            fix.edits.is_empty(),
            "fixes must stay disabled on files with syntax errors"
        );
    }

    #[test]
    fn test_message_text_reads_both_variants() {
        assert_eq!(message_text(&Message::String("plain".to_string())), "plain");
        assert_eq!(
            message_text(&Message::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value: "**bold**".to_string(),
            })),
            "**bold**"
        );
    }

    #[test]
    fn test_diagnostic_wire_format() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.R");
        std::fs::write(&file_path, "").unwrap();

        let snapshot = create_test_snapshot(&file_path, "");
        let output = lint_document(&snapshot).unwrap();
        let diagnostic = serde_json::to_value(&output.diagnostics[0]).unwrap();

        assert_eq!(diagnostic["severity"], 2);
        assert_eq!(diagnostic["source"], DIAGNOSTIC_SOURCE);
        // `code` and `message` are untagged enums, so they must serialize as
        // bare values rather than as tagged objects.
        assert_eq!(diagnostic["code"], "empty_file");
        assert_eq!(
            diagnostic["message"],
            "This file is empty or only contains comments. Consider deleting the file."
        );
    }

    #[test]
    fn test_position_conversion() {
        let content = "hello\nworld\ntest";

        // Test basic position conversion using byte offsets
        let pos = byte_offset_to_lsp_position(7, content, PositionEncoding::UTF8).unwrap(); // "w" in "world"
        assert_eq!(pos.line, 1);
        assert_eq!(pos.character, 1);

        // Test start of file
        let pos = byte_offset_to_lsp_position(0, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 0);
        assert_eq!(pos.character, 0);

        // Test end of file
        let pos =
            byte_offset_to_lsp_position(content.len(), content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 2);
        assert_eq!(pos.character, 4); // After "test"

        // Test out of bounds
        assert!(byte_offset_to_lsp_position(1000, content, PositionEncoding::UTF8).is_err());
    }

    #[test]
    fn test_unicode_handling() {
        let content = "hello 🌍 world";

        // Test UTF-16 encoding with emoji
        // The emoji 🌍 starts at byte offset 6
        let pos = byte_offset_to_lsp_position(6, content, PositionEncoding::UTF16).unwrap();
        assert_eq!(pos.line, 0);
        assert_eq!(pos.character, 6); // 6 UTF-16 code units: "hello "

        // Test UTF-8 encoding
        let pos_utf8 = byte_offset_to_lsp_position(6, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos_utf8.line, 0);
        assert_eq!(pos_utf8.character, 6); // 6 bytes: "hello "

        // Test UTF-32 encoding
        let pos_utf32 = byte_offset_to_lsp_position(6, content, PositionEncoding::UTF32).unwrap();
        assert_eq!(pos_utf32.line, 0);
        assert_eq!(pos_utf32.character, 6); // 6 Unicode scalar values: "hello "
    }

    #[test]
    fn test_multiline_with_empty_lines() {
        let content = "any(is.na(x))\n\nany(is.na(y))";

        // Position 0 should be line 0, col 0
        let pos = byte_offset_to_lsp_position(0, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 0);
        assert_eq!(pos.character, 0);

        // Position 13 is the first newline
        let pos = byte_offset_to_lsp_position(13, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 0);
        assert_eq!(pos.character, 13);

        // Position 14 is the second newline (empty line)
        let pos = byte_offset_to_lsp_position(14, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 1);
        assert_eq!(pos.character, 0);

        // Position 15 is the start of "any(is.na(y))" - should be line 2, col 0
        let pos = byte_offset_to_lsp_position(15, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 2);
        assert_eq!(pos.character, 0);

        // Position 16 is 'n' in the second "any" - should be line 2, col 1
        let pos = byte_offset_to_lsp_position(16, content, PositionEncoding::UTF8).unwrap();
        assert_eq!(pos.line, 2);
        assert_eq!(pos.character, 1);
    }

    #[test]
    fn test_exclusion_with_default_exclude() -> Result<(), Box<dyn std::error::Error>> {
        let directory = TempDir::new()?;
        let directory = directory.path();

        std::fs::write(
            directory.join("jarl.toml"),
            r#"
    [lint]
    "#,
        )
        .unwrap();

        // Create a file that has violations but should be ignored
        let file_path = directory.join("import-standalone-foo.R");
        let content = "any(is.na(x))";
        std::fs::write(&file_path, content).unwrap();

        // Create snapshot for the renv file
        let uri = Uri::from_file_path(&file_path).unwrap();
        let key = crate::document::DocumentKey::from(uri);
        let document = crate::document::TextDocument::new(content.to_string(), 1);
        let snapshot = DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        );

        // Should return no diagnostics because file is excluded
        let output = lint_document(&snapshot).unwrap();
        assert!(
            output.diagnostics.is_empty(),
            "Expected no diagnostics but got: {:?}",
            output.diagnostics
        );

        Ok(())
    }

    #[test]
    fn test_exclusion_disabled_default_exclude() -> Result<(), Box<dyn std::error::Error>> {
        let directory = TempDir::new()?;
        let directory = directory.path();

        std::fs::write(
            directory.join("jarl.toml"),
            r#"
    [lint]
    default-exclude = false
    "#,
        )
        .unwrap();

        // Create a file that has violations and would be ignored if we had
        // `default-exclude = true`.
        let file_path = directory.join("import-standalone-hello-there.R");
        println!("file_path: {:?}", file_path);
        let content = "any(is.na(x))\n";
        std::fs::write(&file_path, content).unwrap();

        // Create snapshot for the renv file
        let uri = Uri::from_file_path(&file_path).unwrap();
        let key = crate::document::DocumentKey::from(uri);
        let document = crate::document::TextDocument::new(content.to_string(), 1);
        let snapshot = DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        );

        // Should return diagnostics because file is not excluded
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;
        assert!(
            !diagnostics.is_empty(),
            "Expected a diagnostic but didn't get any"
        );

        Ok(())
    }

    // --- Rmd/Qmd indentation tests ---

    /// Lint Rmd/Qmd content and return the LSP diagnostics.
    ///
    /// Writes the content to a real temporary file so that `Uri::from_file_path`
    /// produces a valid URI on all platforms (including Windows, where a fake
    /// `file:///test.Rmd` path would cause `to_file_path()` to fail and return
    /// no diagnostics).
    fn lint_rmd_content(content: &str, ext: &str) -> Vec<Diagnostic> {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join(format!("test.{ext}"));
        std::fs::write(&file_path, content).unwrap();

        let uri = Uri::from_file_path(&file_path).unwrap();
        let key = DocumentKey::from(uri);
        let document = TextDocument::new(content.to_string(), 1);
        let snapshot = DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        );
        lint_document(&snapshot).unwrap().diagnostics
    }

    /// Filter diagnostics by rule name stored in the `data` field.
    fn diagnostics_for_rule<'a>(diagnostics: &'a [Diagnostic], rule: &str) -> Vec<&'a Diagnostic> {
        diagnostics
            .iter()
            .filter(|d| {
                d.data
                    .as_ref()
                    .and_then(|v| v.get("rule_name"))
                    .and_then(|r| r.as_str())
                    == Some(rule)
            })
            .collect()
    }

    #[test]
    fn test_rmd_non_indented_chunk_diagnostic_position() {
        // Non-indented chunk: diagnostic should land at column 0.
        //
        // Line 0: "---"
        // Line 1: "---"
        // Line 2: ""
        // Line 3: "```{r}"
        // Line 4: "any(is.na(x))"  <- violation here (column 0)
        // Line 5: "```"
        let content = "---\n---\n\n```{r}\nany(is.na(x))\n```\n";
        let diagnostics = lint_rmd_content(content, "Rmd");

        let hits = diagnostics_for_rule(&diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected exactly one any_is_na diagnostic");

        let range = hits[0].range;
        assert_eq!(range.start.line, 4, "diagnostic should be on line 4");
        assert_eq!(
            range.start.character, 0,
            "diagnostic should start at column 0"
        );
    }

    #[test]
    fn test_rmd_indented_chunk_diagnostic_column() {
        // 2-space indented chunk (typical list-item scenario).
        //
        // Line 0: "* hello"
        // Line 1: ""
        // Line 2: "  ```{r}"
        // Line 3: "  any(is.na(x))"  <- violation here (column 2, after the indent)
        // Line 4: "  ```"
        let content = "* hello\n\n  ```{r}\n  any(is.na(x))\n  ```\n";
        let diagnostics = lint_rmd_content(content, "Rmd");

        let hits = diagnostics_for_rule(&diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected exactly one any_is_na diagnostic");

        let range = hits[0].range;
        assert_eq!(range.start.line, 3, "diagnostic should be on line 3");
        assert_eq!(
            range.start.character, 2,
            "diagnostic column must account for the 2-space indent"
        );
    }

    #[test]
    fn test_rmd_indented_chunk_second_line_violation() {
        // Indented chunk where the violation is on the second line of code.
        //
        // Line 0: "* item"
        // Line 1: ""
        // Line 2: "  ```{r}"
        // Line 3: "  x <- 1"        (clean)
        // Line 4: "  any(is.na(x))"  <- violation here (line 4, column 2)
        // Line 5: "  ```"
        let content = "* item\n\n  ```{r}\n  x <- 1\n  any(is.na(x))\n  ```\n";
        let diagnostics = lint_rmd_content(content, "Rmd");

        let hits = diagnostics_for_rule(&diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected exactly one any_is_na diagnostic");

        let range = hits[0].range;
        assert_eq!(range.start.line, 4, "diagnostic should be on line 4");
        assert_eq!(
            range.start.character, 2,
            "diagnostic column must account for the 2-space indent"
        );
    }

    #[test]
    fn test_rmd_tab_indented_chunk_diagnostic_column() {
        // Tab-indented chunk: diagnostic column should be 1 (one tab = one byte in UTF-8).
        //
        // Line 0: "\t```{r}"
        // Line 1: "\tany(is.na(x))"  <- violation here (column 1, after the tab)
        // Line 2: "\t```"
        let content = "\t```{r}\n\tany(is.na(x))\n\t```\n";
        let diagnostics = lint_rmd_content(content, "Rmd");

        let hits = diagnostics_for_rule(&diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected exactly one any_is_na diagnostic");

        let range = hits[0].range;
        assert_eq!(range.start.line, 1, "diagnostic should be on line 1");
        assert_eq!(
            range.start.character, 1,
            "diagnostic column must account for the tab indent (1 byte)"
        );
    }

    #[test]
    fn test_qmd_indented_chunk_diagnostic_column() {
        // Same indented-chunk test but with a .qmd extension.
        //
        // Line 0: "* hello"
        // Line 1: ""
        // Line 2: "  ```{r}"
        // Line 3: "  any(is.na(x))"  <- violation here (column 2)
        // Line 4: "  ```"
        let content = "* hello\n\n  ```{r}\n  any(is.na(x))\n  ```\n";
        let diagnostics = lint_rmd_content(content, "qmd");

        let hits = diagnostics_for_rule(&diagnostics, "any_is_na");
        assert_eq!(hits.len(), 1, "expected exactly one any_is_na diagnostic");

        let range = hits[0].range;
        assert_eq!(range.start.line, 3, "diagnostic should be on line 3");
        assert_eq!(
            range.start.character, 2,
            "diagnostic column must account for the 2-space indent"
        );
    }

    // --- Package-level duplicate function definition tests ---

    /// Create a minimal R package in a temp dir and return (temp_dir, R/ path).
    /// The TempDir is returned to keep it alive for the duration of the test.
    fn create_test_package() -> (TempDir, std::path::PathBuf) {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("DESCRIPTION"),
            "Package: testpkg\nVersion: 0.1.0\n",
        )
        .unwrap();
        let r_dir = dir.path().join("R");
        std::fs::create_dir(&r_dir).unwrap();
        (dir, r_dir)
    }

    /// Create a snapshot backed by a real file on disk.
    fn create_snapshot_for_file(file_path: &std::path::Path, content: &str) -> DocumentSnapshot {
        let uri = Uri::from_file_path(file_path).unwrap();
        let key = DocumentKey::from(uri);
        let document = TextDocument::new(content.to_string(), 1);
        DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        )
    }

    #[test]
    fn test_duplicate_function_same_file() {
        let (_dir, r_dir) = create_test_package();

        let content = "foo <- function() 1\nfoo <- function() 2\n";
        let file = r_dir.join("foo.R");
        std::fs::write(&file, content).unwrap();

        let snapshot = create_snapshot_for_file(&file, content);
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;

        let hits = diagnostics_for_rule(&diagnostics, "duplicated_function_definition");
        assert_eq!(
            hits.len(),
            1,
            "expected one duplicate diagnostic, got: {hits:?}"
        );
        assert!(
            message_text(&hits[0].message).contains("`foo` is defined more than once"),
            "message should mention `foo`, got: {}",
            message_text(&hits[0].message)
        );
    }

    #[test]
    fn test_duplicate_function_cross_file() {
        let (_dir, r_dir) = create_test_package();

        // aaa.R defines `foo` first (alphabetically), bbb.R is the duplicate
        std::fs::write(r_dir.join("aaa.R"), "foo <- function() 1\n").unwrap();
        let content = "foo <- function() 2\n";
        let file = r_dir.join("bbb.R");
        std::fs::write(&file, content).unwrap();

        let snapshot = create_snapshot_for_file(&file, content);
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;

        let hits = diagnostics_for_rule(&diagnostics, "duplicated_function_definition");
        assert_eq!(
            hits.len(),
            1,
            "expected one duplicate diagnostic on bbb.R, got: {hits:?}"
        );
    }

    #[test]
    fn test_no_duplicate_outside_package() {
        // No DESCRIPTION so not a package, rule should not fire
        let dir = TempDir::new().unwrap();
        let r_dir = dir.path().join("R");
        std::fs::create_dir(&r_dir).unwrap();

        let content = "foo <- function() 1\nfoo <- function() 2\n";
        let file = r_dir.join("foo.R");
        std::fs::write(&file, content).unwrap();

        let snapshot = create_snapshot_for_file(&file, content);
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;

        let hits = diagnostics_for_rule(&diagnostics, "duplicated_function_definition");
        assert!(
            hits.is_empty(),
            "should not flag duplicates outside a package, got: {hits:?}"
        );
    }

    #[test]
    fn test_no_duplicate_unique_names() {
        let (_dir, r_dir) = create_test_package();

        std::fs::write(r_dir.join("aaa.R"), "foo <- function() 1\n").unwrap();
        let content = "bar <- function() 2\n";
        let file = r_dir.join("bbb.R");
        std::fs::write(&file, content).unwrap();

        let snapshot = create_snapshot_for_file(&file, content);
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;

        let hits = diagnostics_for_rule(&diagnostics, "duplicated_function_definition");
        assert!(
            hits.is_empty(),
            "unique names should not be flagged, got: {hits:?}"
        );
    }

    #[test]
    fn test_exclusion_with_custom_exclude_pattern() -> Result<(), Box<dyn std::error::Error>> {
        let directory = TempDir::new()?;
        let directory = directory.path();

        std::fs::write(
            directory.join("jarl.toml"),
            r#"
    [lint]
    exclude = ["generated-*"]
    "#,
        )
        .unwrap();

        // Create a file matching the custom exclude pattern
        let file_path = directory.join("generated-code.R");
        let content = "any(is.na())";
        std::fs::write(&file_path, content).unwrap();

        // Create snapshot for the generated file
        let uri = Uri::from_file_path(&file_path).unwrap();
        let key = crate::document::DocumentKey::from(uri);
        let document = crate::document::TextDocument::new(content.to_string(), 1);
        let snapshot = DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            ClientCapabilities::default(),
        );

        // Should return no diagnostics because file matches exclude pattern
        let diagnostics = lint_document(&snapshot).unwrap().diagnostics;
        assert!(
            diagnostics.is_empty(),
            "Expected no diagnostics for excluded generated file, but got: {:?}",
            diagnostics
        );

        Ok(())
    }
}
