//! The user's projects: a named database connection each, saved one per
//! folder under `~/.kade/projects/`.

use std::collections::HashMap;
use std::{fs, path::Path, time::Duration};

use super::storage::{self, LoadFailure, SaveFailure};
use crate::db::driver::SqlDriver;
use crate::db::error::QueryError;
use crate::db::schema::SchemaSnapshot;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectState {
    id: String,
    name: String,
    description: String,
    driver: SqlDriver,
    /// Schema cache for this project's connection; not persisted (it's
    /// cheap to refetch, and would otherwise go stale across app restarts).
    #[serde(skip)]
    schema: Option<SchemaSnapshot>,
}

impl ProjectState {
    pub const fn new(id: String, name: String, description: String, driver: SqlDriver) -> Self {
        Self {
            id,
            name,
            description,
            driver,
            schema: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_connected(&self) -> bool {
        self.driver.is_connected()
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }

    pub fn database_name(&self) -> &str {
        self.driver.database_name()
    }

    pub fn username(&self) -> &str {
        self.driver.username()
    }

    /// The project's database driver — cheap to clone, and a clone taken
    /// after connecting shares the connection pool (the agent's tools use
    /// one).
    pub const fn driver(&self) -> &SqlDriver {
        &self.driver
    }

    /// See `db::connection::ConnectionInfo::ensure_credential_stored`. Called
    /// before every save so a password that's still only in memory (new,
    /// or whose earlier credential-store save failed) gets another chance
    /// to move there instead of being written to disk.
    fn ensure_credential_stored(&mut self) {
        self.driver.ensure_credential_stored(&self.id);
    }

    pub async fn connect(&mut self) -> Result<(), sqlx::Error> {
        self.driver.connect().await
    }

    pub async fn query(
        &mut self,
        statement: &str,
        timeout: Duration,
    ) -> Result<Vec<sqlx::postgres::PgRow>, QueryError> {
        self.driver.query(statement, timeout).await
    }

    pub const fn schema(&self) -> Option<&SchemaSnapshot> {
        self.schema.as_ref()
    }

    /// Refetches and caches the schema snapshot for this project's
    /// connection, overwriting whatever was cached before.
    pub async fn refresh_schema(&mut self) -> Result<(), sqlx::Error> {
        self.schema = Some(self.driver.fetch_schema().await?);
        Ok(())
    }
}

/// Why a project couldn't be renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameError {
    EmptyName,
    /// Another project already has this name (ignoring case).
    NameTaken(String),
    ProjectNotFound,
}

impl std::fmt::Display for RenameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "Project name cannot be empty."),
            Self::NameTaken(name) => write!(f, "A project named \"{name}\" already exists."),
            Self::ProjectNotFound => write!(f, "Project not found."),
        }
    }
}

impl std::error::Error for RenameError {}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectStateManager {
    id_to_state: HashMap<String, ProjectState>,
}

impl ProjectStateManager {
    pub fn add_project(&mut self, project: ProjectState) {
        self.id_to_state.insert(project.id.clone(), project);
    }
    pub fn get_project(&self, id: &str) -> Option<&ProjectState> {
        self.id_to_state.get(id)
    }
    /// Forgets a project in memory only; see `delete_project` for the app's
    /// path.
    #[cfg(test)]
    pub fn remove_project(&mut self, id: &str) {
        self.id_to_state.remove(id);
    }
    /// Deletes the project's folder on disk, then forgets it in memory.
    /// On a disk error the project is kept so the UI stays consistent.
    pub fn delete_project(&mut self, id: &str) -> std::io::Result<()> {
        self.delete_project_in(&storage::base_dir(), id)
    }
    fn delete_project_in(&mut self, base: &Path, id: &str) -> std::io::Result<()> {
        storage::delete_project_in(base, id)?;
        self.id_to_state.remove(id);
        Ok(())
    }
    pub fn update_project(&mut self, id: &str, project: ProjectState) {
        self.id_to_state.insert(id.to_string(), project);
    }
    /// Renames a project. The id (and so its on-disk folder) is stable; only
    /// the display name changes. Names are trimmed, must be non-empty, and
    /// must not match (case-insensitively) another project's name.
    pub fn rename_project(&mut self, id: &str, new_name: &str) -> Result<(), RenameError> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err(RenameError::EmptyName);
        }
        let conflict = self
            .id_to_state
            .values()
            .any(|p| p.id != id && p.name.to_lowercase() == new_name.to_lowercase());
        if conflict {
            return Err(RenameError::NameTaken(new_name.to_string()));
        }
        let project = self
            .id_to_state
            .get_mut(id)
            .ok_or(RenameError::ProjectNotFound)?;
        project.set_name(new_name.to_string());
        Ok(())
    }
    pub const fn list_projects(&self) -> &HashMap<String, ProjectState> {
        &self.id_to_state
    }
}

