//! The data behind the chat's `a2ui` modules: the value each control is
//! set to, and the rows each bound query returned. Queries are keyed by
//! their bound SQL, so moving a slider back to an earlier value, or two
//! modules asking the same thing, doesn't run anything again.
//!
//! Queries run through `SqlDriver::query_read_only_capped`: a `READ ONLY`
//! transaction that's always rolled back, reading at most the row limit.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::agent::a2ui::{self, ParamValue, ParamValues, UiSpec};
use crate::agent::message::ToolCallId;
use crate::db::driver::SqlDriver;
use crate::db::profile::Profile;
use crate::db::result::QueryOutput;
use crate::db::schema::{JoinPath, SchemaSnapshot};
use crate::session::query::ExecutionSettings;
use crate::sql::statements::{self, ReadOnlyStatementError};
use crate::state::ProjectStateManager;

/// One bound query's state.
#[derive(Debug, Clone, PartialEq)]
pub enum ModuleQuery {
    Loading,
    Ready(QueryOutput),
    Failed(String),
}

/// Which run of each request is the current one. A run that finishes after
/// Refresh, `/clear` or fresher rows replaced it is dropped instead of
/// overwriting them.
#[derive(Debug)]
struct RequestTokens<K> {
    /// Never reset, so a token from before `clear` can't match again.
    next: u64,
    current: HashMap<K, u64>,
}

