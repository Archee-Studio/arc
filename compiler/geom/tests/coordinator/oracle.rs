use std::collections::{BTreeMap, BTreeSet};

use arc_geom::sheet::ops::Author;
use arc_geom::sheet::{
    Batch, Drawing as _, Edit, Entry, Key, Record, Revision, Verdict, Work, Writer,
};

use crate::model::{Sheet, State};

type Told<T> = Result<T, String>;
type Id = (Writer, String);

pub(crate) struct History {
    start: Sheet,
    entries: Vec<Entry<State>>,
    verdicts: BTreeMap<Id, Verdict>,
    issued: BTreeMap<Id, Batch>,
    told: BTreeMap<Id, Verdict>,
    gave_up: BTreeSet<Id>,
}

pub(crate) struct Last {
    pub(crate) sheet: Sheet,
    pub(crate) head: Revision,
    pub(crate) merged: u64,
    pub(crate) undone: u64,
}

impl History {
    pub(crate) fn new(start: Sheet) -> Self {
        Self {
            start,
            entries: Vec::new(),
            verdicts: BTreeMap::new(),
            issued: BTreeMap::new(),
            told: BTreeMap::new(),
            gave_up: BTreeSet::new(),
        }
    }

    pub(crate) fn issued(&mut self, batch: &Batch) {
        let id = (batch.writer.clone(), batch.key.clone());
        self.issued.insert(id, batch.clone());
    }

    pub(crate) fn gave_up(&mut self, writer: &Writer, key: &str) {
        self.gave_up.insert((writer.clone(), key.to_owned()));
    }

    pub(crate) fn stored(&mut self, record: &Record<State>) -> Told<()> {
        let id = (record.receipt.writer.clone(), record.receipt.key.clone());
        let verdict = record.receipt.verdict.clone();
        if self.verdicts.insert(id.clone(), verdict).is_some() {
            return Err(format!("{id:?} was applied twice"));
        }
        self.entries.extend(record.entry.clone());
        Ok(())
    }

    pub(crate) fn told(&mut self, writer: &Writer, key: &str, verdict: &Verdict) -> Told<()> {
        let id = (writer.clone(), key.to_owned());
        match self.told.insert(id, verdict.clone()) {
            Some(first) if first != *verdict => Err(format!(
                "{} was told {first:?}, then {verdict:?}, for {key}",
                writer.id
            )),
            _ => Ok(()),
        }
    }
}

pub(crate) fn judged(history: &History) -> Told<Last> {
    let sheets = replayed(history)?;
    answers(history)?;
    let (mut merged, mut undone) = (0, 0);
    for (at, entry) in history.entries.iter().enumerate() {
        match &entry.batch.work {
            Work::Edit(edit) => {
                merged += u64::from(edited(history, &sheets, entry, edit)?);
            }
            Work::Undo | Work::TakeBack(_) => {
                taken_back(history, &sheets, at, entry)?;
                undone += 1;
            }
        }
    }
    Ok(Last {
        sheet: sheets.last().cloned().ok_or("there is no sheet")?,
        head: history
            .entries
            .last()
            .map_or_else(Revision::default, |own| own.revision),
        merged,
        undone,
    })
}

fn replayed(history: &History) -> Told<Vec<Sheet>> {
    let mut sheets = vec![history.start.clone()];
    let mut sheet = history.start.clone();
    for (at, entry) in history.entries.iter().enumerate() {
        if entry.revision.0 != u64::try_from(at).unwrap() + 1 {
            return Err(format!("{:?} is entry {at} of the log", entry.revision));
        }
        for change in &entry.changes {
            if sheet.state(&change.key) != change.before {
                return Err(format!("{:?} was not made on this sheet", entry.revision));
            }
        }
        sheet.apply(&entry.changes, entry.next_handle);
        sheets.push(sheet.clone());
    }
    Ok(sheets)
}

fn answers(history: &History) -> Told<()> {
    for (id, told) in &history.told {
        if history.verdicts.get(id) != Some(told) {
            return Err(format!("{id:?} was told {told:?}, which was never stored"));
        }
        if let Verdict::Landed { revision, .. } = told {
            let held = history
                .entries
                .iter()
                .find(|own| own.revision == *revision)
                .is_some_and(|own| (&own.batch.writer, &own.batch.key) == (&id.0, &id.1));
            if !held {
                return Err(format!(
                    "{id:?} was told {revision:?}, which is not its own"
                ));
            }
        }
    }
    for id in history.issued.keys() {
        if history.told.contains_key(id) == history.gave_up.contains(id) {
            return Err(format!("{id:?} has no single end"));
        }
    }
    Ok(())
}

