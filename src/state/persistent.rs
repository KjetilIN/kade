use super::storage;
use serde::{de::DeserializeOwned, Serialize};

pub trait Persistent: Serialize + DeserializeOwned + Default {
    fn filename() -> &'static str;

    fn load() -> Self {
        storage::load(Self::filename())
    }

    fn save(&self) {
        storage::save(Self::filename(), self)
    }
}
