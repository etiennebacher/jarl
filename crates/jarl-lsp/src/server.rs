//! Main LSP server implementation for Jarl
//!
//! This module contains the core server logic that handles the LSP protocol,
//! providing diagnostic (linting) capabilities and code actions for quick fixes.

use anyhow::{Context, Result, anyhow};
use crossbeam::channel;
use gen_lsp_types::{
    self as types, LspNotificationMethod, LspRequestMethod, Notification as _, Request as _,
};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};

use std::num::NonZeroUsize;
use std::thread;
use std::time::Instant;

use crate::LspResult;
use crate::client::{Client, ToLspError};
use crate::document::TextDocument;
use crate::lint;
use crate::session::{DocumentSnapshot, Session, negotiate_position_encoding};

/// Main LSP server
pub struct Server {
    connection: Connection,
    worker_threads: NonZeroUsize,
}

/// Events that can be processed by the main loop
#[derive(Debug)]
#[allow(dead_code)]
pub enum Event {
    /// LSP message from client
    Message(Message),
    /// Internal task to send a response
    SendResponse(Response),
    /// Shutdown the server
    Shutdown,
}

/// Background task that can be executed by worker threads
pub enum Task {
    /// Lint a document and publish diagnostics
    LintDocument {
        snapshot: Box<DocumentSnapshot>,
        client: Client,
    },
    /// Handle a code action request
    HandleCodeActionRequest {
        snapshot: Box<DocumentSnapshot>,
        request_id: RequestId,
        params: Box<types::CodeActionParams>,
        client: Client,
    },
}

impl Server {
    /// Create a new server instance
    pub fn new(worker_threads: NonZeroUsize, connection: Connection) -> Result<Self> {
        Ok(Self { connection, worker_threads })
    }

    /// Run the main server loop
    pub fn run(self) -> Result<()> {
        tracing::info!("Starting LSP handshake");

        // Perform LSP handshake
        let (id, init_params) = self
            .connection
            .initialize_start()
            .context("Failed to start LSP initialization")?;

        tracing::debug!("Received initialize request with id: {:?}", id);

        // Parse initialize params
        let init_params: types::InitializeParams = serde_json::from_value(init_params)
            .context("Failed to parse initialization parameters")?;

        tracing::debug!("Parsed initialize params successfully");

        // Negotiate capabilities
        let client_capabilities = init_params.capabilities.clone();
        let position_encoding = negotiate_position_encoding(&client_capabilities);

        tracing::info!("Negotiated position encoding: {:?}", position_encoding);
        tracing::debug!("Position encoding negotiated: {:?}", position_encoding);

        // Create client for communication
        let client = Client::new(self.connection.sender.clone());

        // Create session
        let mut session = Session::new(
            client_capabilities,
            position_encoding,
            vec![], // Will be populated from init_params
            client.clone(),
        );

        // Initialize session and get initialize result
        let initialize_result = session
            .initialize(init_params)
            .context("Failed to initialize session")?;

        // Complete handshake
        let initialize_result_json = serde_json::to_value(initialize_result)
            .context("Failed to serialize initialize result")?;
        tracing::debug!("Initialize result: {:?}", initialize_result_json);

        self.connection
            .initialize_finish(id, initialize_result_json)
            .context("Failed to finish LSP initialization")?;
        tracing::info!("LSP server initialized successfully");

        // Create worker thread pool
        let (task_sender, task_receiver) = channel::bounded::<Task>(100);
        let (event_sender, event_receiver) = channel::bounded::<Event>(100);

        // Spawn worker threads
        tracing::debug!("Spawning {} worker threads", self.worker_threads.get());
        for i in 0..self.worker_threads.get() {
            let task_receiver = task_receiver.clone();
            let event_sender = event_sender.clone();
            thread::spawn(move || {
                tracing::debug!("Worker thread {} started", i);
                Self::worker_thread(i, task_receiver, event_sender);
                tracing::debug!("Worker thread {} stopped", i);
            });
        }

        // Run main loop
        tracing::debug!("Starting main event loop");
        self.main_loop(session, task_sender, event_receiver)
    }

    /// Main event processing loop
    fn main_loop(
        &self,
        mut session: Session,
        task_sender: channel::Sender<Task>,
        event_receiver: channel::Receiver<Event>,
    ) -> Result<()> {
        tracing::info!("Starting main event loop");

        loop {
            crossbeam::select! {
                // Handle LSP messages from client
                recv(self.connection.receiver) -> msg => {
                    match msg {
                        Ok(msg) => {
                            if let Err(e) = self.handle_message(msg, &mut session, &task_sender) {
                                tracing::error!("Error handling message: {}", e);
                            }
                        }
                        Err(e) => {
                            tracing::error!("Error receiving message: {}", e);
                            break;
                        }
                    }
                }
                // Handle internal events
                recv(event_receiver) -> event => {
                    match event {
                        Ok(Event::Message(msg)) => {
                            if let Err(e) = self.handle_message(msg, &mut session, &task_sender) {
                                tracing::error!("Error handling internal message: {}", e);
                            }
                        }
                        Ok(Event::SendResponse(response)) => {
                            if let Err(e) = self.connection.sender.send(Message::Response(response)) {
                                tracing::error!("Error sending response: {}", e);
                            }
                        }
                        Ok(Event::Shutdown) => {
                            tracing::info!("Shutdown event received");
                            break;
                        }
                        Err(_) => {
                            tracing::warn!("Event channel closed");
                            break;
                        }
                    }
                }
            }

            if session.is_shutdown_requested() {
                break;
            }
        }

        tracing::info!("Main loop stopped");
        Ok(())
    }

    /// Handle an LSP message
    fn handle_message(
        &self,
        message: Message,
        session: &mut Session,
        task_sender: &channel::Sender<Task>,
    ) -> LspResult<()> {
        match message {
            Message::Request(request) => self.handle_request(request, session, task_sender),
            Message::Notification(notification) => {
                Self::handle_notification(notification, session, task_sender)
            }
            Message::Response(response) => {
                session.client().handle_response(response);
                Ok(())
            }
        }
    }

    /// Handle a request from the client
    fn handle_request(
        &self,
        request: Request,
        session: &mut Session,
        task_sender: &channel::Sender<Task>,
    ) -> LspResult<()> {
        let client = session.client().clone();

        match LspRequestMethod::from(request.method.as_str()) {
            types::ShutdownRequest::METHOD => {
                session.request_shutdown();
                client.send_response(request.id, ())?;
                Ok(())
            }
            // Pull diagnostics are disabled: diagnostics are only published on save.
            // This avoids showing stale or partial diagnostics while typing.
            types::CodeActionRequest::METHOD => {
                let params: types::CodeActionParams = serde_json::from_value(request.params)?;
                let uri = params.text_document.uri.clone();

                if let Some(snapshot) = session.take_snapshot(uri) {
                    task_sender.send(Task::HandleCodeActionRequest {
                        snapshot: Box::new(snapshot),
                        request_id: request.id,
                        params: Box::new(params),
                        client,
                    })?;
                } else {
                    client.send_error_response(
                        request.id,
                        anyhow!("Document not found").to_lsp_error(),
                    )?;
                }
                Ok(())
            }
            _ => {
                tracing::debug!(
                    "Unhandled request method: {} (not supported in diagnostics-only mode)",
                    request.method
                );
                client.send_error_response(
                    request.id,
                    anyhow!("Method not supported - this is a diagnostics-only LSP server")
                        .to_lsp_error_with_code(-32601),
                )?;
                Ok(())
            }
        }
    }