/// Pre-per-project storage: every project in one file at the base dir.
const LEGACY_FILENAME: &str = "projects.json";

impl ProjectStateManager {
    /// Loads every project from `~/.kade/projects/<id>/project.json`.
    /// Unreadable projects are skipped and returned as failures.
    pub fn load() -> (Self, Vec<LoadFailure>) {
        Self::load_from(&storage::base_dir())
    }

    /// Writes each project to its own folder. Failures are logged on stderr
    /// and do not stop the remaining projects from being saved; the first
    /// failure (if any) is returned so callers can surface it to the user.
    pub fn save(&mut self) -> Option<SaveFailure> {
        self.save_to(&storage::base_dir())
    }

    fn load_from(base: &Path) -> (Self, Vec<LoadFailure>) {
        let mut failures: Vec<LoadFailure> = Self::migrate_legacy(base).into_iter().collect();

        let (loaded, scan_failures) = storage::load_projects_from::<ProjectState>(base);
        failures.extend(scan_failures);

        let mut manager = Self::default();
        for (folder, project) in loaded {
            if project.id() != folder {
                failures.push(LoadFailure {
                    path: storage::project_file(base, &folder),
                    message: format!(
                        "project id {:?} does not match its folder name {folder:?}",
                        project.id()
                    ),
                });
                continue;
            }
            manager.add_project(project);
        }
        (manager, failures)
    }

    fn save_to(&mut self, base: &Path) -> Option<SaveFailure> {
        let mut first_failure = None;
        for (id, project) in &mut self.id_to_state {
            project.ensure_credential_stored();
            if let Err(e) = storage::save_project_in(base, id, project) {
                eprintln!("kade: failed to save project {id}: {e}");
                first_failure.get_or_insert_with(|| SaveFailure {
                    path: storage::project_file(base, id),
                    message: e.to_string(),
                });
            }
        }
        first_failure
    }

