use crate::model::{Sheet, State};
use crate::oracle::{History, judged};
use arc_geom::sheet::ops::Author;
use arc_geom::sheet::{
    Answer, Batch, CatchUp, Coordinator, CoordinatorError, Decision, Drawing as _, Edit, Entry,
    Receipt, Record, Refusal, Revision, Stored, Verdict, Work, Writer,
};
use std::collections::{BTreeMap, VecDeque};

use super::simulation::{BUSY, Dice, Fault, LAYERS, RETRY, SETTLING, Seen, Told, drawn};

#[derive(Clone, Debug)]
pub(super) enum Note {
    Submit(Batch),
    Ask(Revision),
    Load,
    Answered {
        key: String,
        answer: Answer<State>,
    },
    News(Entry<State>),
    Caught(CatchUp<State>),
    Loaded {
        sheet: Sheet,
        at: Revision,
    },
    Stored {
        batch: Batch,
        record: Box<Record<State>>,
    },
    Commit {
        batch: Batch,
        record: Box<Record<State>>,
    },
}

pub(super) struct Flight {
    pub(super) due: u64,
    pub(super) order: u64,
    pub(super) client: usize,
    pub(super) session: u64,
    pub(super) note: Note,
}

pub(super) struct Disk {
    pub(super) sheet: Sheet,
    pub(super) at: Revision,
    pub(super) floor: Revision,
    pub(super) entries: Vec<Entry<State>>,
    pub(super) receipts: Vec<Receipt>,
}

impl Disk {
    pub(super) fn head(&self) -> Revision {
        self.entries.last().map_or(self.floor, |last| last.revision)
    }

    pub(super) fn append(&mut self, record: &Record<State>) -> bool {
        let known = self
            .receipts
            .iter()
            .any(|own| own.writer == record.receipt.writer && own.key == record.receipt.key);
        let turn = record
            .entry
            .as_ref()
            .is_none_or(|entry| entry.revision == self.head().next());
        if known || !turn {
            return false;
        }
        self.entries.extend(record.entry.clone());
        self.receipts.push(record.receipt.clone());
        true
    }

    pub(super) fn open(&self) -> Result<Coordinator<Sheet>, CoordinatorError> {
        Coordinator::open(Stored {
            drawing: self.sheet.clone(),
            at: self.at,
            floor: self.floor,
            entries: self.entries.clone(),
            receipts: self.receipts.clone(),
        })
    }
}

pub(super) struct Waiting {
    pub(super) batch: Batch,
    pub(super) sent: u64,
}

pub(super) struct Client {
    pub(super) writer: Writer,
    pub(super) sheet: Sheet,
    pub(super) at: Revision,
    pub(super) early: BTreeMap<Revision, Entry<State>>,
    pub(super) waiting: Option<Waiting>,
    pub(super) online: bool,
    pub(super) session: u64,
    pub(super) asked: u64,
    pub(super) made: u64,
}

pub(super) struct World {
    pub(super) dice: Dice,
    pub(super) now: u64,
    pub(super) order: u64,
    pub(super) net: Vec<Flight>,
    pub(super) disk: Disk,
    pub(super) server: Option<Coordinator<Sheet>>,
    pub(super) clients: Vec<Client>,
    pub(super) fault: Fault,
    pub(super) calm: bool,
    pub(super) seen: Seen,
    pub(super) history: History,
}

impl World {
    pub(super) fn new(seed: u64, fault: Fault) -> Self {
        let mut dice = Dice(seed);
        let sheet = Sheet::new(6, &LAYERS[..2]);
        let people = 1 + dice.below(3);
        let agents = 1 + dice.below(2);
        let clients = (0..people + agents)
            .map(|at| Client {
                writer: Writer {
                    id: format!("w{at}"),
                    kind: if at < people {
                        Author::User
                    } else {
                        Author::Agent
                    },
                },
                sheet: sheet.clone(),
                at: Revision::default(),
                early: BTreeMap::new(),
                waiting: None,
                online: true,
                session: 0,
                asked: 0,
                made: 0,
            })
            .collect();
        Self {
            dice,
            now: 0,
            order: 0,
            net: Vec::new(),
            disk: Disk {
                sheet: sheet.clone(),
                at: Revision::default(),
                floor: Revision::default(),
                entries: Vec::new(),
                receipts: Vec::new(),
            },
            server: Some(Coordinator::new(sheet.clone())),
            clients,
            fault,
            calm: false,
            seen: Seen::default(),
            history: History::new(sheet),
        }
    }