    /// Handle a notification from the client
    fn handle_notification(
        notification: Notification,
        session: &mut Session,
        task_sender: &channel::Sender<Task>,
    ) -> LspResult<()> {
        tracing::debug!("Handling notification: {}", notification.method);
        match LspNotificationMethod::from(notification.method.as_str()) {
            types::ExitNotification::METHOD => {
                if session.is_shutdown_requested() {
                    tracing::info!("Clean shutdown requested");
                } else {
                    tracing::warn!("Exit without shutdown - this is a protocol violation");
                }
                std::process::exit(0);
            }
            types::DidOpenTextDocumentNotification::METHOD => {
                let params: types::DidOpenTextDocumentParams =
                    serde_json::from_value(notification.params)?;

                tracing::debug!("Document opened: {}", params.text_document.uri);

                let document =
                    TextDocument::new(params.text_document.text, params.text_document.version)
                        .with_language_id(&params.text_document.language_id.to_string());

                session.open_document(params.text_document.uri.clone(), document);

                // Check and notify about config file location (once per session, only if not in CWD)
                if let Ok(file_path) = params.text_document.uri.to_file_path() {
                    session.check_and_notify_config(&file_path);
                }

                // Lint
                if let Some(snapshot) = session.take_snapshot(params.text_document.uri) {
                    task_sender.send(Task::LintDocument {
                        snapshot: Box::new(snapshot),
                        client: session.client().clone(),
                    })?;
                }
                Ok(())
            }
            types::DidChangeTextDocumentNotification::METHOD => {
                let params: types::DidChangeTextDocumentParams =
                    serde_json::from_value(notification.params)?;

                tracing::debug!(
                    "Document changed: {}",
                    params.text_document.text_document_identifier.uri
                );

                session.update_document(
                    params.text_document.text_document_identifier.uri.clone(),
                    params.content_changes,
                    params.text_document.version,
                )?;

                // Don't trigger linting on every change, only on save
                Ok(())
            }
            types::DidCloseTextDocumentNotification::METHOD => {
                let params: types::DidCloseTextDocumentParams =
                    serde_json::from_value(notification.params)?;

                session.close_document(params.text_document.uri.clone())?;

                // Clear diagnostics for the closed document
                session
                    .client()
                    .publish_diagnostics(params.text_document.uri, vec![], None)?;
                Ok(())
            }
            types::DidSaveTextDocumentNotification::METHOD => {
                let params: types::DidSaveTextDocumentParams =
                    serde_json::from_value(notification.params)?;

                tracing::debug!("Document saved: {}", params.text_document.uri);

                if let Some(snapshot) = session.take_snapshot(params.text_document.uri) {
                    task_sender.send(Task::LintDocument {
                        snapshot: Box::new(snapshot),
                        client: session.client().clone(),
                    })?;
                }
                Ok(())
            }
            _ => {
                tracing::debug!("Unhandled notification: {}", notification.method);
                Ok(())
            }
        }
    }

    /// Worker thread that processes background tasks
    fn worker_thread(
        _id: usize,
        task_receiver: channel::Receiver<Task>,
        _event_sender: channel::Sender<Event>,
    ) {
        while let Ok(task) = task_receiver.recv() {
            match task {
                Task::LintDocument { snapshot, client } => {
                    if let Err(e) = Self::handle_lint_task(*snapshot, client) {
                        tracing::error!("Error in lint task: {}", e);
                    }
                }
                Task::HandleCodeActionRequest { snapshot, request_id, params, client } => {
                    Self::handle_code_action_request(*snapshot, request_id, *params, client);
                }
            }
        }
    }

    /// Handle linting a document and publishing diagnostics
    fn handle_lint_task(snapshot: DocumentSnapshot, client: Client) -> LspResult<()> {
        let start = Instant::now();
        let output = lint::lint_document(&snapshot)?;
        let elapsed = start.elapsed();

        tracing::debug!(
            "Linted {} in {:?}: {} diagnostics found",
            snapshot.uri(),
            elapsed,
            output.diagnostics.len()
        );

        if output.unused_fn_hidden_count > 0 {
            let _ = client.notify_unused_fn_threshold_once(output.unused_fn_hidden_count);
        }

        if !output.refreshed_packages.is_empty() {
            let pkgs = output.refreshed_packages.join(", ");
            let _ = client.show_message(
                &format!("Jarl updated its information for the following package(s): {pkgs}"),
                types::MessageType::Info,
            );
        }

        client.publish_diagnostics(
            snapshot.uri().clone(),
            output.diagnostics,
            Some(snapshot.version()),
        )?;
        Ok(())
    }

    /// Handle a code action request by providing quick fixes for diagnostics
    fn handle_code_action_request(
        snapshot: DocumentSnapshot,
        request_id: RequestId,
        params: types::CodeActionParams,
        client: Client,
    ) {
        let actions = match Self::generate_code_actions(&snapshot, &params) {
            Ok(actions) => actions,
            Err(e) => {
                // Syntax errors are expected while typing; return an empty list
                // instead of an error response to avoid noisy notifications.
                tracing::debug!("Skipping code actions due to error: {}", e);
                Vec::new()
            }
        };
        if let Err(e) = client.send_response(request_id, actions) {
            tracing::error!("Failed to send code actions: {}", e);
        }
    }

    /// Generate code actions (quick fixes) for diagnostics in the given range
    fn generate_code_actions(
        snapshot: &DocumentSnapshot,
        params: &types::CodeActionParams,
    ) -> LspResult<Vec<types::CodeActionResponse>> {
        use crate::lint::lint_document;

        // Get diagnostics with fix information
        let diagnostics = lint_document(snapshot)?.diagnostics;

        let mut actions = Vec::new();

        // Filter diagnostics that intersect with the requested range
        for diagnostic in diagnostics {
            if ranges_overlap(&diagnostic.range, &params.range) {
                // Add the regular fix action if available
                if let Some(action) = Self::diagnostic_to_code_action(&diagnostic, snapshot) {
                    actions.push(types::CodeActionResponse::CodeAction(action));
                }

                // Add jarl-ignore actions
                if let Some(action) =
                    Self::diagnostic_to_jarl_ignore_rule_action(&diagnostic, snapshot)
                {
                    actions.push(types::CodeActionResponse::CodeAction(action));
                }

                // Add chunk-level ignore action (Rmd/Qmd only)
                if let Some(action) =
                    Self::diagnostic_to_jarl_ignore_chunk_action(&diagnostic, snapshot)
                {
                    actions.push(types::CodeActionResponse::CodeAction(action));
                }
            }
        }

        Ok(actions)
    }

    /// Convert a diagnostic with fix information to a code action
    fn diagnostic_to_code_action(
        diagnostic: &types::Diagnostic,
        snapshot: &DocumentSnapshot,
    ) -> Option<types::CodeAction> {
        // Extract fix data from diagnostic (we'll store it in the data field)
        let fix_data = diagnostic.data.as_ref()?;
        let fix: crate::lint::DiagnosticFix = serde_json::from_value(fix_data.clone()).ok()?;

        if fix.edits.is_empty() {
            return None; // No fix available
        }

        // Convert byte offsets to LSP positions
        let content = snapshot.content();
        let encoding = snapshot.position_encoding();

        // A fix is all-or-nothing, and a `WorkspaceEdit` holds several edits
        // per file, so the whole fix lands as one undo step.
        let mut text_edits = Vec::with_capacity(fix.edits.len());
        for edit in &fix.edits {
            let start_pos =
                crate::lint::byte_offset_to_lsp_position(edit.start, content, encoding).ok()?;
            let end_pos =
                crate::lint::byte_offset_to_lsp_position(edit.end, content, encoding).ok()?;

            text_edits.push(types::TextEdit {
                range: types::Range::new(start_pos, end_pos),
                new_text: edit.content.clone(),
            });
        }

        // Create workspace edit with just this file's changes
        let mut changes = std::collections::HashMap::new();
        changes.insert(snapshot.uri().clone(), text_edits);

        let workspace_edit = types::WorkspaceEdit { changes: Some(changes), ..Default::default() };

        // Determine the fix kind based on safety
        let kind = if fix.is_safe {
            types::CodeActionKind::QuickFix
        } else {
            types::CodeActionKind::new("quickfix.unsafe")
        };

        Some(types::CodeAction {
            title: format!("Fix: {}", crate::lint::message_text(&diagnostic.message)),
            kind: Some(kind),
            diagnostics: Some(vec![diagnostic.clone()]),
            edit: Some(workspace_edit),
            command: None,
            is_preferred: Some(fix.is_safe),
            disabled: None,
            data: None,
            tags: None,
        })
    }

