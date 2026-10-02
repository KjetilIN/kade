use serde::{de::DeserializeOwned, Serialize};
use std::{fs, path::PathBuf};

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

fn path_for(filename: &str) -> PathBuf {
    let dir = base_dir();
    fs::create_dir_all(&dir).ok();
    dir.join(filename)
}

pub fn load<T: DeserializeOwned + Default>(filename: &str) -> T {
    fs::read_to_string(path_for(filename))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(filename: &str, value: &T) {
    if let Ok(json) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path_for(filename), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