    pub(super) fn post(&mut self, client: usize, note: Note, delay: u64) {
        self.order += 1;
        self.net.push(Flight {
            due: self.now + delay,
            order: self.order,
            client,
            session: self.clients[client].session,
            note,
        });
    }

    pub(super) fn send(&mut self, client: usize, note: Note) {
        if !self.clients[client].online {
            return;
        }
        if !self.calm && self.dice.percent(12) {
            self.seen.lost += 1;
            return;
        }
        if !self.calm && self.dice.percent(12) {
            self.seen.doubled += 1;
            let delay = 1 + self.dice.below(60);
            self.post(client, note.clone(), delay);
        }
        let delay = 1 + self.dice.below(15);
        self.post(client, note, delay);
    }

    pub(super) fn crash(&mut self) {
        self.seen.crashes += 1;
        self.server = None;
        self.net
            .retain(|own| !matches!(own.note, Note::Stored { .. } | Note::Commit { .. }));
        for client in &mut self.clients {
            client.online = false;
            client.session += 1;
        }
    }

    pub(super) fn decide(&mut self, client: usize, batch: Batch) -> Told<()> {
        let Some(server) = &mut self.server else {
            return Ok(());
        };
        let mut asked = batch.clone();
        if self.fault == Fault::RebasesAgents && batch.writer.kind == Author::Agent {
            asked.base = server.head();
        }
        match server.decide(&asked).map_err(|err| err.to_string())? {
            Decision::Settled(answer) => {
                if !matches!(answer.verdict, Verdict::Reload { .. }) {
                    self.seen.repeats += 1;
                }
                let key = batch.key;
                self.send(client, Note::Answered { key, answer });
            }
            Decision::Waiting => self.seen.waited += 1,
            Decision::Store(record) => {
                if self.fault == Fault::AnswersBeforeStoring {
                    let answer = Answer {
                        verdict: record.receipt.verdict.clone(),
                        missed: CatchUp::Entries(Vec::new()),
                    };
                    let key = batch.key.clone();
                    self.send(client, Note::Answered { key, answer });
                }
                let delay = 1 + self.dice.below(4);
                self.post(client, Note::Stored { batch, record }, delay);
            }
        }
        Ok(())
    }

    pub(super) fn store(
        &mut self,
        client: usize,
        batch: Batch,
        record: Box<Record<State>>,
    ) -> Told<()> {
        if !self.disk.append(&record) {
            self.seen.raced += 1;
            if let Some(server) = &mut self.server {
                server.release(&record);
            }
            return self.decide(client, batch);
        }
        self.history.stored(&record)?;
        if !self.calm && self.dice.percent(3) {
            self.seen.crashed_after_storing += 1;
            self.crash();
            return Ok(());
        }
        let delay = self.dice.below(3);
        self.post(client, Note::Commit { batch, record }, delay);
        Ok(())
    }

    pub(super) fn commit(
        &mut self,
        client: usize,
        batch: Batch,
        record: Record<State>,
    ) -> Told<()> {
        let Some(server) = &mut self.server else {
            return Ok(());
        };
        let entry = record.entry.clone();
        let answer = server.commit(record).map_err(|err| err.to_string())?;
        if !self.calm && self.dice.percent(3) {
            self.seen.crashed_after_committing += 1;
            self.crash();
            return Ok(());
        }
        if let Some(entry) = entry {
            for at in 0..self.clients.len() {
                self.send(at, Note::News(entry.clone()));
            }
        }
        let key = batch.key;
        self.send(client, Note::Answered { key, answer });
        Ok(())
    }