    /// Create a code action to add a jarl-ignore comment for a specific rule.
    /// Uses the hoisting infrastructure from jarl-core to find the correct insertion point.
    fn diagnostic_to_jarl_ignore_rule_action(
        diagnostic: &types::Diagnostic,
        snapshot: &DocumentSnapshot,
    ) -> Option<types::CodeAction> {
        use jarl_core::suppression_edit;

        let content = snapshot.content();

        // Extract the rule name and diagnostic byte range from the diagnostic data
        let fix_data = diagnostic.data.as_ref()?;
        let fix: crate::lint::DiagnosticFix = serde_json::from_value(fix_data.clone()).ok()?;
        let rule_name = &fix.rule_name;

        // For Rmd/Qmd files we need to locate the right chunk before computing
        // the insertion point; for plain R files we use the normal path.
        let is_rmd = snapshot
            .file_path()
            .as_deref()
            .is_some_and(jarl_core::fs::has_rmd_extension);

        let insert_point = if is_rmd {
            suppression_edit::create_suppression_edit_in_rmd(
                content,
                fix.diagnostic_start,
                fix.diagnostic_end,
                rule_name,
                "<reason>",
            )?
            .insert_point
        } else {
            // Use the core infrastructure to compute the insertion point with proper hoisting
            suppression_edit::compute_suppression_insert_point(
                content,
                fix.diagnostic_start,
                fix.diagnostic_end,
            )?
        };

        // Check if there's already a jarl-ignore comment that covers this rule
        if insert_point.line > 0
            && !insert_point.needs_leading_newline
            && let Some(prev_line_text) = Self::get_line_text(content, insert_point.line - 1)
            && let Some((_, existing_rules)) =
                suppression_edit::parse_existing_suppression(&prev_line_text)
        {
            match existing_rules {
                Some(rules) if rules.iter().any(|r| r == rule_name) => {
                    // Rule already suppressed
                    return None;
                }
                _ => {
                    // No rules or other rules - we'll add a new line
                }
            }
        }

        // Always insert a new comment line (each rule gets its own comment with its own explanation)
        let (insert_range, new_comment) = if insert_point.needs_leading_newline {
            // Inline insertion: insert right at the expression with a leading newline
            let insert_pos = crate::lint::byte_offset_to_lsp_position(
                insert_point.offset,
                content,
                snapshot.position_encoding(),
            )
            .ok()?;
            let comment = suppression_edit::format_suppression_comments(
                &[rule_name],
                "<reason>",
                &insert_point.indent,
                true,
            );
            (types::Range::new(insert_pos, insert_pos), comment)
        } else {
            // Insert new comment at line start
            let line_start_pos = types::Position::new(insert_point.line as u32, 0);
            let comment = suppression_edit::format_suppression_comments(
                &[rule_name],
                "<reason>",
                &insert_point.indent,
                false,
            );
            (types::Range::new(line_start_pos, line_start_pos), comment)
        };

        let text_edit = types::TextEdit { range: insert_range, new_text: new_comment };

        let mut changes = std::collections::HashMap::new();
        changes.insert(snapshot.uri().clone(), vec![text_edit]);

        let workspace_edit = types::WorkspaceEdit { changes: Some(changes), ..Default::default() };

        Some(types::CodeAction {
            title: format!(
                "Suppress `{}` violation with jarl-ignore comment.",
                rule_name
            ),
            kind: Some(types::CodeActionKind::QuickFix),
            diagnostics: Some(vec![diagnostic.clone()]),
            edit: Some(workspace_edit),
            command: None,
            is_preferred: Some(false),
            disabled: None,
            data: None,
            tags: None,
        })
    }

    /// Create a code action to add a `#| jarl-ignore-chunk` comment for a rule.
    ///
    /// This action is only offered for Rmd/Qmd files.  It inserts the directive
    /// at the very beginning of the chunk so it is easy to spot, and suppresses
    /// the named rule for every expression in that chunk.
    fn diagnostic_to_jarl_ignore_chunk_action(
        diagnostic: &types::Diagnostic,
        snapshot: &DocumentSnapshot,
    ) -> Option<types::CodeAction> {
        // Only meaningful for Rmd/Qmd files.
        let is_rmd = snapshot
            .file_path()
            .as_deref()
            .is_some_and(jarl_core::fs::has_rmd_extension);
        if !is_rmd {
            return None;
        }

        let content = snapshot.content();

        let fix_data = diagnostic.data.as_ref()?;
        let fix: crate::lint::DiagnosticFix = serde_json::from_value(fix_data.clone()).ok()?;
        let rule_name = &fix.rule_name;

        // Find the chunk that contains the diagnostic.
        let chunks = jarl_core::rmd::extract_r_chunks(content);
        let chunk = chunks.iter().find(|c| {
            let chunk_end = c.start_byte + c.code.len();
            fix.diagnostic_start >= c.start_byte && fix.diagnostic_start <= chunk_end
        })?;

        // Skip if this rule is already suppressed for the whole chunk.
        // Check both the legacy single-line form and the YAML-array form.
        let already_suppressed = chunk
            .code
            .contains(&format!("jarl-ignore-chunk {rule_name}"))
            || chunk.code.contains(&format!("- {rule_name}:"));
        if already_suppressed {
            return None;
        }

        // Insert at the very first byte of the chunk code (top of the chunk).
        // Use the Quarto-idiomatic YAML array form so the comment is valid YAML.
        let insert_pos = crate::lint::byte_offset_to_lsp_position(
            chunk.start_byte,
            content,
            snapshot.position_encoding(),
        )
        .ok()?;
        let new_comment = format!("#| jarl-ignore-chunk:\n#|   - {rule_name}: <reason>\n");
        let insert_range = types::Range::new(insert_pos, insert_pos);

        let text_edit = types::TextEdit { range: insert_range, new_text: new_comment };

        let mut changes = std::collections::HashMap::new();
        changes.insert(snapshot.uri().clone(), vec![text_edit]);

        let workspace_edit = types::WorkspaceEdit { changes: Some(changes), ..Default::default() };

        Some(types::CodeAction {
            title: format!("Ignore all violations of `{rule_name}` in this chunk."),
            kind: Some(types::CodeActionKind::QuickFix),
            diagnostics: Some(vec![diagnostic.clone()]),
            edit: Some(workspace_edit),
            command: None,
            is_preferred: Some(false),
            disabled: None,
            data: None,
            tags: None,
        })
    }

    /// Get the text of a specific line
    fn get_line_text(content: &str, line_number: usize) -> Option<String> {
        content.lines().nth(line_number).map(|s| s.to_string())
    }
}

