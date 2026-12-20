use crate::{config::Store, library, storage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Imported,
    Installed,
    Restored,
    Removed,
    Recovered,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity {
    pub kind: Kind,
    pub created_at: u64,
}

pub fn list(store: &Store) -> Vec<Activity> {
    let path = store.root.join("activity.json");
    if path.exists() {
        storage::read_json(&path).unwrap_or_default()
    } else {
        Vec::new()
    }
}
/// Caller holds the operation lock. An activity-log failure never changes the
/// result of an already committed game operation.
pub(crate) fn record(store: &Store, kind: Kind) {
    let mut entries = list(store);
    entries.insert(
        0,
        Activity {
            kind,
            created_at: library::now(),
        },
    );
    entries.truncate(50);
    if storage::atomic_json(&store.root.join("activity.json"), &entries).is_err() {
        tracing::warn!("activity_log_write_failed");
    }
}