impl<K> Default for RequestTokens<K> {
    fn default() -> Self {
        Self {
            next: 0,
            current: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> RequestTokens<K> {
    /// A new run of `key`, superseding any earlier one.
    fn start(&mut self, key: K) -> u64 {
        self.next += 1;
        self.current.insert(key, self.next);
        self.next
    }

    /// Whether the run holding `token` is still the current one for `key`;
    /// if so, it's done.
    fn finish(&mut self, key: &K, token: u64) -> bool {
        if self.current.get(key) == Some(&token) {
            self.current.remove(key);
            true
        } else {
            false
        }
    }

    /// Supersedes any run of `key` without starting a new one.
    fn cancel(&mut self, key: &K) {
        self.current.remove(key);
    }

    fn clear(&mut self) {
        self.current.clear();
    }
}

#[derive(Clone, Copy)]
pub struct ModuleSession {
    /// By bound SQL.
    results: Signal<HashMap<String, ModuleQuery>>,
    /// Previews of statements waiting for approval, by call: each approval
    /// reads its rows fresh, never from another call or a module.
    previews: Signal<HashMap<ToolCallId, ModuleQuery>>,
    /// Controls the user changed, by the module's source. Modules not in
    /// here are at their defaults.
    values: Signal<HashMap<String, ParamValues>>,
    /// Bumped by `refresh`, so whoever runs `missing` asks again.
    refreshed: Signal<u64>,
    tokens: Signal<RequestTokens<String>>,
    preview_tokens: Signal<RequestTokens<ToolCallId>>,
}

pub fn use_module_session() -> ModuleSession {
    ModuleSession {
        results: use_signal(HashMap::new),
        previews: use_signal(HashMap::new),
        values: use_signal(HashMap::new),
        refreshed: use_signal(|| 0),
        tokens: use_signal(RequestTokens::default),
        preview_tokens: use_signal(RequestTokens::default),
    }
}

impl ModuleSession {
    /// The module's control values: what the user set, else the defaults.
    pub fn values(self, source: &str, spec: &UiSpec) -> ParamValues {
        let mut values = a2ui::defaults(spec);
        if let Some(set) = self.values.read().get(source) {
            values.extend(
                set.iter()
                    .map(|(name, value)| (name.clone(), value.clone())),
            );
        }
        values
    }

    pub fn set_value(mut self, source: &str, name: &str, value: ParamValue) {
        self.values
            .write()
            .entry(source.to_string())
            .or_default()
            .insert(name.to_string(), value);
    }

    /// The state of `sql`, `None` before it's been asked for.
    pub fn result(self, sql: &str) -> Option<ModuleQuery> {
        self.results.read().get(sql).cloned()
    }

    /// The state of a pending statement's preview.
    pub fn preview(self, call_id: &ToolCallId) -> Option<ModuleQuery> {
        self.previews.read().get(call_id).cloned()
    }

    /// Rows the agent just read checking its answer, by bound SQL. They're
    /// what that answer was checked against, so they replace older rows
    /// for the same SQL, and any run still going is dropped.
    pub fn seed(mut self, rows: Vec<(String, QueryOutput)>) {
        let mut results = self.results.write();
        let mut tokens = self.tokens.write();
        for (sql, output) in rows {
            tokens.cancel(&sql);
            results.insert(sql, ModuleQuery::Ready(output));
        }
    }

    /// Forgets these queries' results, so they run again; runs still going
    /// are dropped.
    pub fn refresh(mut self, sqls: &[String]) {
        {
            let mut results = self.results.write();
            let mut tokens = self.tokens.write();
            for sql in sqls {
                results.remove(sql);
                tokens.cancel(sql);
            }
        }
        *self.refreshed.write() += 1;
    }

    /// Forgets everything, e.g. when the conversation is cleared. Runs still
    /// going are dropped when they finish.
    pub fn clear(mut self) {
        self.results.write().clear();
        self.previews.write().clear();
        self.values.write().clear();
        self.tokens.write().clear();
        self.preview_tokens.write().clear();
    }

    /// The bound SQL of every query these modules show that hasn't run
    /// yet. `schema` resolves the tables `distribution`s name. Reads results
    /// without subscribing, so a finished query doesn't re-trigger whoever
    /// asks; changed controls and `refresh` do.
    pub fn missing(
        self,
        modules: &[(String, UiSpec)],
        schema: Option<&SchemaSnapshot>,
    ) -> Vec<String> {
        let _ = (self.refreshed)();
        let results = self.results.peek();
        let mut seen = HashSet::new();
        modules
            .iter()
            .flat_map(|(source, spec)| {
                // The defaults too: metrics that compare need both.
                let value_sets = [self.values(source, spec), a2ui::defaults(spec)];
                spec.all_queries(schema)
                    .into_iter()
                    .flat_map(|(_, sql)| {
                        value_sets
                            .iter()
                            .filter_map(|values| a2ui::bind(spec, &sql, values).ok())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|sql| !results.contains_key(sql) && seen.insert(sql.clone()))
            .collect()
    }

    /// The previews among `previews` that haven't been asked for yet.
    pub fn missing_previews(
        self,
        previews: Vec<(ToolCallId, String)>,
    ) -> Vec<(ToolCallId, String)> {
        let asked = self.previews.peek();
        previews
            .into_iter()
            .filter(|(call_id, _)| !asked.contains_key(call_id))
            .collect()
    }

    /// Runs `sql` on the project's database, read-only, unless it already
    /// ran or is running.
    pub fn run(
        mut self,
        projects: Signal<ProjectStateManager>,
        project_id: &str,
        sql: String,
        settings: ExecutionSettings,
    ) {
        if self.results.peek().contains_key(&sql) {
            return;
        }
        let (mut driver, statement) = match prepare(projects, project_id, &sql) {
            Ok(prepared) => prepared,
            Err(reason) => {
                self.results
                    .write()
                    .insert(sql, ModuleQuery::Failed(reason));
                return;
            }
        };
        self.results
            .write()
            .insert(sql.clone(), ModuleQuery::Loading);
        let token = self.tokens.write().start(sql.clone());
        // Not tied to the module's component: the result is kept even if
        // the user switches tabs while it runs.
        spawn_forever(async move {
            let result = fetch(&mut driver, &statement, settings).await;
            if self.tokens.write().finish(&sql, token) {
                self.results.write().insert(sql, result);
            }
        });
    }

    /// Runs the preview of the statement `call_id` is waiting on.
    pub fn run_preview(
        mut self,
        projects: Signal<ProjectStateManager>,
        project_id: &str,
        call_id: ToolCallId,
        sql: &str,
        settings: ExecutionSettings,
    ) {
        if self.previews.peek().contains_key(&call_id) {
            return;
        }
        let (mut driver, statement) = match prepare(projects, project_id, sql) {
            Ok(prepared) => prepared,
            Err(reason) => {
                self.previews
                    .write()
                    .insert(call_id, ModuleQuery::Failed(reason));
                return;
            }
        };
        self.previews
            .write()
            .insert(call_id.clone(), ModuleQuery::Loading);
        let token = self.preview_tokens.write().start(call_id.clone());
        spawn_forever(async move {
            let result = fetch(&mut driver, &statement, settings).await;
            if self.preview_tokens.write().finish(&call_id, token) {
                self.previews.write().insert(call_id, result);
            }
        });
    }
}

/// The project's driver and the one statement in `sql` to run.
fn prepare(
    projects: Signal<ProjectStateManager>,
    project_id: &str,
    sql: &str,
) -> Result<(SqlDriver, String), String> {
    let statement = read_only_statement(sql)?;
    let driver = projects
        .peek()
        .get_project(project_id)
        .map(|project| project.driver().clone())
        .ok_or_else(|| "This project couldn't be found.".to_string())?;
    Ok((driver, statement))
}

/// Up to the row limit, through a cursor, so a huge result is never loaded
/// whole.
async fn fetch(
    driver: &mut SqlDriver,
    statement: &str,
    settings: ExecutionSettings,
) -> ModuleQuery {
    match driver
        .query_read_only_capped(statement, settings.timeout, settings.row_limit)
        .await
    {
        Ok((columns, rows)) => {
            ModuleQuery::Ready(QueryOutput::from_columns_and_rows(columns, &rows))
        }
        Err(error) => ModuleQuery::Failed(error.to_string()),
    }
}

/// The one read-only statement in `sql`. The agent's checks already
/// refused anything else; this keeps a module written some other way from
/// running it.
fn read_only_statement(sql: &str) -> Result<String, String> {
    statements::read_only_statement(sql).map_err(|error| match error {
        ReadOnlyStatementError::NotReadOnly => {
            "Only read-only queries run in a module.".to_string()
        }
        ReadOnlyStatementError::Count(_) => "A module query must be one statement.".to_string(),
    })
}

/// What the chat's `a2ui` modules need from the project page, provided
/// as a context so it doesn't have to be threaded through the transcript's
/// Markdown components.
#[derive(Clone, Copy)]
pub struct ModuleHost {
    /// Control values and query results.
    pub session: ModuleSession,
    /// The project's schema, for `schema_table` and `join_path`.
    pub schema: Memo<Option<SchemaSnapshot>>,
    /// The latest data-quality profile, for `health`.
    pub profile: Signal<Option<Profile>>,
    /// Whether the agent is working: quick replies wait until it's done.
    pub agent_running: Signal<bool>,
    /// Puts SQL in the composer, in SQL mode.
    pub open_sql: Callback<String>,
    /// Runs SQL in the Query tab, as if typed into the composer.
    pub run_sql: Callback<String>,
    /// Sends text to the agent as the user's next message.
    pub reply: Callback<String>,
    /// Opens these tables (`schema.table` keys) on the diagram, with a
    /// caption.
    pub show_tables: Callback<(Vec<String>, String)>,
    /// Lights up a join path on the diagram and shows it.
    pub show_join_path: Callback<JoinPath>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_single_read_only_statements_run() {
        assert_eq!(read_only_statement("SELECT 1;"), Ok("SELECT 1".to_string()));
        assert!(read_only_statement("DELETE FROM t").is_err());
        assert!(read_only_statement("SELECT 1; SELECT 2").is_err());
    }

    #[test]
    fn only_the_latest_run_of_a_request_finishes() {
        let mut tokens = RequestTokens::default();
        let first = tokens.start("q");
        let second = tokens.start("q");
        assert!(!tokens.finish(&"q", first));
        assert!(tokens.finish(&"q", second));
        // Done: a late duplicate doesn't count either.
        assert!(!tokens.finish(&"q", second));
    }

    #[test]
    fn cancelled_and_cleared_runs_never_finish() {
        let mut tokens = RequestTokens::default();
        let refreshed = tokens.start("a");
        tokens.cancel(&"a");
        assert!(!tokens.finish(&"a", refreshed));

        let before_clear = tokens.start("b");
        tokens.clear();
        let after_clear = tokens.start("b");
        assert!(!tokens.finish(&"b", before_clear));
        assert!(tokens.finish(&"b", after_clear));
    }
}