/// Check if two ranges overlap
fn ranges_overlap(a: &types::Range, b: &types::Range) -> bool {
    a.start <= b.end && b.start <= a.end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::PositionEncoding;
    use crate::document::{DocumentKey, TextDocument};
    use crate::lint;
    use crate::session::DocumentSnapshot;
    use gen_lsp_types::{Position, Range, Uri};
    use lsp_server::Connection;
    use tempfile::TempDir;

    const CURSOR: &str = "<CURS>";

    /// Test environment that creates a temp directory with jarl.toml config
    struct TestEnv {
        _dir: TempDir,
        file_path: std::path::PathBuf,
    }

    impl TestEnv {
        fn new(content: &str) -> Self {
            Self::new_with_extension(content, "R")
        }

        fn new_rmd(content: &str) -> Self {
            Self::new_with_extension(content, "Rmd")
        }

        fn new_with_extension(content: &str, ext: &str) -> Self {
            let dir = TempDir::new().unwrap();
            let dir_path = dir.path();

            // Create jarl.toml with all rules enabled including opt-in rules
            std::fs::write(
                dir_path.join("jarl.toml"),
                r#"
[lint]
default-exclude = false
select = ["ALL"]
"#,
            )
            .unwrap();

            let file_path = dir_path.join(format!("test.{ext}"));
            std::fs::write(&file_path, content).unwrap();

            Self { _dir: dir, file_path }
        }

        fn create_snapshot(&self, content: &str) -> DocumentSnapshot {
            self.create_snapshot_with_encoding(content, PositionEncoding::UTF8)
        }

        fn create_snapshot_with_encoding(
            &self,
            content: &str,
            encoding: PositionEncoding,
        ) -> DocumentSnapshot {
            let uri = Uri::from_file_path(&self.file_path).unwrap();
            let key = DocumentKey::from(uri);
            let document = TextDocument::new(content.to_string(), 1);

            DocumentSnapshot::new(
                document,
                key,
                encoding,
                types::ClientCapabilities::default(),
            )
        }
    }

    /// The dispatch in `handle_request`/`handle_notification` matches the
    /// method string a client sent against these constants, so a wrong mapping
    /// would silently route every message to the catch-all arm.
    #[test]
    fn test_dispatched_methods_match_their_protocol_strings() {
        assert_eq!(types::ShutdownRequest::METHOD.as_str(), "shutdown");
        assert_eq!(
            types::CodeActionRequest::METHOD.as_str(),
            "textDocument/codeAction"
        );
        assert_eq!(types::ExitNotification::METHOD.as_str(), "exit");
        assert_eq!(
            types::DidOpenTextDocumentNotification::METHOD.as_str(),
            "textDocument/didOpen"
        );
        assert_eq!(
            types::DidChangeTextDocumentNotification::METHOD.as_str(),
            "textDocument/didChange"
        );
        assert_eq!(
            types::DidCloseTextDocumentNotification::METHOD.as_str(),
            "textDocument/didClose"
        );
        assert_eq!(
            types::DidSaveTextDocumentNotification::METHOD.as_str(),
            "textDocument/didSave"
        );

        // The scrutinee is built with `from`, so it has to round-trip back to
        // the same variant the arms are written against.
        assert_eq!(
            LspRequestMethod::from("textDocument/codeAction"),
            types::CodeActionRequest::METHOD
        );
        assert_eq!(
            LspNotificationMethod::from("textDocument/didSave"),
            types::DidSaveTextDocumentNotification::METHOD
        );
        assert!(matches!(
            LspRequestMethod::from("textDocument/hover"),
            LspRequestMethod::TextDocumentHover
        ));
    }

    #[test]
    fn test_code_action_kinds_serialize_to_protocol_strings() {
        // The unsafe kind is a custom value, and code actions go out wrapped in
        // an untagged response enum.
        assert_eq!(
            serde_json::to_value(types::CodeActionKind::QuickFix).unwrap(),
            "quickfix"
        );
        assert_eq!(
            serde_json::to_value(types::CodeActionKind::new("quickfix.unsafe")).unwrap(),
            "quickfix.unsafe"
        );

        let action = types::CodeActionResponse::CodeAction(types::CodeAction {
            title: "Fix: something".to_string(),
            kind: Some(types::CodeActionKind::QuickFix),
            diagnostics: None,
            is_preferred: Some(true),
            disabled: None,
            edit: None,
            command: None,
            data: None,
            tags: None,
        });
        let json = serde_json::to_value(action).unwrap();
        assert_eq!(json["title"], "Fix: something");
        assert_eq!(json["kind"], "quickfix");
    }

    #[test]
    fn test_did_change_params_carry_uri_and_version() {
        // `uri` lives on a flattened identifier struct, and the content changes
        // are an untagged enum.
        let params: types::DidChangeTextDocumentParams =
            serde_json::from_value(serde_json::json!({
                "textDocument": { "uri": "file:///test.R", "version": 4 },
                "contentChanges": [{
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": 0, "character": 1 }
                    },
                    "text": "x"
                }]
            }))
            .unwrap();

        assert_eq!(
            params.text_document.text_document_identifier.uri.as_str(),
            "file:///test.R"
        );
        assert_eq!(params.text_document.version, 4);
        assert_eq!(params.content_changes.len(), 1);
    }

    #[test]
    fn test_did_open_params_carry_language_id() {
        // `language_id` is a `LanguageKind` enum now, and the document stores
        // its string form.
        let params: types::DidOpenTextDocumentParams = serde_json::from_value(serde_json::json!({
            "textDocument": {
                "uri": "file:///test.R",
                "languageId": "r",
                "version": 1,
                "text": "x <- 1\n"
            }
        }))
        .unwrap();

        let document = TextDocument::new(params.text_document.text, params.text_document.version)
            .with_language_id(&params.text_document.language_id.to_string());

        assert_eq!(document.language_id(), Some("r"));
    }

    // =========================================================================
    // Notification handling: linting on open
    // =========================================================================

    /// A session wired to the two channels `handle_notification` writes to: the
    /// task queue holding background lint work, and the messages going out to
    /// the client.
    struct NotificationEnv {
        env: TestEnv,
        session: Session,
        task_sender: channel::Sender<Task>,
        tasks: channel::Receiver<Task>,
        messages: channel::Receiver<Message>,
    }

    impl NotificationEnv {
        /// Set up a session for a file whose on-disk content is `content`.
        fn new(content: &str) -> Self {
            let env = TestEnv::new(content);
            let (message_sender, messages) = channel::unbounded();
            let client = Client::new(message_sender);
            let session = Session::new(
                types::ClientCapabilities::default(),
                PositionEncoding::UTF8,
                vec![],
                client,
            );
            let (task_sender, tasks) = channel::unbounded();

            Self { env, session, task_sender, tasks, messages }
        }

        fn uri(&self) -> Uri {
            Uri::from_file_path(&self.env.file_path).unwrap()
        }

        fn notify(&mut self, method: &str, params: serde_json::Value) {
            let notification = Notification { method: method.to_string(), params };
            Server::handle_notification(notification, &mut self.session, &self.task_sender)
                .unwrap();
        }

        /// Open the document with `text` as the editor buffer, which may differ
        /// from what is on disk.
        fn did_open(&mut self, text: &str, version: i32) {
            let uri = self.uri();
            self.notify(
                types::DidOpenTextDocumentNotification::METHOD.as_str(),
                serde_json::json!({
                    "textDocument": {
                        "uri": uri.as_str(),
                        "languageId": "r",
                        "version": version,
                        "text": text,
                    }
                }),
            );
        }

        /// Replace the whole buffer. The server only accepts incremental
        /// changes, so this is sent as one edit spanning the current content.
        fn did_change(&mut self, text: &str, version: i32) {
            let uri = self.uri();
            let content = self
                .session
                .get_document(&uri)
                .expect("document is open")
                .content()
                .to_string();
            let end = offset_to_position(&content, content.len());

            self.notify(
                types::DidChangeTextDocumentNotification::METHOD.as_str(),
                serde_json::json!({
                    "textDocument": { "uri": uri.as_str(), "version": version },
                    "contentChanges": [{
                        "range": {
                            "start": { "line": 0, "character": 0 },
                            "end": { "line": end.line, "character": end.character },
                        },
                        "text": text,
                    }],
                }),
            );
        }

        fn did_save(&mut self) {
            let uri = self.uri();
            self.notify(
                types::DidSaveTextDocumentNotification::METHOD.as_str(),
                serde_json::json!({ "textDocument": { "uri": uri.as_str() } }),
            );
        }

        /// The single lint task that was queued, panicking if there is none or
        /// if more than one was queued.
        fn only_lint_task(&self) -> DocumentSnapshot {
            let snapshot = match self.tasks.try_recv() {
                Ok(Task::LintDocument { snapshot, .. }) => *snapshot,
                Ok(_) => panic!("expected a lint task"),
                Err(_) => panic!("no task was queued"),
            };
            assert!(
                self.tasks.try_recv().is_err(),
                "expected exactly one queued task"
            );
            snapshot
        }

        /// Run the queued lint task the way a worker thread would, and return
        /// the diagnostics it published.
        fn run_only_lint_task(&self) -> types::PublishDiagnosticsParams {
            let snapshot = self.only_lint_task();
            Server::handle_lint_task(snapshot, self.session.client().clone()).unwrap();
            self.published_diagnostics()
        }

        /// The next `publishDiagnostics` the client received. Other messages
        /// (e.g. the config-location notice) are skipped.
        fn published_diagnostics(&self) -> types::PublishDiagnosticsParams {
            while let Ok(message) = self.messages.try_recv() {
                if let Message::Notification(notification) = message
                    && notification.method == types::PublishDiagnosticsNotification::METHOD.as_str()
                {
                    return serde_json::from_value(notification.params).unwrap();
                }
            }
            panic!("no diagnostics were published");
        }
    }

    #[test]
    fn test_did_open_queues_a_lint_of_the_opened_document() {
        let mut env = NotificationEnv::new("any(is.na(x))\n");
        env.did_open("any(is.na(x))\n", 1);

        let snapshot = env.only_lint_task();
        assert_eq!(snapshot.uri(), &env.uri());
        assert_eq!(snapshot.content(), "any(is.na(x))\n");
        assert_eq!(snapshot.version(), 1);
    }

    #[test]
    fn test_did_open_publishes_diagnostics_for_the_opened_document() {
        let mut env = NotificationEnv::new("any(is.na(x))\n");
        env.did_open("any(is.na(x))\n", 1);

        let published = env.run_only_lint_task();
        assert_eq!(published.uri, env.uri());
        assert_eq!(published.version, Some(1));
        assert!(
            published
                .diagnostics
                .iter()
                .any(|d| d.code == Some(types::Code::String("any_is_na".to_string()))),
            "expected an any_is_na diagnostic, got {:?}",
            published.diagnostics
        );
    }

    #[test]
    fn test_did_open_publishes_empty_diagnostics_for_a_clean_document() {
        // A clean file still gets a publish, otherwise a client holding stale
        // diagnostics from a previous session would keep showing them.
        let mut env = NotificationEnv::new("anyNA(x)\n");
        env.did_open("anyNA(x)\n", 1);

        let published = env.run_only_lint_task();
        assert_eq!(published.uri, env.uri());
        assert!(
            published.diagnostics.is_empty(),
            "expected no diagnostics, got {:?}",
            published.diagnostics
        );
    }

    #[test]
    fn test_did_open_lints_the_editor_buffer_not_the_file_on_disk() {
        // The buffer can already be dirty when the document is opened (e.g. an
        // editor restoring unsaved changes).
        let mut env = NotificationEnv::new("anyNA(x)\n");
        env.did_open("any(is.na(x))\n", 3);

        let published = env.run_only_lint_task();
        assert_eq!(published.version, Some(3));
        assert!(
            !published.diagnostics.is_empty(),
            "the dirty buffer should be linted, not the clean file on disk"
        );
    }

    #[test]
    fn test_did_change_does_not_queue_a_lint() {
        // Linting happens on open and on save only, so that diagnostics don't
        // flicker on partial code while typing.
        let mut env = NotificationEnv::new("anyNA(x)\n");
        env.did_open("anyNA(x)\n", 1);
        let _ = env.only_lint_task();

        env.did_change("any(is.na(x))\n", 2);

        assert!(
            env.tasks.try_recv().is_err(),
            "a change should not queue a lint"
        );
    }

    #[test]
    fn test_did_save_queues_a_lint_of_the_current_buffer() {
        let mut env = NotificationEnv::new("anyNA(x)\n");
        env.did_open("anyNA(x)\n", 1);
        let _ = env.only_lint_task();

        env.did_change("any(is.na(x))\n", 2);
        env.did_save();

        let snapshot = env.only_lint_task();
        assert_eq!(snapshot.content(), "any(is.na(x))\n");
        assert_eq!(snapshot.version(), 2);
    }

    #[test]
    fn test_did_close_clears_diagnostics_without_queueing_a_lint() {
        let mut env = NotificationEnv::new("any(is.na(x))\n");
        env.did_open("any(is.na(x))\n", 1);
        let _ = env.only_lint_task();

        let uri = env.uri();
        env.notify(
            types::DidCloseTextDocumentNotification::METHOD.as_str(),
            serde_json::json!({ "textDocument": { "uri": uri.as_str() } }),
        );

        assert!(
            env.tasks.try_recv().is_err(),
            "closing a document should not queue a lint"
        );
        let published = env.published_diagnostics();
        assert_eq!(published.uri, uri);
        assert!(published.diagnostics.is_empty());
    }

    #[test]
    fn test_did_open_with_syntax_error_publishes_no_empty_file_diagnostic() {
        let mut env = NotificationEnv::new("1 +\n");
        env.did_open("1 +\n", 1);

        let published = env.run_only_lint_task();
        assert_eq!(published.uri, env.uri());
        assert_eq!(published.version, Some(1));
        assert!(
            published.diagnostics.is_empty(),
            "expected no diagnostics for syntax error, got {:?}",
            published.diagnostics
        );
    }

    #[test]
    fn test_did_save_with_syntax_error_clears_stale_empty_file_diagnostic() {
        let mut env = NotificationEnv::new("");
        env.did_open("", 1);

        let initial = env.run_only_lint_task();
        assert!(
            initial
                .diagnostics
                .iter()
                .any(|d| d.code == Some(types::Code::String("empty_file".to_string()))),
            "expected initial empty_file diagnostic, got {:?}",
            initial.diagnostics
        );

        env.did_change("1 +\n", 2);
        env.did_save();

        let updated = env.run_only_lint_task();
        assert_eq!(updated.version, Some(2));
        assert!(
            updated.diagnostics.is_empty(),
            "saving syntax error must clear stale empty_file diagnostic, got {:?}",
            updated.diagnostics
        );
    }

    fn create_test_snapshot(content: &str) -> DocumentSnapshot {
        let uri = Uri::parse("file:///test.R").unwrap();
        let key = DocumentKey::from(uri);
        let document = TextDocument::new(content.to_string(), 1);

        DocumentSnapshot::new(
            document,
            key,
            PositionEncoding::UTF8,
            types::ClientCapabilities::default(),
        )
    }

    /// Convert byte offset to LSP position
    fn offset_to_position(content: &str, offset: usize) -> Position {
        let mut line = 0;
        let mut col = 0;
        for (i, ch) in content.char_indices() {
            if i == offset {
                return Position::new(line, col);
            }
            if ch == '\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
        Position::new(line, col)
    }

    /// Convert LSP Position to byte offset
    fn position_to_offset(content: &str, position: Position) -> usize {
        let mut offset = 0;
        let mut current_line = 0;

        for line in content.lines() {
            if current_line == position.line {
                return offset + position.character as usize;
            }
            offset += line.len() + 1;
            current_line += 1;
        }

        if current_line == position.line {
            offset + position.character as usize
        } else {
            content.len()
        }
    }

    /// Check if a position is within a range
    fn position_in_range(pos: Position, range: &Range) -> bool {
        if pos.line < range.start.line || pos.line > range.end.line {
            return false;
        }
        if pos.line == range.start.line && pos.character < range.start.character {
            return false;
        }
        if pos.line == range.end.line && pos.character > range.end.character {
            return false;
        }
        true
    }

    /// Apply a quick fix at the cursor position by running the actual linter.
    fn apply_fix_at_cursor(source_with_cursor: &str) -> Option<String> {
        let cursor_pos = source_with_cursor.find(CURSOR)?;
        let content = source_with_cursor.replace(CURSOR, "");

        let env = TestEnv::new(&content);
        let snapshot = env.create_snapshot(&content);

        // Run the linter to get real diagnostics
        let diagnostics = lint::lint_document(&snapshot).ok()?.diagnostics;

        // Find the diagnostic at cursor position
        let cursor_lsp_pos = offset_to_position(&content, cursor_pos);
        let diagnostic = diagnostics
            .iter()
            .find(|d| position_in_range(cursor_lsp_pos, &d.range))?;

        // Get the code action
        let action = Server::diagnostic_to_code_action(diagnostic, &snapshot)?;
        let edit = action.edit?;
        let changes = edit.changes?;
        let text_edits = changes.values().next()?;

        // Apply edits
        let mut result = content.clone();
        for text_edit in text_edits.iter().rev() {
            let start = position_to_offset(&result, text_edit.range.start);
            let end = position_to_offset(&result, text_edit.range.end);
            result.replace_range(start..end, &text_edit.new_text);
        }

        Some(result)
    }

    /// Apply a jarl-ignore action at the cursor position by running the actual linter.
    fn apply_jarl_ignore_at_cursor(source_with_cursor: &str) -> Option<String> {
        apply_jarl_ignore_at_cursor_with_encoding(source_with_cursor, PositionEncoding::UTF8)
    }

    /// Apply a jarl-ignore action using the given LSP position encoding.
    fn apply_jarl_ignore_at_cursor_with_encoding(
        source_with_cursor: &str,
        encoding: PositionEncoding,
    ) -> Option<String> {
        apply_jarl_ignore_at_cursor_with_encoding_and_extension(source_with_cursor, encoding, "R")
    }

    /// Apply a jarl-ignore action for a file with the given extension.
    fn apply_jarl_ignore_at_cursor_with_encoding_and_extension(
        source_with_cursor: &str,
        encoding: PositionEncoding,
        extension: &str,
    ) -> Option<String> {
        let cursor_pos = source_with_cursor.find(CURSOR)?;
        let content = source_with_cursor.replace(CURSOR, "");

        let env = TestEnv::new_with_extension(&content, extension);
        let snapshot = env.create_snapshot_with_encoding(&content, encoding);

        // Run the linter to get real diagnostics
        let diagnostics = lint::lint_document(&snapshot).ok()?.diagnostics;

        // Find the diagnostic at cursor position
        let cursor_lsp_pos = snapshot.offset_to_position(cursor_pos).ok()?;
        let diagnostic = diagnostics
            .iter()
            .find(|d| position_in_range(cursor_lsp_pos, &d.range))?;

        // Get the jarl-ignore action
        let action = Server::diagnostic_to_jarl_ignore_rule_action(diagnostic, &snapshot)?;
        let edit = action.edit?;
        let changes = edit.changes?;
        let text_edits = changes.values().next()?;

        // Apply edits
        let mut result = content.clone();
        for text_edit in text_edits.iter().rev() {
            let start = snapshot.position_to_offset(text_edit.range.start).ok()?;
            let end = snapshot.position_to_offset(text_edit.range.end).ok()?;
            result.replace_range(start..end, &text_edit.new_text);
        }

        Some(result)
    }

    /// Apply a jarl-ignore-chunk action at the cursor position for an Rmd file.
    fn apply_jarl_ignore_chunk_at_cursor(source_with_cursor: &str) -> Option<String> {
        let cursor_pos = source_with_cursor.find(CURSOR)?;
        let content = source_with_cursor.replace(CURSOR, "");

        let env = TestEnv::new_rmd(&content);
        let snapshot = env.create_snapshot(&content);

        // Run the linter to get real diagnostics
        let diagnostics = lint::lint_document(&snapshot).ok()?.diagnostics;

        // Find the diagnostic at cursor position
        let cursor_lsp_pos = offset_to_position(&content, cursor_pos);
        let diagnostic = diagnostics
            .iter()
            .find(|d| position_in_range(cursor_lsp_pos, &d.range))?;

        // Get the chunk-ignore action
        let action = Server::diagnostic_to_jarl_ignore_chunk_action(diagnostic, &snapshot)?;
        let edit = action.edit?;
        let changes = edit.changes?;
        let text_edits = changes.values().next()?;

        // Apply edits
        let mut result = content.clone();
        for text_edit in text_edits.iter().rev() {
            let start = position_to_offset(&result, text_edit.range.start);
            let end = position_to_offset(&result, text_edit.range.end);
            result.replace_range(start..end, &text_edit.new_text);
        }

        Some(result)
    }

    // =========================================================================
    // Server creation test
    // =========================================================================

    #[test]
    fn test_server_creation() {
        let (connection, _io_threads) = Connection::memory();
        let worker_threads = NonZeroUsize::new(1).unwrap();

        let result = Server::new(worker_threads, connection);
        assert!(result.is_ok());
    }

    // =========================================================================
    // Quick fix snapshot tests (using real linter)
    // =========================================================================

    #[test]
    fn test_fix_one_violation() {
        let result = apply_fix_at_cursor(r#"<CURS>any(is.na(x))"#).unwrap();

        insta::assert_snapshot!(result, @"anyNA(x)");
    }

    #[test]
    fn test_one_of_multiple_violations() {
        let result = apply_fix_at_cursor(
            r#"x = 1
<CURS>x = 2
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"
        x = 1
        x <- 2
        ");
    }

    #[test]
    fn test_fix_multiline_violation() {
        let result = apply_fix_at_cursor(
            r#"any(
            <CURS>duplicated(x)
            )"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"anyDuplicated(x) > 0");
    }

    #[test]
    fn test_fix_no_action_without_fix_data() {
        let snapshot = create_test_snapshot("class(x) == \"foo\"\n");

        let diagnostic = types::Diagnostic {
            range: Range::new(Position::new(0, 0), Position::new(0, 16)),
            severity: Some(types::DiagnosticSeverity::Warning),
            code: None,
            code_description: None,
            source: Some("jarl".to_string()),
            message: types::Message::String("Use inherits()".to_string()),
            related_information: None,
            tags: None,
            data: None,
        };

        let result = Server::diagnostic_to_code_action(&diagnostic, &snapshot);
        assert!(result.is_none());
    }

    #[test]
    fn test_code_action_edit_wire_format() {
        let snapshot = create_test_snapshot("any(duplicated(x))\n");

        let fix = lint::DiagnosticFix {
            edits: vec![lint::DiagnosticEdit {
                content: "anyDuplicated(x) > 0".to_string(),
                start: 0,
                end: 18,
            }],
            is_safe: false,
            rule_name: "any_duplicated".to_string(),
            diagnostic_start: 0,
            diagnostic_end: 18,
        };

        let diagnostic = types::Diagnostic {
            range: Range::new(Position::new(0, 0), Position::new(0, 18)),
            severity: Some(types::DiagnosticSeverity::Warning),
            code: Some(types::Code::String("any_duplicated".to_string())),
            code_description: None,
            source: Some(crate::DIAGNOSTIC_SOURCE.to_string()),
            message: types::Message::String("Use anyDuplicated()".to_string()),
            related_information: None,
            tags: None,
            data: Some(serde_json::to_value(fix).unwrap()),
        };

        let action = Server::diagnostic_to_code_action(&diagnostic, &snapshot).unwrap();
        let json = serde_json::to_value(action).unwrap();

        // An unsafe fix is offered under a custom kind.
        assert_eq!(json["kind"], "quickfix.unsafe");
        assert_eq!(json["isPreferred"], false);

        // `changes` is a map keyed by `Uri`, which has to become a JSON object
        // keyed by the URI string.
        let edits = &json["edit"]["changes"]["file:///test.R"];
        assert_eq!(edits[0]["newText"], "anyDuplicated(x) > 0");
        assert_eq!(edits[0]["range"]["start"]["character"], 0);
        assert_eq!(edits[0]["range"]["end"]["character"], 18);
    }

    // =========================================================================
    // Nolint rule snapshot tests (using real linter)
    // =========================================================================

    #[test]
    fn test_suppression_insert_new_comment() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
<CURS>any(is.na(x))
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore any_is_na: <reason>
        any(is.na(x))
        ");
    }

    #[test]
    fn test_suppression_insert_new_comment_nested_violation() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- foo(<CURS>any(is.na(x)))
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore any_is_na: <reason>
        x <- foo(any(is.na(x)))
        ");
    }

    #[test]
    fn test_suppression_insert_new_comment_in_rmd_and_qmd_chunk() {
        let source = concat!(
            "---\n",
            "title: \"Demo\"\n",
            "output: html_document\n",
            "---\n",
            "\n",
            "Introductory text.\n",
            "\n",
            "```{r}\n",
            "x <- 1\n",
            "<CURS>any(is.na(x))\n",
            "```\n",
        );
        let expected = concat!(
            "---\n",
            "title: \"Demo\"\n",
            "output: html_document\n",
            "---\n",
            "\n",
            "Introductory text.\n",
            "\n",
            "```{r}\n",
            "x <- 1\n",
            "# jarl-ignore any_is_na: <reason>\n",
            "any(is.na(x))\n",
            "```\n",
        );

        for extension in ["Rmd", "qmd"] {
            let result = apply_jarl_ignore_at_cursor_with_encoding_and_extension(
                source,
                PositionEncoding::UTF8,
                extension,
            )
            .unwrap();
            assert_eq!(result, expected, "unexpected insertion for .{extension}");
        }
    }

    #[test]
    fn test_suppression_insert_new_comment_between_violations() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x = 1
<CURS>x = 2
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        x = 1
        # jarl-ignore assignment: <reason>
        x = 2
        ");
    }

    #[test]
    fn test_suppression_adds_new_line_for_different_rule() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