    pub(super) fn deliver(&mut self, flight: Flight) -> Told<()> {
        let client = flight.client;
        match flight.note {
            Note::Stored { batch, record } => return self.store(client, batch, record),
            Note::Commit { batch, record } => return self.commit(client, batch, *record),
            _ if flight.session != self.clients[client].session => return Ok(()),
            Note::Submit(batch) => return self.decide(client, batch),
            Note::Ask(revision) => {
                if let Some(server) = &self.server {
                    let caught = server.since(revision);
                    self.send(client, Note::Caught(caught));
                }
            }
            Note::Load => {
                if let Some(server) = &self.server {
                    let (sheet, at) = (server.drawing().clone(), server.head());
                    self.send(client, Note::Loaded { sheet, at });
                }
            }
            Note::Answered { key, answer } => return self.answered(client, &key, answer),
            Note::News(entry) => {
                return self.clients[client].learn(vec![entry]);
            }
            Note::Caught(missed) => return self.caught(client, missed),
            Note::Loaded { sheet, at } => {
                let own = &mut self.clients[client];
                if at >= own.at {
                    own.sheet = sheet;
                    own.at = at;
                    own.early.retain(|revision, _| *revision > at);
                    if let Some(waiting) = &mut own.waiting
                        && own.writer.kind == Author::User
                    {
                        waiting.batch.base = at;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn caught(&mut self, client: usize, missed: CatchUp<State>) -> Told<()> {
        match missed {
            CatchUp::Entries(entries) => self.clients[client].learn(entries),
            CatchUp::Reload => {
                self.seen.reloads += 1;
                self.send(client, Note::Load);
                Ok(())
            }
        }
    }

    pub(super) fn answered(&mut self, client: usize, key: &str, answer: Answer<State>) -> Told<()> {
        let own = &mut self.clients[client];
        let writer = own.writer.clone();
        let mine = own
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.batch.key == key);
        if matches!(answer.verdict, Verdict::Reload { .. }) {
            if mine && writer.kind == Author::Agent {
                own.waiting = None;
                self.history.gave_up(&writer, key);
            }
        } else {
            self.history.told(&writer, key, &answer.verdict)?;
            if mine {
                own.waiting = None;
                self.count(&answer.verdict);
            }
        }
        self.caught(client, answer.missed)
    }

    pub(super) fn count(&mut self, verdict: &Verdict) {
        match verdict {
            Verdict::Landed { conflicts, .. } => {
                self.seen.landed += 1;
                self.seen.over += u64::from(!conflicts.is_empty());
            }
            Verdict::Refused { why, .. } => match why {
                Refusal::Conflict { .. } => self.seen.conflicts += 1,
                Refusal::Blocked { .. } => self.seen.blocked += 1,
                Refusal::NeededBy { .. } => self.seen.held += 1,
                Refusal::NothingToUndo | Refusal::CannotSave { .. } => {}
            },
            Verdict::Reload { .. } => {}
        }
    }

    pub(super) fn work(&mut self, client: usize) {
        let own = &mut self.clients[client];
        own.made += 1;
        let key = format!("k{}", own.made);
        let work = if self.dice.percent(18) {
            if own.at.0 > 0 && self.dice.percent(40) {
                Work::TakeBack(Revision(own.at.0 - self.dice.below(own.at.0.min(6))))
            } else {
                Work::Undo
            }
        } else {
            let count = 1 + self.dice.below(3);
            let ops = (0..count)
                .map(|at| drawn(&mut self.dice, &own.sheet, at))
                .collect();
            Work::Edit(Edit { ops, view: None })
        };
        let batch = Batch {
            writer: own.writer.clone(),
            key,
            base: own.at,
            work,
        };
        self.history.issued(&batch);
        own.waiting = Some(Waiting {
            batch: batch.clone(),
            sent: self.now,
        });
        self.send(client, Note::Submit(batch));
    }

    pub(super) fn tend(&mut self, client: usize) {
        let own = &mut self.clients[client];
        if !own.online {
            if self.server.is_some() && (self.calm || self.dice.percent(20)) {
                own.online = true;
                own.asked = self.now;
                let at = own.at;
                self.send(client, Note::Ask(at));
            }
            return;
        }
        if !self.calm && self.dice.percent(1) {
            self.seen.cut += 1;
            own.online = false;
            own.session += 1;
            return;
        }
        if self.now >= own.asked + RETRY {
            own.asked = self.now;
            let at = own.at;
            self.send(client, Note::Ask(at));
        }
        match &mut self.clients[client].waiting {
            Some(waiting) if self.now >= waiting.sent + RETRY => {
                waiting.sent = self.now;
                let batch = waiting.batch.clone();
                self.send(client, Note::Submit(batch));
            }
            Some(_) => {}
            None if !self.calm && self.dice.percent(15) => self.work(client),
            None => {}
        }
    }

    pub(super) fn keep(&mut self) {
        let Some(server) = &mut self.server else {
            return;
        };
        self.disk.sheet = server.drawing().clone();
        self.disk.at = server.head();
        if self.dice.percent(50) {
            let back = self.dice.below(12);
            let floor = Revision(server.head().0.saturating_sub(back));
            server.trim(floor);
            self.disk.floor = server.floor();
            let floor = self.disk.floor;
            self.disk.entries.retain(|own| own.revision > floor);
        }
    }

    pub(super) fn step(&mut self) -> Told<()> {
        self.now += 1;
        if self.server.is_none() && (self.calm || self.dice.percent(10)) {
            self.server = Some(self.disk.open().map_err(|err| err.to_string())?);
        }
        if !self.calm && self.server.is_some() {
            if self.dice.percent(1) && self.dice.percent(40) {
                self.crash();
            } else if self.dice.percent(2) {
                self.keep();
            }
        }
        let now = self.now;
        let mut due: Vec<Flight> = self.net.extract_if(.., |own| own.due <= now).collect();
        due.sort_by_key(|own| (own.due, own.order));
        let mut due = VecDeque::from(due);
        while let Some(flight) = due.pop_front() {
            let inside = matches!(flight.note, Note::Stored { .. } | Note::Commit { .. });
            if !inside || self.server.is_some() {
                self.deliver(flight)?;
            }
        }
        Ok(())
    }

    pub(super) fn tend_all(&mut self) {
        for client in 0..self.clients.len() {
            self.tend(client);
        }
    }

    pub(super) fn settled(&self) -> bool {
        self.server.as_ref().is_some_and(|server| {
            self.clients
                .iter()
                .all(|own| own.waiting.is_none() && own.at == server.head())
        })
    }

    pub(super) fn run(mut self) -> Told<Seen> {
        for _ in 0..BUSY {
            self.step()?;
            self.tend_all();
        }
        self.calm = true;
        let mut left = SETTLING;
        while !self.settled() {
            self.step()?;
            self.tend_all();
            left -= 1;
            if left == 0 {
                return Err("the clients never settled".to_owned());
            }
        }
        while !self.net.is_empty() {
            self.step()?;
        }
        let server = self.server.as_ref().ok_or("the server is down")?;
        let reopened = self.disk.open().map_err(|err| err.to_string())?;
        let last = judged(&self.history)?;
        let heads = [
            (server.head(), server.drawing()),
            (reopened.head(), reopened.drawing()),
        ];
        let clients = self.clients.iter().map(|own| (own.at, &own.sheet));
        for (at, (head, sheet)) in heads.into_iter().chain(clients).enumerate() {
            if head != last.head || !sheet.same(&last.sheet) {
                return Err(format!("copy {at} at {head:?} is not the sheet of the log"));
            }
        }
        self.seen.merged += last.merged;
        self.seen.undone += last.undone;
        Ok(self.seen)
    }
}

impl Client {
    pub(super) fn learn(&mut self, entries: Vec<Entry<State>>) -> Told<()> {
        for entry in entries {
            if entry.revision > self.at {
                self.early.insert(entry.revision, entry);
            }
        }
        while let Some(entry) = self.early.remove(&self.at.next()) {
            for change in &entry.changes {
                if self.sheet.state(&change.key) != change.before {
                    return Err(format!(
                        "{} holds another {:?} than revision {} changed",
                        self.writer.id, change.key, entry.revision.0
                    ));
                }
            }
            self.sheet.apply(&entry.changes, entry.next_handle);
            self.at = entry.revision;
        }
        Ok(())
    }
}
