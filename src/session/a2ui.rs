//! The data behind the chat's `a2ui` modules: the value each control is
//! set to, and the rows each bound query returned. Queries are keyed by
//! their bound SQL, so moving a slider back to an earlier value, or two
//! modules asking the same thing, doesn't run anything again.
//!
//! Queries run through `SqlDriver::query_read_only`, the agent's own
//! read-only path: a `READ ONLY` transaction that's always rolled back.

use std::collections::{HashMap, HashSet};

use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::agent::a2ui::{self, ParamValue, ParamValues, UiSpec};
use crate::db::result::QueryOutput;
use crate::session::query::ExecutionSettings;
use crate::sql::classify::{classify_sql, StatementKind};
use crate::sql::statements::split_statements;
use crate::state::ProjectStateManager;

/// One bound query's state.
#[derive(Debug, Clone, PartialEq)]
pub enum ModuleQuery {
    Loading,
    Ready(QueryOutput),
    Failed(String),
}

#[derive(Clone, Copy)]
pub struct ModuleSession {
    /// By bound SQL.
    results: Signal<HashMap<String, ModuleQuery>>,
    /// Controls the user changed, by the module's source. Modules not in
    /// here are at their defaults.
    values: Signal<HashMap<String, ParamValues>>,
    /// Bumped by `refresh`, so whoever runs `missing` asks again.
    refreshed: Signal<u64>,
}

pub fn use_module_session() -> ModuleSession {
    ModuleSession {
        results: use_signal(HashMap::new),
        values: use_signal(HashMap::new),
        refreshed: use_signal(|| 0),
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

    /// Keeps rows read elsewhere (the agent's check of its answer) as the
    /// result of `sql`, unless it already has one.
    pub fn seed(mut self, rows: Vec<(String, QueryOutput)>) {
        let mut results = self.results.write();
        for (sql, output) in rows {
            results.entry(sql).or_insert(ModuleQuery::Ready(output));
        }
    }

    /// Forgets these queries' results, so they run again.
    pub fn refresh(mut self, sqls: &[String]) {
        {
            let mut results = self.results.write();
            for sql in sqls {
                results.remove(sql);
            }
        }
        *self.refreshed.write() += 1;
    }

    /// Forgets everything, e.g. when the conversation is cleared.
    pub fn clear(mut self) {
        self.results.write().clear();
        self.values.write().clear();
    }

    /// The bound SQL of every query these modules show that hasn't run
    /// yet. Reads results without subscribing, so a finished query doesn't
    /// re-trigger whoever asks; changed controls and `refresh` do.
    pub fn missing(self, modules: &[(String, UiSpec)]) -> Vec<String> {
        let _ = (self.refreshed)();
        let results = self.results.peek();
        let mut seen = HashSet::new();
        modules
            .iter()
            .flat_map(|(source, spec)| {
                // The defaults too: metrics that compare need both.
                let value_sets = [self.values(source, spec), a2ui::defaults(spec)];
                spec.all_queries()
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

    /// Which of `sqls` haven't run yet; like `missing`, for queries that
    /// aren't part of a module (a statement's preview).
    pub fn missing_sql(self, sqls: Vec<String>) -> Vec<String> {
        let results = self.results.peek();
        sqls.into_iter()
            .filter(|sql| !results.contains_key(sql))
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
        if let Err(reason) = check_read_only(&sql) {
            self.results
                .write()
                .insert(sql, ModuleQuery::Failed(reason));
            return;
        }
        let driver = projects
            .peek()
            .get_project(project_id)
            .map(|project| project.driver().clone());
        let Some(mut driver) = driver else {
            self.results.write().insert(
                sql,
                ModuleQuery::Failed("This project couldn't be found.".to_string()),
            );
            return;
        };
        self.results
            .write()
            .insert(sql.clone(), ModuleQuery::Loading);
        // Not tied to the module's component: the result is kept even if
        // the user switches tabs while it runs.
        spawn_forever(async move {
            let result = match driver.query_read_only(&sql, settings.timeout).await {
                Ok(rows) => ModuleQuery::Ready(QueryOutput::from_rows(
                    &rows[..rows.len().min(settings.row_limit)],
                )),
                Err(error) => ModuleQuery::Failed(error.to_string()),
            };
            self.results.write().insert(sql, result);
        });
    }
}

/// The agent's checks already refused anything else; this keeps a module
/// written some other way from running it.
fn check_read_only(sql: &str) -> Result<(), String> {
    let statements = split_statements(sql);
    match statements.as_slice() {
        [statement] if classify_sql(statement) == StatementKind::ReadOnly => Ok(()),
        [_] => Err("Only read-only queries run in a module.".to_string()),
        _ => Err("A module query must be one statement.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_single_read_only_statements_run() {
        assert!(check_read_only("SELECT 1").is_ok());
        assert!(check_read_only("DELETE FROM t").is_err());
        assert!(check_read_only("SELECT 1; SELECT 2").is_err());
    }
}
