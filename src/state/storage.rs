use serde::{de::DeserializeOwned, Serialize};
use std::{fs, path::PathBuf};

fn base_dir() -> PathBuf {
    dirs::home_dir().expect("no home dir").join(".kade")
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
