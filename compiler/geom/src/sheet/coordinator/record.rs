use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::key::Key;
use crate::sheet::ops::{Author, Dropped, SheetOp};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize,
)]
pub struct Revision(pub u64);

impl Revision {
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    pub(super) const fn before(self) -> Self {
        Self(self.0.saturating_sub(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub struct Writer {
    pub id: String,
    pub kind: Author,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Edit {
    pub ops: Vec<SheetOp>,
    #[serde(default)]
    pub view: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    Edit(Edit),
    Undo,
    TakeBack(Revision),
}

impl Work {
    pub(super) fn digest(&self) -> Result<[u8; 32], serde_json::Error> {
        Ok(Sha256::digest(serde_json::to_vec(self)?).into())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Batch {
    pub writer: Writer,
    pub key: String,
    pub base: Revision,
    pub work: Work,
}

impl Batch {
    pub(super) fn id(&self) -> (Writer, String) {
        (self.writer.clone(), self.key.clone())
    }

    pub(super) fn signed(&self) -> Self {
        let mut out = self.clone();
        if let Work::Edit(edit) = &mut out.work {
            for op in &mut edit.ops {
                op.author = self.writer.kind;
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Change<S> {
    pub key: Key,
    pub before: Option<S>,
    pub after: Option<S>,
}

impl<S: Clone> Change<S> {
    pub(super) fn reversed(&self) -> Self {
        Self {
            key: self.key.clone(),
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Entry<S> {
    pub revision: Revision,
    pub batch: Batch,
    pub changes: Vec<Change<S>>,
    pub reads: BTreeSet<Key>,
    pub undoes: Option<Revision>,
    #[serde(default)]
    pub next_handle: Option<u64>,
}

impl<S> Entry<S> {
    pub(super) fn touches(&self, keys: &BTreeSet<Key>) -> bool {
        self.changes.iter().any(|change| keys.contains(&change.key))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Refusal {
    Conflict {
        with: Vec<Revision>,
    },
    Blocked {
        dropped: Vec<Dropped>,
        with: Vec<Revision>,
    },
    CannotSave {
        reason: String,
    },
    NothingToUndo,
    NeededBy {
        undoing: Revision,
        by: Vec<Revision>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Landed {
        revision: Revision,
        conflicts: Vec<Revision>,
        dropped: Vec<Dropped>,
        handle_map: BTreeMap<String, String>,
    },
    Refused {
        at: Revision,
        why: Refusal,
    },
    Reload {
        head: Revision,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Receipt {
    pub writer: Writer,
    pub key: String,
    pub digest: [u8; 32],
    pub base: Revision,
    pub verdict: Verdict,
}

impl Receipt {
    pub(super) fn id(&self) -> (Writer, String) {
        (self.writer.clone(), self.key.clone())
    }

    pub(super) const fn landed(&self) -> Option<Revision> {
        match &self.verdict {
            Verdict::Landed { revision, .. } => Some(*revision),
            Verdict::Refused { .. } | Verdict::Reload { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Record<S> {
    pub receipt: Receipt,
    pub entry: Option<Entry<S>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CatchUp<S> {
    Entries(Vec<Entry<S>>),
    Reload,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Answer<S> {
    pub verdict: Verdict,
    pub missed: CatchUp<S>,
}
