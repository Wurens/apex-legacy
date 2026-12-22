//! Manual, per-profile journal. No game files or EA account data are needed.
use crate::{config::Store, library, paths, storage, Error, Result};
use serde::{Deserialize, Serialize};

const HISTORY: usize = 50;
const LIMIT: u32 = 500;

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Add { count: u32 },
    Baseline { count: Option<u32> },
    Shards,
    Undo,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
struct Counts {
    // None means we started mid-cycle and do not know the prior count.
    baseline: Option<u32>,
    recorded: u32,
}

impl Counts {
    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Add { count } if (1..=LIMIT).contains(&count) => {
                self.recorded = self
                    .recorded
                    .checked_add(count)
                    .ok_or(Error::Invalid("pack_count"))?;
            }
            Action::Baseline { count } if count.is_none_or(|n| n < LIMIT) => self.baseline = count,
            Action::Shards => {
                *self = Self {
                    baseline: Some(0),
                    recorded: 0,
                }
            }
            _ => return Err(Error::Invalid("pack_count")),
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug)]
struct Entry {
    created_at: u64,
    action: Action,
}

#[derive(Default, Serialize, Deserialize, Debug)]
struct Journal {
    revision: u32,
    initial: Counts,
    history: Vec<Entry>,
}

#[derive(Serialize, Debug)]
pub struct Tracker {
    revision: u32,
    baseline: Option<u32>,
    recorded: u32,
    total: Option<u32>,
    remaining: Option<u32>,
    history: Vec<Entry>,
}

impl Journal {
    fn counts(&self) -> Result<Counts> {
        let mut counts = self.initial;
        if self.history.len() > HISTORY || counts.baseline.is_some_and(|n| n >= LIMIT) {
            return Err(Error::Invalid("metadata"));
        }
        for entry in &self.history {
            counts.apply(entry.action)?;
        }
        Ok(counts)
    }
}

pub fn tracker(store: &Store, revision: Option<u32>, action: Option<Action>) -> Result<Tracker> {
    let _lock = storage::Lock::acquire(&store.root)?;
    let path = paths::child(&store.root, "packs.json")?;
    let mut journal: Journal = if path.try_exists()? {
        storage::read_json(&path)?
    } else {
        Journal::default()
    };
    let mut counts = journal.counts()?;
    if let Some(action) = action {
        if revision != Some(journal.revision) {
            return Err(Error::Conflict("packs_changed"));
        }
        if matches!(action, Action::Undo) {
            journal.history.pop().ok_or(Error::Invalid("pack_count"))?;
            counts = journal.counts()?;
        } else {
            counts.apply(action)?;
            if journal.history.len() == HISTORY {
                journal.initial.apply(journal.history.remove(0).action)?;
            }
            journal.history.push(Entry {
                created_at: library::now(),
                action,
            });
        }
        journal.revision = journal
            .revision
            .checked_add(1)
            .ok_or(Error::Invalid("metadata"))?;
        storage::atomic_json(&path, &journal)?;
    }
    let total = counts.baseline.map(|n| n.saturating_add(counts.recorded));
    Ok(Tracker {
        revision: journal.revision,
        baseline: counts.baseline,
        recorded: counts.recorded,
        total,
        remaining: total.map(|n| LIMIT.saturating_sub(n)),
        history: journal.history,
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;
    use Action::*;

    fn change(store: &Store, revision: u32, action: Action) -> Tracker {
        tracker(store, Some(revision), Some(action)).unwrap()
    }

    #[test]
    fn late_baseline_does_not_replace_openings_or_modify_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let settings = dir.path().join("settings.json");
        let before = fs::read(&settings).unwrap();
        let empty = tracker(&store, None, None).unwrap();
        assert_eq!(empty.remaining, None);
        assert!(!dir.path().join("packs.json").exists());
        let first = change(&store, 0, Add { count: 17 });
        assert_eq!(
            (first.recorded, first.total, first.remaining),
            (17, None, None)
        );
        change(&store, 1, Baseline { count: Some(480) });
        let reopened = Store::open(dir.path()).unwrap();
        let loaded = tracker(&reopened, None, None).unwrap();
        assert_eq!((loaded.total, loaded.remaining), (Some(497), Some(3)));
        assert_eq!(
            change(&reopened, 2, Baseline { count: Some(0) }).total,
            Some(17)
        );
        assert_eq!(
            change(&reopened, 3, Baseline { count: None }).remaining,
            None
        );
        assert_eq!(fs::read(settings).unwrap(), before);
    }

    #[test]
    fn crossing_threshold_never_infers_a_drop_and_shards_can_be_undone() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        change(&store, 0, Baseline { count: Some(499) });
        assert_eq!(change(&store, 1, Add { count: 1 }).remaining, Some(0));
        let over = change(&store, 2, Add { count: 5 });
        assert_eq!((over.total, over.remaining), (Some(505), Some(0)));
        let reset = change(&store, 3, Shards);
        assert_eq!((reset.recorded, reset.remaining), (0, Some(500)));
        assert_eq!(change(&store, 4, Undo).total, Some(505));
        assert_eq!(change(&store, 5, Undo).total, Some(500));
    }

    #[test]
    fn stale_or_invalid_changes_and_corrupt_journal_never_overwrite_data() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(tracker(&store, Some(0), Some(Undo)).is_err());
        change(&store, 0, Add { count: 1 });
        let path = dir.path().join("packs.json");
        let before = fs::read(&path).unwrap();
        for action in [
            Add { count: 0 },
            Add { count: 501 },
            Baseline { count: Some(500) },
        ] {
            assert!(tracker(&store, Some(1), Some(action)).is_err());
        }
        assert!(matches!(
            tracker(&store, Some(0), Some(Shards)),
            Err(Error::Conflict("packs_changed"))
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(&path, b"{").unwrap();
        assert!(tracker(&store, Some(1), Some(Shards)).is_err());
        assert_eq!(fs::read(path).unwrap(), b"{");
    }

    #[test]
    fn keeping_fifty_actions_preserves_earlier_counts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        change(&store, 0, Baseline { count: Some(42) });
        for revision in 1..=51 {
            change(&store, revision, Add { count: 2 });
        }
        let result = tracker(&store, None, None).unwrap();
        assert_eq!(result.history.len(), HISTORY);
        assert_eq!(result.total, Some(144));
        assert_eq!(change(&store, 52, Undo).total, Some(142));
    }
}
