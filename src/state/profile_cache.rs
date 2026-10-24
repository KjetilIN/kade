//! The last cardinality and data-health profile (#219), cached per project
//! in `~/.kade/projects/<id>/profile.json` so the overlay survives restarts
//! without re-running its queries.

use std::path::Path;

use super::storage;
use crate::db::profile::Profile;

const FILENAME: &str = "profile.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Cache {
    profile: Option<Profile>,
}

pub fn load(project_id: &str) -> Option<Profile> {
    load_from(&storage::base_dir(), project_id)
}

pub fn save(project_id: &str, profile: &Profile) -> std::io::Result<()> {
    save_to(&storage::base_dir(), project_id, profile)
}

fn load_from(base: &Path, project_id: &str) -> Option<Profile> {
    if !storage::is_valid_project_id(project_id) {
        return None;
    }
    let path = storage::project_dir(base, project_id).join(FILENAME);
    let (cache, failure): (Cache, _) = storage::load_from(&path);
    if let Some(failure) = failure {
        eprintln!("kade: ignoring the cached profile: {}", failure.message);
    }
    cache.profile
}

fn save_to(base: &Path, project_id: &str, profile: &Profile) -> std::io::Result<()> {
    if !storage::is_valid_project_id(project_id) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid project id {project_id:?}"),
        ));
    }
    let cache = Cache {
        profile: Some(profile.clone()),
    };
    storage::save_file_in(&storage::project_dir(base, project_id), FILENAME, &cache)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_round_trips_through_the_project_folder() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(load_from(base.path(), "proj-1"), None);
        let profile = Profile {
            computed_at: 42,
            ..Profile::default()
        };
        save_to(base.path(), "proj-1", &profile).unwrap();
        assert!(base.path().join("projects/proj-1/profile.json").exists());
        assert_eq!(load_from(base.path(), "proj-1"), Some(profile.clone()));
        assert!(save_to(base.path(), "../escape", &profile).is_err());
    }
}