# jarl-ignore foo: some reason
<CURS>x = 1
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore foo: some reason
        # jarl-ignore assignment: <reason>
        x = 1
        ");
    }

    #[test]
    fn test_suppression_with_indentation() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
f <- function() {
  <CURS>x = 1
}
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        f <- function() {
          # jarl-ignore assignment: <reason>
          x = 1
        }
        ");
    }

    #[test]
    fn test_suppression_with_function_definition() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
f <- function(a = <CURS>any(is.na(x))) {
  1
}
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        f <- function(
                      # jarl-ignore any_is_na: <reason>
                      a = any(is.na(x))) {
          1
        }
        ");

        let result = apply_jarl_ignore_at_cursor(
            r#"
f <- function(
    a = <CURS>any(is.na(x))
) {
  1
}
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        f <- function(
            # jarl-ignore any_is_na: <reason>
            a = any(is.na(x))
        ) {
          1
        }
        ");
    }

    #[test]
    fn test_insert_suppression_with_square_bracket() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- foo[<CURS>any(is.na(x))]
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore any_is_na: <reason>
        x <- foo[any(is.na(x))]
        ");

        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- foo[
    <CURS>any(is.na(x))
]"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        x <- foo[
            # jarl-ignore any_is_na: <reason>
            any(is.na(x))
        ]
        ");
    }

    #[test]
    fn test_insert_suppression_with_double_square_bracket() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- foo[[<CURS>any(is.na(x))]]
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore any_is_na: <reason>
        x <- foo[[any(is.na(x))]]
        ");

        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- foo[[
    <CURS>any(is.na(x))
]]"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        x <- foo[[
            # jarl-ignore any_is_na: <reason>
            any(is.na(x))
        ]]
        ");
    }

    #[test]
    fn test_insert_suppression_with_unary_expr() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- ~ <CURS>any(is.na(x))
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore any_is_na: <reason>
        x <- ~ any(is.na(x))
        ");

        let result = apply_jarl_ignore_at_cursor(
            r#"
x <- ~
    <CURS>any(is.na(x))
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        x <- ~
            # jarl-ignore any_is_na: <reason>
            any(is.na(x))
        ");
    }

    #[test]
    fn test_insert_suppression_with_if_condition() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
