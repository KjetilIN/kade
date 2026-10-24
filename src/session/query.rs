//! Runs the SQL the user submits on the project page: splits it into
//! statements, asks before running risky ones (#90), runs them in order and
//! keeps the result for the Query tab.

use std::time::{Duration, Instant};

use dioxus::prelude::*;

use crate::db::driver::QueryError;
use crate::db::query_error::{self, FailedStatement};
use crate::db::result::{QueryOutput, QueryStats};
use crate::sql::statements::{split_statements, statements_needing_confirmation};
use crate::state::{ProjectState, ProjectStateManager, SettingsState};

/// What the Query tab shows before anything has run.
const INITIAL_MESSAGE: &str = "Run a SQL query to see results.";

/// The settings a run reads, captured when the SQL is submitted.
#[derive(Debug, Clone, Copy)]
pub struct ExecutionSettings {
    pub timeout: Duration,
    /// Rows beyond this aren't shown (the stats still count them).
    pub row_limit: usize,
}

impl ExecutionSettings {
    pub const fn from_settings(settings: &SettingsState) -> Self {
        Self {
            timeout: settings.query_timeout(),
            row_limit: settings.default_row_limit as usize,
        }
    }
}

/// A submission on hold until the user confirms the "run anyway?" dialog.
#[derive(Debug, Clone)]
pub struct PendingExecution {
    full_submission: String,
    statements: Vec<String>,
    /// The statements that need confirming: their index and why.
    pub flagged: Vec<(usize, String)>,
    settings: ExecutionSettings,
}

/// The Query tab's state for one project page.
#[derive(Clone, Copy)]
pub struct QuerySession {
    projects: Signal<ProjectStateManager>,
    /// The SQL last submitted, shown above its result.
    pub query: Signal<String>,
    pub output: Signal<QueryOutput>,
    pub stats: Signal<Option<QueryStats>>,
    /// A submission waiting for the "run anyway?" confirmation.
    pub pending: Signal<Option<PendingExecution>>,
}

pub fn use_query_session(projects: Signal<ProjectStateManager>) -> QuerySession {
    QuerySession {
        projects,
        query: use_signal(String::new),
        output: use_signal(|| QueryOutput::message(INITIAL_MESSAGE)),
        stats: use_signal(|| None),
        pending: use_signal(|| None),
    }
}

impl QuerySession {
    /// Runs `sql` against `project_id`, or holds it for confirmation when a
    /// statement in it needs one.
    pub fn submit(mut self, project_id: &str, sql: String, settings: ExecutionSettings) {
        self.query.set(sql.clone());
        let statements = split_statements(&sql);
        let flagged = statements_needing_confirmation(&statements);
        if flagged.is_empty() {
            self.execute(project_id.to_string(), sql, statements, settings);
        } else {
            self.pending.set(Some(PendingExecution {
                full_submission: sql,
                statements,
                flagged,
                settings,
            }));
        }
    }

    /// Runs the submission that was waiting for confirmation.
    pub fn confirm_pending(mut self, project_id: &str) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.execute(
            project_id.to_string(),
            pending.full_submission,
            pending.statements,
            pending.settings,
        );
    }

    pub fn cancel_pending(mut self) {
        self.pending.set(None);
    }

    fn execute(
        self,
        project_id: String,
        full_submission: String,
        statements: Vec<String>,
        settings: ExecutionSettings,
    ) {
        let Self {
            mut projects,
            mut output,
            stats,
            ..
        } = self;
        output.set(QueryOutput::message("Running query..."));

        spawn(async move {
            let project = projects.read().get_project(&project_id).cloned();
            let Some(mut project) = project else {
                output.set(QueryOutput::message("Project not found."));
                return;
            };

            let Some(rendered_output) =
                run_statements(&mut project, &full_submission, &statements, settings, stats).await
            else {
                output.set(QueryOutput::message("Nothing to run."));
                return;
            };

            projects.with_mut(|manager| manager.update_project(&project_id, project));
            output.set(rendered_output);
        });
    }
}

/// Runs every statement in order, stopping at the first failure. Returns
/// `None` only when `statements` is empty (e.g. the submission was entirely
/// a comment) — nothing to report either way. The single-statement case
/// keeps its original wording ("Query failed: ...") for both success stats
/// and error messages; a genuinely multi-statement submission gets the
/// "Statement N ..." wording instead (#78).
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here.
#[allow(clippy::future_not_send)]
async fn run_statements(
    project: &mut ProjectState,
    full_submission: &str,
    statements: &[String],
    settings: ExecutionSettings,
    mut stats: Signal<Option<QueryStats>>,
) -> Option<QueryOutput> {
    if statements.is_empty() {
        return None;
    }

    let started = Instant::now();
    let mut last_rows: Vec<sqlx::postgres::PgRow> = Vec::new();
    let mut failure: Option<(usize, QueryError)> = None;

    for (index, statement) in statements.iter().enumerate() {
        match project.query(statement, settings.timeout).await {
            Ok(rows) => last_rows = rows,
            Err(error) => {
                failure = Some((index, error));
                break;
            }
        }
    }
    let elapsed_ms = started.elapsed().as_millis();

    if let Some((index, error)) = failure {
        stats.set(None);
        // `statements` came from splitting `full_submission`, so it has a
        // statement `index`.
        let failed = FailedStatement::in_submission(full_submission, index)?;
        let classified =
            query_error::classify(&error, &failed, project.schema(), project.username());
        return Some(QueryOutput::Error(classified));
    }

    stats.set(Some(QueryStats {
        row_count: last_rows.len(),
        elapsed_ms,
        statement_count: statements.len(),
    }));
    // Stats reflect every row the last statement actually returned; only
    // the rendered table is capped to the configured row limit (a future
    // real-pagination feature replaces this cap).
    let capped = &last_rows[..last_rows.len().min(settings.row_limit)];
    Some(QueryOutput::from_rows(capped))
}