fn sheet_at(sheets: &[Sheet], revision: Revision) -> Told<&Sheet> {
    sheets
        .get(usize::try_from(revision.0).unwrap())
        .ok_or_else(|| format!("there is no {revision:?}"))
}

fn unmoved(seen: &Sheet, stood: &Sheet, entry: &Entry<State>, edit: &Edit) -> bool {
    let kept = entry
        .changes
        .iter()
        .all(|own| seen.state(&own.key) == own.before);
    let reads = seen.draft(edit).reads;
    let known = reads
        .iter()
        .filter(|key| seen.state(key).is_some() || !matches!(key, Key::Entity(_)));
    kept && known
        .into_iter()
        .all(|key| seen.state(key) == stood.state(key))
}

fn edited(history: &History, sheets: &[Sheet], entry: &Entry<State>, edit: &Edit) -> Told<bool> {
    let id = (entry.batch.writer.clone(), entry.batch.key.clone());
    let issued = history
        .issued
        .get(&id)
        .ok_or_else(|| format!("nobody sent {id:?}"))?;
    let person = entry.batch.writer.kind == Author::User;
    let base = if person {
        entry.batch.base
    } else {
        issued.base
    };
    let before = Revision(entry.revision.0 - 1);
    let (seen, stood) = (sheet_at(sheets, base)?, sheet_at(sheets, before)?);
    let between: Vec<&Entry<State>> = history
        .entries
        .iter()
        .filter(|own| own.revision > base && own.revision < entry.revision)
        .collect();
    let mine = between
        .iter()
        .any(|own| own.batch.writer == entry.batch.writer);
    let same = unmoved(seen, stood, entry, edit);
    let warned = matches!(
        history.verdicts.get(&id),
        Some(Verdict::Landed { conflicts, .. }) if !conflicts.is_empty()
    );
    if !same && !person {
        return Err(format!(
            "{:?} by an agent went over a change it never saw at {base:?}",
            entry.revision
        ));
    }
    if !same && !mine && !warned {
        return Err(format!(
            "{:?} went over a change its writer never saw at {base:?} in silence",
            entry.revision
        ));
    }
    Ok(!person && !between.is_empty())
}

fn standing(entries: &[Entry<State>]) -> Vec<&Entry<State>> {
    let undone: BTreeSet<Revision> = entries.iter().filter_map(|own| own.undoes).collect();
    entries
        .iter()
        .filter(|own| own.undoes.is_none() && !undone.contains(&own.revision))
        .collect()
}

fn taken_back(history: &History, sheets: &[Sheet], at: usize, entry: &Entry<State>) -> Told<()> {
    let stands = standing(&history.entries[..at]);
    let target = stands
        .iter()
        .rev()
        .filter(|own| match entry.batch.work {
            Work::TakeBack(only) => own.revision == only,
            _ => true,
        })
        .find(|own| own.batch.writer == entry.batch.writer)
        .ok_or_else(|| format!("{:?} undid nothing", entry.revision))?;
    if entry.undoes != Some(target.revision) {
        return Err(format!("{:?} undid the wrong batch", entry.revision));
    }
    let keys: BTreeSet<&Key> = target.changes.iter().map(|own| &own.key).collect();
    let first = sheet_at(sheets, Revision(target.revision.0 - 1))?;
    let now = sheet_at(sheets, entry.revision)?;
    let undone: BTreeSet<&Key> = entry.changes.iter().map(|own| &own.key).collect();
    if undone != keys || keys.iter().any(|key| first.state(key) != now.state(key)) {
        return Err(format!(
            "{:?} did not bring back what {:?} changed",
            entry.revision, target.revision
        ));
    }
    for later in stands.iter().filter(|own| own.revision > target.revision) {
        let Work::Edit(edit) = &later.batch.work else {
            continue;
        };
        let draft = sheet_at(sheets, Revision(later.revision.0 - 1))?.draft(edit);
        if draft
            .after
            .keys()
            .chain(&draft.reads)
            .any(|key| keys.contains(key))
        {
            return Err(format!(
                "{:?} took {:?} from under {:?}",
                entry.revision, target.revision, later.revision
            ));
        }
    }
    Ok(())
}
