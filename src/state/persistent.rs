use super::storage::{self, LoadFailure, SaveFailure};
use serde::{de::DeserializeOwned, Serialize};

pub trait Persistent: Serialize + DeserializeOwned + Default {
    fn filename() -> &'static str;

    fn load() -> (Self, Option<LoadFailure>) {
        storage::load(Self::filename())
    }

    fn save(&self) -> Option<SaveFailure> {
        storage::save(Self::filename(), self)
    }
}
