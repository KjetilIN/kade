use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

fn resolve_base_dir(home: Option<PathBuf>) -> PathBuf {
    let root =
        home.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    root.join(".kade")
}

pub fn base_dir() -> PathBuf {
    resolve_base_dir(dirs::home_dir())
}

/// Now, in Unix seconds: the timestamps kade writes to its files.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Ensures `dir` exists, then returns `dir.join(filename)`.
/// Directory-creation failures are surfaced on stderr but do not change the
/// returned path, so load/save keep failing gracefully as before.
fn path_in(dir: &Path, filename: &str) -> PathBuf {
    if let Err(e) = fs::create_dir_all(dir) {
        eprintln!(
            "kade: failed to create storage directory {}: {e}",
            dir.display()
        );
    }
    dir.join(filename)
}

/// File holding one project's state inside its folder.
const PROJECT_FILE: &str = "project.json";

/// Folder under the base dir that holds one subfolder per project.
const PROJECTS_DIR: &str = "projects";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadFailure {
    pub path: PathBuf,
    pub message: String,
}

impl LoadFailure {
    /// Text shown to the user when a saved file could not be loaded.
    pub fn user_message(&self) -> String {
        format!(
            "Could not load saved data from {}: {}. \
             It was skipped. The file on disk was left unchanged.",
            self.path.display(),
            self.message
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFailure {
    pub path: PathBuf,
    pub message: String,
}

impl SaveFailure {
    /// Text shown to the user when a project could not be persisted.
    pub fn user_message(&self) -> String {
        format!(
            "Could not save projects to {}: {}. \
             The change is only in memory and will be lost when Kade closes.",
            self.path.display(),
            self.message
        )
    }
}

pub fn load_from<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<LoadFailure>) {
    let contents = match fs::read_to_string(path) {
        Ok(s) => s,
        // Missing file = fresh install, not a failure.
        Err(e) if e.kind() == ErrorKind::NotFound => return (T::default(), None),
        Err(e) => {
            return (
                T::default(),
                Some(LoadFailure {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }),
            )
        }
    };
    match serde_json::from_str(&contents) {
        Ok(value) => (value, None),
        Err(e) => (
            T::default(),
            Some(LoadFailure {
                path: path.to_path_buf(),
                message: e.to_string(),
            }),
        ),
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, LoadFailure> {
    let fail = |message: String| LoadFailure {
        path: path.to_path_buf(),
        message,
    };
    let contents = fs::read_to_string(path).map_err(|e| fail(e.to_string()))?;
    serde_json::from_str(&contents).map_err(|e| fail(e.to_string()))
}

/// Project ids become folder names, so only allow a conservative character set.
/// This rules out empty ids, `.`/`..` and path separators (path traversal).
pub fn is_valid_project_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn project_dir(base: &Path, id: &str) -> PathBuf {
    base.join(PROJECTS_DIR).join(id)
}

pub fn project_file(base: &Path, id: &str) -> PathBuf {
    project_dir(base, id).join(PROJECT_FILE)
}

/// The error for an id [`is_valid_project_id`] rejects.
fn invalid_project_id(id: &str) -> std::io::Error {
    std::io::Error::new(
        ErrorKind::InvalidInput,
        format!("invalid project id {id:?}"),
    )
}

/// Writes `value` to `<base>/projects/<id>/project.json`, creating the folder.
pub fn save_project_in<T: Serialize>(base: &Path, id: &str, value: &T) -> std::io::Result<()> {
    save_project_file(base, id, PROJECT_FILE, value)
}

/// Writes `value` to `<base>/projects/<id>/<filename>`, creating the folder.
pub fn save_project_file<T: Serialize>(
    base: &Path,
    id: &str,
    filename: &str,
    value: &T,
) -> std::io::Result<()> {
    if !is_valid_project_id(id) {
        return Err(invalid_project_id(id));
    }
    save_in(&project_dir(base, id), filename, value)
}

/// Reads `<base>/projects/<id>/<filename>`. A missing file, an invalid id
/// or an unreadable file gives the default; an unreadable one is also
/// logged, naming it as `what` ("the saved notes").
pub fn load_project_file<T: DeserializeOwned + Default>(
    base: &Path,
    id: &str,
    filename: &str,
    what: &str,
) -> T {
    if !is_valid_project_id(id) {
        return T::default();
    }
    let (value, failure) = load_from(&project_dir(base, id).join(filename));
    if let Some(failure) = failure {
        eprintln!("kade: ignoring {what}: {}", failure.message);
    }
    value
}

/// Removes `<base>/projects/<id>/` and everything in it. A folder that is
/// already gone counts as success.
pub fn delete_project_in(base: &Path, id: &str) -> std::io::Result<()> {
    if !is_valid_project_id(id) {
        return Err(invalid_project_id(id));
    }
    match fs::remove_dir_all(project_dir(base, id)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Scans `<base>/projects/*/project.json`, sorted by folder name. Folders that
/// cannot be read or parsed are skipped and reported; stray files are ignored.
/// A missing `projects` directory is a fresh install, not a failure.
pub fn load_projects_from<T: DeserializeOwned>(
    base: &Path,
) -> (Vec<(String, T)>, Vec<LoadFailure>) {
    let root = base.join(PROJECTS_DIR);
    let mut loaded = Vec::new();
    let mut failures = Vec::new();

    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return (loaded, failures),
        Err(e) => {
            failures.push(LoadFailure {
                path: root,
                message: e.to_string(),
            });
            return (loaded, failures);
        }
    };

    let mut folders: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    folders.sort();

    for (name, dir) in folders {
        match read_json(&dir.join(PROJECT_FILE)) {
            Ok(value) => loaded.push((name, value)),
            Err(failure) => failures.push(failure),
        }
    }
    (loaded, failures)
}

/// Writes `value` to `<base>/<filename>`, creating the base dir.
pub fn save_file_in<T: Serialize>(base: &Path, filename: &str, value: &T) -> std::io::Result<()> {
    save_in(base, filename, value)
}

/// Persists `value` to `dir.join(filename)`. Errors are returned so tests can
/// observe failures; callers decide whether to log or panic.
fn save_in<T: Serialize>(dir: &Path, filename: &str, value: &T) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    fs::write(path_in(dir, filename), json)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let pid = std::process::id();
        std::env::temp_dir().join(format!("kade-storage-test-{pid}-{tag}"))
    }

    /// Unique temp subdirectory per test (parallel-test safe).
    fn unique_temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "kade-storage-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn creates_missing_dir_and_returns_joined_path() {
        let root = unique_temp_dir("create");
        let dir = root.join("nested").join("storage"); // exercises create_dir_all's recursion
        let path = path_in(&dir, "projects.json");
        assert!(dir.is_dir());
        assert_eq!(path, dir.join("projects.json"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn create_failure_does_not_panic_and_still_returns_joined_path() {
        let root = unique_temp_dir("fail");
        fs::create_dir_all(&root).unwrap();
        // A regular file where a parent directory component must be:
        // create_dir_all fails here on every platform (kind varies).
        let blocker = root.join("blocker");
        fs::write(&blocker, b"not a dir").unwrap();

        let dir = blocker.join("storage");
        let path = path_in(&dir, "projects.json"); // must not panic
        assert_eq!(path, dir.join("projects.json"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn uses_home_dir_when_available() {
        let home = PathBuf::from("/home/testuser");
        assert_eq!(resolve_base_dir(Some(home.clone())), home.join(".kade"));
    }

    #[test]
    fn falls_back_to_current_dir_when_home_missing() {
        // Regression test for issue #30: must not panic when home dir is missing
        // (previously `.expect("no home dir")` panicked).
        let resolved = resolve_base_dir(None);
        let expected = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".kade");
        assert_eq!(resolved, expected);
    }

    #[test]
    fn missing_file_returns_default_without_failure() {
        let dir = temp_dir("missing");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projects.json");

        let (value, failure): (Vec<String>, _) = load_from(&path);

        assert!(value.is_empty());
        assert_eq!(failure, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_json_returns_default_with_failure_and_leaves_file_unchanged() {
        let dir = temp_dir("corrupt");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projects.json");
        let original = "{\"broken\": ";
        fs::write(&path, original).unwrap();

        let (value, failure): (Vec<String>, _) = load_from(&path);

        assert!(value.is_empty());
        let failure = failure.expect("expected a load failure");
        assert_eq!(failure.path, path);
        assert!(!failure.message.is_empty());
        let on_disk = fs::read_to_string(&path).unwrap();
        assert_eq!(on_disk, original);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_file_returns_default_with_failure() {
        let dir = temp_dir("empty");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projects.json");
        fs::write(&path, "").unwrap();

        let (value, failure): (Vec<String>, _) = load_from(&path);

        assert!(value.is_empty());
        assert!(failure.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_json_returns_value_without_failure() {
        let dir = temp_dir("valid");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projects.json");
        fs::write(&path, "[\"alpha\",\"beta\"]").unwrap();

        let (value, failure): (Vec<String>, _) = load_from(&path);

        assert_eq!(value, vec!["alpha".to_string(), "beta".to_string()]);
        assert_eq!(failure, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_message_includes_path_error_and_reassurance() {
        let failure = LoadFailure {
            path: PathBuf::from("/home/user/.kade/projects.json"),
            message: "expected value at line 1 column 1".to_string(),
        };
        let message = failure.user_message();
        assert!(message.contains("/home/user/.kade/projects.json"));
        assert!(message.contains("expected value at line 1 column 1"));
        assert!(message.contains("skipped"));
        assert!(message.contains("left unchanged"));
    }

    #[test]
    fn save_failure_user_message_includes_path_error_and_reassurance() {
        let failure = SaveFailure {
            path: PathBuf::from("/home/user/.kade/projects/p1/project.json"),
            message: "permission denied".to_string(),
        };
        let message = failure.user_message();
        assert!(message.contains("/home/user/.kade/projects/p1/project.json"));
        assert!(message.contains("permission denied"));
        assert!(message.contains("only in memory"));
        assert!(message.contains("lost when Kade closes"));
    }

    #[test]
    fn save_in_writes_file_round_trip() {
        let root = unique_temp_dir("save-ok");
        let value = std::collections::BTreeMap::from([("alpha".to_string(), 1u32)]);

        let result = save_in(&root, "projects.json", &value);
        assert!(result.is_ok());

        let json = fs::read_to_string(root.join("projects.json")).unwrap();
        let parsed: std::collections::BTreeMap<String, u32> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, value);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_in_write_failure_returns_err() {
        // Regression test for issue #28: write failures must be reported, not
        // silently discarded. Creating a directory at the target path forces
        // fs::write to fail on every platform without relying on permissions.
        let root = unique_temp_dir("save-write-fail");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(root.join("projects.json")).unwrap();
        let value = std::collections::BTreeMap::from([("alpha".to_string(), 1u32)]);

        let result = save_in(&root, "projects.json", &value);
        assert!(result.is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_in_serialization_failure_returns_err() {
        // Non-string map keys fail to serialize in serde_json. An empty map
        // would not trigger this, so include at least one entry.
        let root = unique_temp_dir("save-serde-fail");
        let value = std::collections::HashMap::from([((42u32, 43u32), 1u32)]);

        let result = save_in(&root, "x.json", &value);
        assert!(result.is_err());
        assert!(!root.join("x.json").exists());

        let _ = fs::remove_dir_all(&root);
    }

    type Doc = std::collections::BTreeMap<String, u32>;

    fn doc(n: u32) -> Doc {
        Doc::from([("n".to_string(), n)])
    }

    #[test]
    fn valid_project_ids() {
        assert!(is_valid_project_id("project-1728279757000000000"));
        assert!(is_valid_project_id("my_project-2"));
    }

    #[test]
    fn invalid_project_ids() {
        for id in ["", ".", "..", "../x", "a/b", "a\\b", "a b", "a.b", "é"] {
            assert!(!is_valid_project_id(id), "{id:?} should be invalid");
        }
    }

    #[test]
    fn project_paths_are_nested_under_projects_dir() {
        let base = PathBuf::from("/base");
        assert_eq!(project_dir(&base, "p1"), base.join("projects").join("p1"));
        assert_eq!(
            project_file(&base, "p1"),
            base.join("projects").join("p1").join("project.json")
        );
    }

    #[test]
    fn save_project_creates_folder_and_file() {
        let base = unique_temp_dir("proj-save");
        save_project_in(&base, "p1", &doc(1)).unwrap();
        assert!(project_file(&base, "p1").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn save_project_rejects_traversal_ids_and_writes_nothing() {
        let base = unique_temp_dir("proj-traversal");
        for id in ["", "..", "../escape", "a/b"] {
            let err = save_project_in(&base, id, &doc(1)).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput);
        }
        assert!(!base.exists());
    }

    #[test]
    fn save_project_overwrites_existing_state() {
        let base = unique_temp_dir("proj-overwrite");
        save_project_in(&base, "p1", &doc(1)).unwrap();
        save_project_in(&base, "p1", &doc(2)).unwrap();
        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);
        assert!(failures.is_empty());
        assert_eq!(loaded, vec![("p1".to_string(), doc(2))]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_project_removes_folder_and_keeps_others() {
        let base = unique_temp_dir("proj-delete");
        save_project_in(&base, "p1", &doc(1)).unwrap();
        save_project_in(&base, "p2", &doc(2)).unwrap();

        delete_project_in(&base, "p1").unwrap();

        assert!(!project_dir(&base, "p1").exists());
        assert!(project_file(&base, "p2").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_missing_project_is_ok() {
        let base = unique_temp_dir("proj-delete-missing");
        assert!(delete_project_in(&base, "nope").is_ok());
    }

    #[test]
    fn delete_project_rejects_traversal_ids() {
        let base = unique_temp_dir("proj-delete-bad");
        for id in ["", "..", "../x", "a/b"] {
            let err = delete_project_in(&base, id).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn load_projects_missing_dir_is_empty_without_failure() {
        let base = unique_temp_dir("proj-missing");
        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);
        assert!(loaded.is_empty());
        assert!(failures.is_empty());
    }

    #[test]
    fn load_projects_empty_projects_dir_is_empty() {
        let base = unique_temp_dir("proj-empty");
        fs::create_dir_all(base.join("projects")).unwrap();
        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);
        assert!(loaded.is_empty());
        assert!(failures.is_empty());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_projects_returns_all_sorted_by_folder_name() {
        let base = unique_temp_dir("proj-many");
        for (id, n) in [("c", 3), ("a", 1), ("b", 2)] {
            save_project_in(&base, id, &doc(n)).unwrap();
        }
        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);
        assert!(failures.is_empty());
        assert_eq!(
            loaded,
            vec![
                ("a".to_string(), doc(1)),
                ("b".to_string(), doc(2)),
                ("c".to_string(), doc(3)),
            ]
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_projects_skips_corrupt_folder_and_reports_it() {
        let base = unique_temp_dir("proj-corrupt");
        save_project_in(&base, "good", &doc(1)).unwrap();
        let bad = project_file(&base, "bad");
        fs::create_dir_all(bad.parent().unwrap()).unwrap();
        fs::write(&bad, "{\"broken\": ").unwrap();

        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);

        assert_eq!(loaded, vec![("good".to_string(), doc(1))]);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, bad);
        assert!(!failures[0].message.is_empty());
        // The corrupt file is left untouched.
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{\"broken\": ");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_projects_reports_folder_without_project_file() {
        let base = unique_temp_dir("proj-nofile");
        let dir = project_dir(&base, "hollow");
        fs::create_dir_all(&dir).unwrap();

        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);

        assert!(loaded.is_empty());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, dir.join("project.json"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_projects_ignores_stray_files_in_projects_dir() {
        let base = unique_temp_dir("proj-stray");
        save_project_in(&base, "p1", &doc(1)).unwrap();
        fs::write(base.join("projects").join("notes.txt"), "hi").unwrap();

        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);

        assert_eq!(loaded.len(), 1);
        assert!(failures.is_empty());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_projects_reports_unreadable_projects_path() {
        let base = unique_temp_dir("proj-notdir");
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("projects"), "not a dir").unwrap();

        let (loaded, failures): (Vec<(String, Doc)>, _) = load_projects_from(&base);

        assert!(loaded.is_empty());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, base.join("projects"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn project_files_round_trip_and_default_when_missing_or_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let missing: Vec<u32> = load_project_file(base, "p1", "x.json", "the test data");
        assert!(missing.is_empty());

        save_project_file(base, "p1", "x.json", &vec![1_u32, 2]).unwrap();
        assert!(project_dir(base, "p1").join("x.json").is_file());
        let loaded: Vec<u32> = load_project_file(base, "p1", "x.json", "the test data");
        assert_eq!(loaded, [1, 2]);

        let invalid: Vec<u32> = load_project_file(base, "../p1", "x.json", "the test data");
        assert!(invalid.is_empty());
        let error = save_project_file(base, "../p1", "x.json", &1).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn an_unreadable_project_file_gives_the_default() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(project_dir(dir.path(), "p1")).unwrap();
        fs::write(project_dir(dir.path(), "p1").join("x.json"), "{ nope").unwrap();
        let loaded: Vec<u32> = load_project_file(dir.path(), "p1", "x.json", "the test data");
        assert!(loaded.is_empty());
    }

    #[test]
    fn now_is_after_2020() {
        assert!(now_secs() > 1_577_836_800);
    }
}
