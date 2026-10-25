//! An in-memory credential store for tests, which can be told to fail.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::store::{Store, StoreError};

#[derive(Default, Clone)]
pub struct MemoryStore {
    pub entries: Arc<Mutex<HashMap<String, String>>>,
    pub writes: Arc<AtomicUsize>,
    /// Every call fails with this.
    pub fail: Option<StoreError>,
    /// Reads of these accounts fail.
    pub unreadable: Vec<String>,
}

impl MemoryStore {
    pub fn with(entries: &[(&str, &str)]) -> Self {
        let store = Self::default();
        store
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(
                entries
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
            );
        store
    }

    pub fn get_raw(&self, account: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(account)
            .cloned()
    }

    pub fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<(), StoreError> {
        self.fail.clone().map_or(Ok(()), Err)
    }
}

impl Store for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        self.check()?;
        if self.unreadable.iter().any(|a| a == account) {
            return Err(StoreError::Failed("access denied".into()));
        }
        Ok(self.get_raw(account))
    }

    fn set(&self, account: &str, value: &str) -> Result<(), StoreError> {
        self.check()?;
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), StoreError> {
        self.check()?;
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(account);
        Ok(())
    }
}
