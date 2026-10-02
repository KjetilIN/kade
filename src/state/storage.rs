use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

fn resolve_base_dir(home: Option<PathBuf>) -> PathBuf {
    let root = match home {
        Some(h) => h,
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    root.join(".kade")
}

fn base_dir() -> PathBuf {
    resolve_base_dir(dirs::home_dir())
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

fn path_for(filename: &str) -> PathBuf {
    path_in(&base_dir(), filename)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadFailure {
    pub path: PathBuf,
    pub message: String,
}

fn load_from<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<LoadFailure>) {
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

pub fn load<T: DeserializeOwned + Default>(filename: &str) -> (T, Option<LoadFailure>) {
    load_from(&path_for(filename))
}

pub fn save<T: Serialize>(filename: &str, value: &T) {
    if let Ok(json) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path_for(filename), json);
    }
}

#[cfg(test)]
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
}