    /// Splits an old `projects.json` into per-project folders, then deletes it.
    /// The old file is only deleted once every project was written; on any
    /// failure it is left in place and the failure is returned.
    fn migrate_legacy(base: &Path) -> Option<LoadFailure> {
        let legacy_path = base.join(LEGACY_FILENAME);
        if !legacy_path.exists() {
            return None;
        }
        let (mut legacy, failure) = storage::load_from::<Self>(&legacy_path);
        if failure.is_some() {
            return failure;
        }
        for (id, project) in &mut legacy.id_to_state {
            // Never clobber a project that already has a per-project file.
            if storage::project_file(base, id).exists() {
                continue;
            }
            project.ensure_credential_stored();
            if let Err(e) = storage::save_project_in(base, id, project) {
                return Some(LoadFailure {
                    path: legacy_path,
                    message: format!("could not migrate project {id}: {e}"),
                });
            }
        }
        fs::remove_file(&legacy_path).err().map(|e| LoadFailure {
            path: legacy_path,
            message: format!("migrated, but could not delete the old file: {e}"),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A fresh `~/.kade` that's deleted when the guard drops.
    fn temp_base() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join(".kade");
        (dir, base)
    }

    fn project_json(id: &str, name: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"{name}","description":"d","driver":{{"driver_type":"Postgres","connection_info":{{"host":"localhost","port":5432,"username":"u","password":"secret","database":"db"}}}}}}"#
        )
    }

    fn project(id: &str, name: &str) -> ProjectState {
        serde_json::from_str(&project_json(id, name)).unwrap()
    }

    #[test]
    fn driver_is_the_projects_own_connection() {
        let project = project("a", "Alpha");
        assert_eq!(project.driver().database_name(), "db");
        assert_eq!(project.driver().username(), "u");
        assert!(!project.driver().is_connected());
    }

    #[test]
    fn rename_project_updates_name_and_trims() {
        let mut m = ProjectStateManager::default();
        m.add_project(project("a", "Alpha"));
        assert_eq!(m.rename_project("a", "  Beta  "), Ok(()));
        assert_eq!(m.get_project("a").unwrap().name(), "Beta");
        assert_eq!(m.get_project("a").unwrap().id(), "a");
    }

    #[test]
    fn rename_project_rejects_empty_and_conflicts() {
        let mut m = ProjectStateManager::default();
        m.add_project(project("a", "Alpha"));
        m.add_project(project("b", "Beta"));
        assert!(m.rename_project("a", "   ").is_err());
        assert!(m.rename_project("a", "beta").is_err());
        assert!(m.rename_project("missing", "Gamma").is_err());
        // Changing only the case of its own name is not a conflict.
        assert_eq!(m.rename_project("a", "ALPHA"), Ok(()));
        assert_eq!(m.get_project("a").unwrap().name(), "ALPHA");
    }

    fn write_project_file(base: &Path, id: &str, contents: &str) -> PathBuf {
        let path = storage::project_file(base, id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        path
    }

    fn write_legacy(base: &Path, projects: &[ProjectState]) -> PathBuf {
        let mut manager = ProjectStateManager::default();
        for p in projects {
            manager.add_project(p.clone());
        }
        fs::create_dir_all(base).unwrap();
        let path = base.join(LEGACY_FILENAME);
        fs::write(&path, serde_json::to_string(&manager).unwrap()).unwrap();
        path
    }

    #[test]
    fn manager_add_get_update_remove_list() {
        let mut manager = ProjectStateManager::default();
        assert!(manager.list_projects().is_empty());

        manager.add_project(project("a", "Alpha"));
        manager.add_project(project("b", "Beta"));
        assert_eq!(manager.list_projects().len(), 2);
        assert_eq!(manager.get_project("a").unwrap().name(), "Alpha");

        manager.update_project("a", project("a", "Renamed"));
        assert_eq!(manager.get_project("a").unwrap().name(), "Renamed");

        manager.remove_project("a");
        assert!(manager.get_project("a").is_none());
        assert_eq!(manager.list_projects().len(), 1);
    }

    #[test]
    fn delete_project_removes_folder_and_memory_entry() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));
        manager.add_project(project("p2", "Two"));
        manager.save_to(&base);

        manager.delete_project_in(&base, "p1").unwrap();

        assert!(manager.get_project("p1").is_none());
        assert!(!storage::project_dir(&base, "p1").exists());
        let (loaded, failures) = ProjectStateManager::load_from(&base);
        assert!(failures.is_empty());
        assert_eq!(loaded.list_projects().len(), 1);
        assert!(loaded.get_project("p2").is_some());
    }

    #[test]
    fn delete_project_with_invalid_id_keeps_state() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("../escape", "Evil"));

        assert!(manager.delete_project_in(&base, "../escape").is_err());
        assert!(manager.get_project("../escape").is_some());
    }

    #[test]
    fn fresh_install_loads_empty_without_failures() {
        let (_dir, base) = temp_base();
        let (manager, failures) = ProjectStateManager::load_from(&base);
        assert!(manager.list_projects().is_empty());
        assert!(failures.is_empty());
    }

    #[test]
    fn save_writes_one_folder_per_project() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));
        manager.add_project(project("p2", "Two"));

        manager.save_to(&base);

        assert!(storage::project_file(&base, "p1").is_file());
        assert!(storage::project_file(&base, "p2").is_file());
        assert!(!base.join(LEGACY_FILENAME).exists());
    }

    #[test]
    fn save_then_load_round_trips_all_fields() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));
        manager.add_project(project("p2", "Two"));
        manager.save_to(&base);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(failures.is_empty());
        assert_eq!(loaded.list_projects().len(), 2);
        for id in ["p1", "p2"] {
            let original = serde_json::to_value(manager.get_project(id).unwrap()).unwrap();
            let restored = serde_json::to_value(loaded.get_project(id).unwrap()).unwrap();
            assert_eq!(original, restored);
        }
        // Passwords are never written to project.json (issue #21) — only a
        // credential_id, which the fixture here leaves empty.
        let text = fs::read_to_string(storage::project_file(&base, "p1")).unwrap();
        assert!(!text.contains("secret"));
        assert!(text.contains("credential_id"));
    }

    #[test]
    fn loaded_projects_are_not_connected() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));
        manager.save_to(&base);

        let (loaded, _) = ProjectStateManager::load_from(&base);

        assert!(!loaded.get_project("p1").unwrap().is_connected());
        assert_eq!(loaded.get_project("p1").unwrap().database_name(), "db");
    }

    #[test]
    fn saving_again_updates_only_that_project_file() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));
        manager.add_project(project("p2", "Two"));
        manager.save_to(&base);

        manager.update_project("p1", project("p1", "Changed"));
        manager.save_to(&base);

        let (loaded, failures) = ProjectStateManager::load_from(&base);
        assert!(failures.is_empty());
        assert_eq!(loaded.get_project("p1").unwrap().name(), "Changed");
        assert_eq!(loaded.get_project("p2").unwrap().name(), "Two");
    }

    #[test]
    fn save_reports_write_failure_with_the_target_path() {
        // Regression test for issue #28: a save failure must be surfaced to
        // the caller (not just logged), carrying the path that failed.
        let (_dir, base) = temp_base();
        // Create a directory where the project file would be written, so
        // fs::write fails on every platform without relying on permissions.
        fs::create_dir_all(storage::project_file(&base, "p1")).unwrap();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("p1", "One"));

        let failure = manager.save_to(&base);

        let failure = failure.expect("expected a save failure to be reported");
        assert_eq!(failure.path, storage::project_file(&base, "p1"));
    }

    #[test]
    fn save_skips_invalid_id_but_saves_others() {
        let (_dir, base) = temp_base();
        let mut manager = ProjectStateManager::default();
        manager.add_project(project("../escape", "Evil"));
        manager.add_project(project("ok", "Fine"));

        let failure = manager.save_to(&base);

        assert!(
            failure.is_some(),
            "the invalid id's save failure should be reported"
        );
        assert!(storage::project_file(&base, "ok").is_file());
        assert!(!base.join("escape").exists());
        assert!(!base.join("projects").join("..").join("escape").exists());
        let (loaded, _) = ProjectStateManager::load_from(&base);
        assert_eq!(loaded.list_projects().len(), 1);
    }

    #[test]
    fn corrupt_project_is_skipped_and_reported_others_load() {
        let (_dir, base) = temp_base();
        write_project_file(&base, "good", &project_json("good", "Good"));
        let bad = write_project_file(&base, "bad", "{ nope");

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert_eq!(loaded.list_projects().len(), 1);
        assert!(loaded.get_project("good").is_some());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, bad);
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{ nope");
    }

    #[test]
    fn project_with_wrong_shape_is_reported() {
        let (_dir, base) = temp_base();
        write_project_file(&base, "p1", r#"{"id":"p1"}"#);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(loaded.list_projects().is_empty());
        assert_eq!(failures.len(), 1);
    }

    #[test]
    fn id_that_differs_from_folder_name_is_skipped_and_reported() {
        let (_dir, base) = temp_base();
        let path = write_project_file(&base, "folder", &project_json("other", "X"));

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(loaded.list_projects().is_empty());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, path);
        assert!(failures[0].message.contains("does not match"));
    }

    #[test]
    fn empty_folder_is_reported_not_fatal() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(storage::project_dir(&base, "hollow")).unwrap();
        write_project_file(&base, "good", &project_json("good", "Good"));

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert_eq!(loaded.list_projects().len(), 1);
        assert_eq!(failures.len(), 1);
    }

    #[test]
    fn legacy_file_is_migrated_then_deleted() {
        let (_dir, base) = temp_base();
        let legacy = write_legacy(&base, &[project("p1", "One"), project("p2", "Two")]);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(failures.is_empty());
        assert_eq!(loaded.list_projects().len(), 2);
        assert_eq!(loaded.get_project("p2").unwrap().name(), "Two");
        assert!(storage::project_file(&base, "p1").is_file());
        assert!(storage::project_file(&base, "p2").is_file());
        assert!(!legacy.exists());
    }

    #[test]
    fn migration_is_not_repeated_after_legacy_deleted() {
        let (_dir, base) = temp_base();
        write_legacy(&base, &[project("p1", "One")]);
        let _ = ProjectStateManager::load_from(&base);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(failures.is_empty());
        assert_eq!(loaded.list_projects().len(), 1);
    }

    #[test]
    fn migration_does_not_overwrite_existing_per_project_file() {
        let (_dir, base) = temp_base();
        write_project_file(&base, "p1", &project_json("p1", "Newer"));
        let legacy = write_legacy(&base, &[project("p1", "Older")]);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(failures.is_empty());
        assert_eq!(loaded.get_project("p1").unwrap().name(), "Newer");
        assert!(!legacy.exists());
    }

    #[test]
    fn corrupt_legacy_file_is_kept_and_reported() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        let legacy = base.join(LEGACY_FILENAME);
        fs::write(&legacy, "{ nope").unwrap();
        write_project_file(&base, "good", &project_json("good", "Good"));

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert_eq!(loaded.list_projects().len(), 1);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, legacy);
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "{ nope");
    }

    #[test]
    fn legacy_with_invalid_id_is_kept_so_no_data_is_lost() {
        let (_dir, base) = temp_base();
        let legacy = write_legacy(&base, &[project("../escape", "Evil")]);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(loaded.list_projects().is_empty());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, legacy);
        assert!(legacy.exists());
    }

    #[test]
    fn empty_legacy_file_content_is_migrated_and_deleted() {
        let (_dir, base) = temp_base();
        let legacy = write_legacy(&base, &[]);

        let (loaded, failures) = ProjectStateManager::load_from(&base);

        assert!(loaded.list_projects().is_empty());
        assert!(failures.is_empty());
        assert!(!legacy.exists());
    }

    #[test]
    fn rename_errors_keep_their_wording() {
        assert_eq!(
            RenameError::EmptyName.to_string(),
            "Project name cannot be empty."
        );
        assert_eq!(
            RenameError::NameTaken("Beta".into()).to_string(),
            "A project named \"Beta\" already exists."
        );
        assert_eq!(
            RenameError::ProjectNotFound.to_string(),
            "Project not found."
        );
    }
}