if (x) {
  x = 1
} else if (<CURS>x <- 2) {
  x = 1
}
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        if (x) {
          x = 1
        } else if (
                   # jarl-ignore implicit_assignment: <reason>
                   x <- 2) {
          x = 1
        }
        ");
    }

    #[test]
    fn test_no_hoisting_higher_than_if_body() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
if (x) {
  <CURS>any(is.na(x))
}
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        if (x) {
          # jarl-ignore any_is_na: <reason>
          any(is.na(x))
        }
        ");
    }

    #[test]
    fn test_insert_suppression_with_for_loop() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
for (<CURS>x in x) {
    print(1)
}
    "#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore for_loop_index: <reason>
        for (x in x) {
            print(1)
        }
        ");
    }

    #[test]
    fn test_no_hoisting_higher_than_for_body() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
for (x in y) {
    <CURS>any(is.na(x))
}
    "#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        for (x in y) {
            # jarl-ignore any_is_na: <reason>
            any(is.na(x))
        }
        ");
    }

    #[test]
    fn test_insert_suppression_with_while_loop() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
while (<CURS>TRUE) {
    print(1)
}
    "#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore repeat: <reason>
        while (TRUE) {
            print(1)
        }
        ");
    }

    #[test]
    fn test_no_hoisting_higher_than_while_body() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
