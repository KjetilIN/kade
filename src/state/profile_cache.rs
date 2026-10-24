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
    let cache: Cache = storage::load_project_file(base, project_id, FILENAME, "the cached profile");
    cache.profile
}

fn save_to(base: &Path, project_id: &str, profile: &Profile) -> std::io::Result<()> {
    let cache = Cache {
        profile: Some(profile.clone()),
    };
    storage::save_project_file(base, project_id, FILENAME, &cache)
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
