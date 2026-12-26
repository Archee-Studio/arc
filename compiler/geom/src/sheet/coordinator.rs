mod key;
mod record;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

pub use key::{Key, Name};
pub use record::{
    Answer, Batch, CatchUp, Change, Edit, Entry, Receipt, Record, Refusal, Revision, Verdict, Work,
    Writer,
};

use crate::sheet::ops::{Author, Dropped};

pub trait Drawing: Debug {
    type State: Clone + Debug + PartialEq;

    fn draft(&self, edit: &Edit) -> Draft<Self::State>;
    fn state(&self, key: &Key) -> Option<Self::State>;
    fn apply(&mut self, changes: &[Change<Self::State>], next_handle: Option<u64>);

    fn keeps(
        &self,
        _changes: &[Change<Self::State>],
        _next_handle: Option<u64>,
    ) -> Result<(), CannotSave> {
        Ok(())
    }

    fn differs(&self, changes: &[Change<Self::State>]) -> Option<Key> {
        changes
            .iter()
            .find(|own| self.state(&own.key) != own.before)
            .map(|own| own.key.clone())
    }

    fn recall(&mut self, _entry: &Entry<Self::State>) {}
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CannotSave(pub String);

#[derive(Clone, Debug)]
pub struct Draft<S> {
    pub after: BTreeMap<Key, Option<S>>,
    pub reads: BTreeSet<Key>,
    pub dropped: Vec<Dropped>,
    pub handle_map: BTreeMap<String, String>,
    pub next_handle: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Stored<D: Drawing> {
    pub drawing: D,
    pub at: Revision,
    pub floor: Revision,
    pub entries: Vec<Entry<D::State>>,
    pub receipts: Vec<Receipt>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision<S> {
    Settled(Answer<S>),
    Store(Box<Record<S>>),
    Waiting,
}

#[derive(Debug, thiserror::Error)]
pub enum CoordinatorError {
    #[error("key {key} already names another batch by {writer}")]
    KeyReused { writer: String, key: String },
    #[error("batch {key} by {writer} was settled while this decision waited")]
    AlreadySettled { writer: String, key: String },
    #[error("revision {} cannot follow {}", got.0, head.0)]
    OutOfTurn { got: Revision, head: Revision },
    #[error("revision {} expects another state of {key:?} than the drawing holds", revision.0)]
    Diverged { revision: Revision, key: Key },
    #[error("revision {} has no receipt", .0.0)]
    NoReceipt(Revision),
    #[error("a drawing kept at revision {} does not fit a log from {} to {}", at.0, floor.0, head.0)]
    Checkpoint {
        at: Revision,
        floor: Revision,
        head: Revision,
    },
    #[error("the batch cannot be fingerprinted")]
    Fingerprint(#[from] serde_json::Error),
}

#[derive(Debug)]
pub struct Coordinator<D: Drawing> {
    drawing: D,
    floor: Revision,
    entries: Vec<Entry<D::State>>,
    receipts: BTreeMap<(Writer, String), Receipt>,
    waiting: BTreeSet<(Writer, String)>,
}

impl<D: Drawing> Coordinator<D> {
    pub fn new(drawing: D) -> Self {
        Self {
            drawing,
            floor: Revision::default(),
            entries: Vec::new(),
            receipts: BTreeMap::new(),
            waiting: BTreeSet::new(),
        }
    }

    pub fn open(stored: Stored<D>) -> Result<Self, CoordinatorError> {
        let Stored {
            drawing,
            at,
            floor,
            entries,
            receipts,
        } = stored;
        let landed: BTreeSet<Revision> = receipts.iter().filter_map(Receipt::landed).collect();
        let mut out = Self {
            drawing,
            floor,
            entries: Vec::with_capacity(entries.len()),
            receipts: receipts.into_iter().map(|own| (own.id(), own)).collect(),
            waiting: BTreeSet::new(),
        };
        for entry in entries.iter().rev().filter(|own| own.revision <= at) {
            out.drawing.recall(entry);
        }
        for entry in entries {
            out.follows(entry.revision)?;
            if !landed.contains(&entry.revision) {
                return Err(CoordinatorError::NoReceipt(entry.revision));
            }
            if entry.revision > at {
                out.fits(&entry)?;
                out.drawing.apply(&entry.changes, entry.next_handle);
            }
            out.entries.push(entry);
        }
        let head = out.head();
        if at < floor || at > head {
            return Err(CoordinatorError::Checkpoint { at, floor, head });
        }
        if let Some(lost) = landed.last().filter(|last| **last > head) {
            return Err(CoordinatorError::OutOfTurn { got: *lost, head });
        }
        Ok(out)
    }

    pub const fn drawing(&self) -> &D {
        &self.drawing
    }

    pub fn checkpoint<T>(&mut self, save: impl FnOnce(&mut D) -> T) -> (Revision, T) {
        (self.head(), save(&mut self.drawing))
    }

    pub const fn floor(&self) -> Revision {
        self.floor
    }

    pub fn head(&self) -> Revision {
        self.entries.last().map_or(self.floor, |last| last.revision)
    }

    pub fn landing(&self, revision: Revision) -> Option<&Verdict> {
        self.receipts
            .values()
            .find(|own| own.landed() == Some(revision))
            .map(|own| &own.verdict)
    }

    pub fn undone_by(&self, revision: Revision) -> Option<Revision> {
        let entry = self
            .entries
            .iter()
            .rev()
            .find(|own| own.revision == revision);
        entry?.undoes
    }

    pub fn settled(&self, batch: &Batch) -> Result<Option<Answer<D::State>>, CoordinatorError> {
        let Some(held) = self.receipts.get(&batch.id()) else {
            return Ok(None);
        };
        if held.digest != batch.work.digest()? {
            return Err(CoordinatorError::KeyReused {
                writer: batch.writer.id.clone(),
                key: batch.key.clone(),
            });
        }
        Ok(Some(self.answer(batch.base, &held.verdict)))
    }

    pub fn decide(&mut self, batch: &Batch) -> Result<Decision<D::State>, CoordinatorError> {
        if let Some(answer) = self.settled(batch)? {
            return Ok(Decision::Settled(answer));
        }
        let (id, digest) = (batch.id(), batch.work.digest()?);
        if self.waiting.contains(&id) {
            return Ok(Decision::Waiting);
        }
        let head = self.head();
        if batch.base < self.floor || batch.base > head {
            return Ok(Decision::Settled(Answer {
                verdict: Verdict::Reload { head },
                missed: CatchUp::Reload,
            }));
        }
        let (verdict, mut entry) = match &batch.work {
            Work::Edit(edit) => self.edit(batch, edit),
            Work::Undo => self.undo(batch, None),
            Work::TakeBack(revision) => self.undo(batch, Some(*revision)),
        };
        if let Some(entry) = &mut entry {
            self.fits(entry)?;
            for change in entry.changes.iter_mut().filter(|_| entry.undoes.is_some()) {
                change.before = self.drawing.state(&change.key);
            }
        }
        self.waiting.insert(id);
        Ok(Decision::Store(Box::new(Record {
            receipt: Receipt {
                writer: batch.writer.clone(),
                key: batch.key.clone(),
                digest,
                base: batch.base,
                verdict,
            },
            entry,
        })))
    }

    pub fn commit(
        &mut self,
        record: Record<D::State>,
    ) -> Result<Answer<D::State>, CoordinatorError> {
        let Record { receipt, entry } = record;
        let id = receipt.id();
        if self.receipts.contains_key(&id) {
            return Err(CoordinatorError::AlreadySettled {
                writer: id.0.id,
                key: id.1,
            });
        }
        if let Some(entry) = entry {
            self.follows(entry.revision)?;
            self.fits(&entry)?;
            self.drawing.apply(&entry.changes, entry.next_handle);
            self.entries.push(entry);
        }
        let answer = self.answer(receipt.base, &receipt.verdict);
        self.waiting.remove(&id);
        self.receipts.insert(id, receipt);
        Ok(answer)
    }

    pub fn release(&mut self, record: &Record<D::State>) {
        self.waiting.remove(&record.receipt.id());
    }

    pub fn since(&self, revision: Revision) -> CatchUp<D::State> {
        if revision > self.head() {
            return CatchUp::Reload;
        }
        self.between(revision, self.head())
    }

    pub fn trim(&mut self, floor: Revision) {
        let floor = floor.min(self.head());
        let kept = self.entries.partition_point(|own| own.revision <= floor);
        self.entries.drain(..kept);
        self.floor = self.floor.max(floor);
    }

    fn edit(&self, batch: &Batch, edit: &Edit) -> (Verdict, Option<Entry<D::State>>) {
        let draft = self.drawing.draft(edit);
        let changes: Vec<Change<D::State>> = draft
            .after
            .into_iter()
            .map(|(key, after)| Change {
                before: self.drawing.state(&key),
                key,
                after,
            })
            .filter(|change| change.before != change.after)
            .collect();
        let mut footprint = key::named(&edit.ops);
        footprint.extend(draft.reads);
        footprint.extend(changes.iter().map(|change| change.key.clone()));
        let person = batch.writer.kind == Author::User;
        let conflicts: Vec<Revision> = self
            .after(batch.base)
            .iter()
            .filter(|own| !(person && own.batch.writer == batch.writer))
            .filter(|own| own.touches(&footprint))
            .map(|own| own.revision)
            .collect();
        let refused = |why| {
            let at = self.head();
            (Verdict::Refused { at, why }, None)
        };
        if !person && !conflicts.is_empty() {
            return refused(Refusal::Conflict { with: conflicts });
        }
        let nothing = draft.dropped.len() >= edit.ops.len();
        if nothing || (!person && !draft.dropped.is_empty()) {
            return refused(Refusal::Blocked {
                dropped: draft.dropped,
                with: conflicts,
            });
        }
        if let Err(CannotSave(reason)) = self.keeps(&changes, draft.next_handle) {
            return refused(Refusal::CannotSave { reason });
        }
        for change in &changes {
            footprint.remove(&change.key);
        }
        let revision = self.head().next();
        let verdict = Verdict::Landed {
            revision,
            conflicts,
            dropped: draft.dropped,
            handle_map: draft.handle_map,
        };
        let entry = Entry {
            revision,
            batch: batch.signed(),
            changes,
            reads: footprint,
            undoes: None,
            next_handle: draft.next_handle,
        };
        (verdict, Some(entry))
    }

    fn undo(&self, batch: &Batch, only: Option<Revision>) -> (Verdict, Option<Entry<D::State>>) {
        let undone: BTreeSet<Revision> = self.entries.iter().filter_map(|own| own.undoes).collect();
        let stands =
            |own: &&Entry<D::State>| own.undoes.is_none() && !undone.contains(&own.revision);
        let refused = |why| {
            let at = self.head();
            (Verdict::Refused { at, why }, None)
        };
        let Some(target) = self
            .entries
            .iter()
            .rev()
            .filter(stands)
            .filter(|own| only.is_none_or(|only| own.revision == only))
            .find(|own| own.batch.writer == batch.writer)
        else {
            return refused(Refusal::NothingToUndo);
        };
        let touched: BTreeSet<Key> = target.changes.iter().map(|own| own.key.clone()).collect();
        let needed: Vec<Revision> = self
            .after(target.revision)
            .iter()
            .filter(stands)
            .filter(|own| own.touches(&touched) || !own.reads.is_disjoint(&touched))
            .map(|own| own.revision)
            .collect();
        if !needed.is_empty() {
            return refused(Refusal::NeededBy {
                undoing: target.revision,
                by: needed,
            });
        }
        let changes: Vec<_> = target.changes.iter().map(Change::reversed).collect();
        if let Err(CannotSave(reason)) = self.keeps(&changes, None) {
            return refused(Refusal::CannotSave { reason });
        }
        let revision = self.head().next();
        let verdict = Verdict::Landed {
            revision,
            conflicts: Vec::new(),
            dropped: Vec::new(),
            handle_map: BTreeMap::new(),
        };
        let entry = Entry {
            revision,
            batch: batch.clone(),
            changes,
            reads: BTreeSet::new(),
            undoes: Some(target.revision),
            next_handle: None,
        };
        (verdict, Some(entry))
    }

    fn answer(&self, base: Revision, verdict: &Verdict) -> Answer<D::State> {
        let missed = match verdict {
            Verdict::Landed { revision, .. } => self.between(base, revision.before()),
            Verdict::Refused { at, .. } => self.between(base, *at),
            Verdict::Reload { .. } => CatchUp::Reload,
        };
        Answer {
            verdict: verdict.clone(),
            missed,
        }
    }

    fn after(&self, revision: Revision) -> &[Entry<D::State>] {
        let from = self.entries.partition_point(|own| own.revision <= revision);
        self.entries.get(from..).unwrap_or_default()
    }

    fn between(&self, base: Revision, last: Revision) -> CatchUp<D::State> {
        if base < self.floor {
            return CatchUp::Reload;
        }
        let missed = self.after(base).iter();
        CatchUp::Entries(
            missed
                .take_while(|own| own.revision <= last)
                .cloned()
                .collect(),
        )
    }

    fn follows(&self, got: Revision) -> Result<(), CoordinatorError> {
        let head = self.head();
        if got == head.next() {
            Ok(())
        } else {
            Err(CoordinatorError::OutOfTurn { got, head })
        }
    }

    fn keeps(
        &self,
        changes: &[Change<D::State>],
        next_handle: Option<u64>,
    ) -> Result<(), CannotSave> {
        if changes.is_empty() {
            return Ok(());
        }
        self.drawing.keeps(changes, next_handle)
    }

    fn fits(&self, entry: &Entry<D::State>) -> Result<(), CoordinatorError> {
        let odd = self.drawing.differs(&entry.changes);
        odd.map_or(Ok(()), |key| {
            Err(CoordinatorError::Diverged {
                revision: entry.revision,
                key,
            })
        })
    }
}