while (x > y) {
    <CURS>any(is.na(x))
}
    "#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        while (x > y) {
            # jarl-ignore any_is_na: <reason>
            any(is.na(x))
        }
        ");
    }

    #[test]
    fn test_insert_suppression_with_pipe() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
x |>
  foo() |>
  download.file(mode = 'w')<CURS> |>
  bar()
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        x |>
          foo() |>
          # jarl-ignore download_file: <reason>
          download.file(mode = 'w') |>
          bar()
        ");
    }

    #[test]
    fn test_suppression_no_duplicate_rule() {
        let result = apply_jarl_ignore_at_cursor(
            r#"
# jarl-ignore any_is_na: already suppressed
<CURS>any(is.na(x))
"#,
        );

        assert!(result.is_none());
    }

    #[test]
    fn test_suppression_with_invalid_blanket_above() {
        // "# jarl-ignore" without a rule name is invalid, so we should still insert a new comment
        let result = apply_jarl_ignore_at_cursor(
            r#"
# jarl-ignore
<CURS>x = 1
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"

        # jarl-ignore
        # jarl-ignore assignment: <reason>
        x = 1
        ");
    }

    // =========================================================================
    // Unicode suppression action tests
    // =========================================================================

    #[test]
    fn test_suppression_quickfix_applies_at_utf16_position() {
        let result = apply_jarl_ignore_at_cursor_with_encoding(
            "赋值 <- 1;<CURS>any(is.na(y))\n",
            PositionEncoding::UTF16,
        )
        .expect("suppress quickfix");

        insta::assert_snapshot!(result, @"
        赋值 <- 1;
                    # jarl-ignore any_is_na: <reason>
                    any(is.na(y))
        ");
    }

    // =========================================================================
    // jarl-ignore-chunk action tests (Rmd/Qmd only)
    // =========================================================================

    #[test]
    fn test_ignore_chunk_action_inserts_at_top_of_chunk() {
        // Directive is inserted at the very first line of the chunk.
        let result =
            apply_jarl_ignore_chunk_at_cursor("```{r}\n<CURS>any(is.na(x))\n```\n").unwrap();

        insta::assert_snapshot!(result, @"
        ```{r}
        #| jarl-ignore-chunk:
        #|   - any_is_na: <reason>
        any(is.na(x))
        ```
        ");
    }

    #[test]
    fn test_ignore_chunk_action_inserts_at_top_even_when_cursor_is_mid_chunk() {
        // Even if the cursor (violation) is on the second expression, the
        // directive is still prepended at the very first line of the chunk.
        let result = apply_jarl_ignore_chunk_at_cursor(concat!(
            "```{r}\n",
            "x <- 1\n",
            "<CURS>any(is.na(x))\n",
            "```\n",
        ))
        .unwrap();

        insta::assert_snapshot!(result, @"
        ```{r}
        #| jarl-ignore-chunk:
        #|   - any_is_na: <reason>
        x <- 1
        any(is.na(x))
        ```
        ");
    }

    #[test]
    fn test_ignore_chunk_action_not_offered_for_plain_r_files() {
        // For plain .R files the action must return None.
        let content = "any(is.na(x))\n";
        let env = TestEnv::new(content);
        let snapshot = env.create_snapshot(content);

        let diagnostics = lint::lint_document(&snapshot).unwrap().diagnostics;
        let diagnostic = diagnostics
            .iter()
            .find(|d| {
                d.data
                    .as_ref()
                    .and_then(|v| v.get("rule_name"))
                    .and_then(|r| r.as_str())
                    == Some("any_is_na")
            })
            .unwrap();

        assert!(
            Server::diagnostic_to_jarl_ignore_chunk_action(diagnostic, &snapshot).is_none(),
            "chunk action must not be offered for plain .R files"
        );
    }

    #[test]
    fn test_ignore_chunk_action_skipped_when_already_suppressed() {
        // If the chunk already contains a YAML array suppression for any_is_na,
        // lint_document must return no any_is_na diagnostic.
        let content = concat!(
            "```{r}\n",
            "#| jarl-ignore-chunk:\n",
            "#|   - any_is_na: existing reason\n",
            "any(is.na(x))\n",
            "```\n",
        );
        let env = TestEnv::new_rmd(content);
        let snapshot = env.create_snapshot(content);
        let diagnostics = lint::lint_document(&snapshot).unwrap().diagnostics;
        let any_is_na_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| {
                d.data
                    .as_ref()
                    .and_then(|v| v.get("rule_name"))
                    .and_then(|r| r.as_str())
                    == Some("any_is_na")
            })
            .collect();
        assert!(
            any_is_na_diags.is_empty(),
            "suppressed any_is_na should produce no diagnostic"
        );
    }

    #[test]
    fn test_ignore_chunk_action_skipped_when_already_suppressed_yaml_array() {
        // Same as above but using the YAML-array form inserted by the LSP.
        let content = concat!(
            "```{r}\n",
            "#| jarl-ignore-chunk:\n",
            "#|   - any_is_na: existing reason\n",
            "any(is.na(x))\n",
            "```\n",
        );
        let env = TestEnv::new_rmd(content);
        let snapshot = env.create_snapshot(content);
        let diagnostics = lint::lint_document(&snapshot).unwrap().diagnostics;
        let any_is_na_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| {
                d.data
                    .as_ref()
                    .and_then(|v| v.get("rule_name"))
                    .and_then(|r| r.as_str())
                    == Some("any_is_na")
            })
            .collect();
        assert!(
            any_is_na_diags.is_empty(),
            "YAML-array form should suppress any_is_na"
        );
    }

    // =========================================================================
    // Action properties tests (non-snapshot)
    // =========================================================================

    #[test]
    fn test_fix_action_properties() {
        let content = "x = 1\n";
        let env = TestEnv::new(content);
        let snapshot = env.create_snapshot(content);

        let diagnostics = lint::lint_document(&snapshot).unwrap().diagnostics;
        let diagnostic = diagnostics.first().unwrap();

        let action = Server::diagnostic_to_code_action(diagnostic, &snapshot).unwrap();

        assert!(action.title.starts_with("Fix:"));
        assert_eq!(action.kind, Some(types::CodeActionKind::QuickFix));
        assert!(action.is_preferred.unwrap_or(false));
    }

    #[test]
    fn test_suppression_action_properties() {
        let content = "x = 1\n";
        let env = TestEnv::new(content);
        let snapshot = env.create_snapshot(content);

        let diagnostics = lint::lint_document(&snapshot).unwrap().diagnostics;
        let diagnostic = diagnostics.first().unwrap();

        let action = Server::diagnostic_to_jarl_ignore_rule_action(diagnostic, &snapshot).unwrap();

        assert!(action.title.contains("assignment"));
        assert!(action.title.contains("jarl-ignore"));
        assert_eq!(action.kind, Some(types::CodeActionKind::QuickFix));
        assert!(!action.is_preferred.unwrap_or(true));
    }

    // =========================================================================
    // Unicode tests (using real linter)
    // =========================================================================

    #[test]
    fn test_fix_unicode_accent() {
        let result = apply_fix_at_cursor(
            r#"<CURS>héllo = 1
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"héllo <- 1");
    }

    #[test]
    fn test_fix_unicode_chinese() {
        let result = apply_fix_at_cursor(
            r#"<CURS>数据 = 2
"#,
        )
        .unwrap();

        insta::assert_snapshot!(result, @"数据 <- 2");
    }

    // =========================================================================
    // Utility function tests
    // =========================================================================

    #[test]
    fn test_ranges_overlap() {
        let range1 = Range::new(Position::new(0, 0), Position::new(0, 5));
        let range2 = Range::new(Position::new(0, 3), Position::new(0, 8));
        let range3 = Range::new(Position::new(0, 6), Position::new(0, 10));
        let range4 = Range::new(Position::new(1, 0), Position::new(1, 5));

        assert!(ranges_overlap(&range1, &range2));
        assert!(ranges_overlap(&range2, &range1));
        assert!(!ranges_overlap(&range1, &range3));
        assert!(!ranges_overlap(&range3, &range1));
        assert!(!ranges_overlap(&range1, &range4));
        assert!(ranges_overlap(&range1, &range1));
    }
}
