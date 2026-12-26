use arc::{LiveSheet, SheetState};
use arc_geom::sheet::ops::{Author, SheetOp};
use arc_geom::sheet::{
    Answer, Batch, Coordinator, Decision, Edit, Entry, Receipt, Record, Refusal, Revision, Stored,
    Verdict, Work, Writer,
};
use serde_json::Value;

pub(crate) struct Host {
    pub(crate) log: Coordinator<LiveSheet>,
    pub(crate) ext: &'static str,
    kept: (Vec<u8>, Revision),
    rows: Vec<String>,
}

pub(crate) fn writer(id: &str, kind: Author) -> Writer {
    Writer {
        id: id.to_owned(),
        kind,
    }
}

pub(crate) fn person(id: &str) -> Writer {
    writer(id, Author::User)
}

pub(crate) fn agent(id: &str) -> Writer {
    writer(id, Author::Agent)
}

pub(crate) fn ops(value: Value) -> Vec<SheetOp> {
    serde_json::from_value(value).unwrap()
}

pub(crate) fn batch(writer: &Writer, key: &str, base: u64, value: Value) -> Batch {
    edit(writer, key, base, ops(value))
}

pub(crate) fn edit(writer: &Writer, key: &str, base: u64, ops: Vec<SheetOp>) -> Batch {
    Batch {
        writer: writer.clone(),
        key: key.to_owned(),
        base: Revision(base),
        work: Work::Edit(Edit { ops, view: None }),
    }
}

pub(crate) fn undo(writer: &Writer, key: &str, base: u64) -> Batch {
    Batch {
        writer: writer.clone(),
        key: key.to_owned(),
        base: Revision(base),
        work: Work::Undo,
    }
}

pub(crate) fn take_back(writer: &Writer, key: &str, base: u64, only: u64) -> Batch {
    Batch {
        work: Work::TakeBack(Revision(only)),
        ..undo(writer, key, base)
    }
}

impl Host {
    pub(crate) fn new(bytes: Vec<u8>, ext: &'static str) -> Self {
        Self {
            log: Coordinator::new(LiveSheet::open(bytes.clone(), ext).unwrap()),
            ext,
            kept: (bytes, Revision(0)),
            rows: Vec::new(),
        }
    }

    pub(crate) fn send(&mut self, batch: &Batch) -> Answer<SheetState> {
        match self.log.decide(batch).unwrap() {
            Decision::Settled(answer) => answer,
            Decision::Store(record) => {
                self.rows.push(serde_json::to_string(&record).unwrap());
                self.log.commit(*record).unwrap()
            }
            Decision::Waiting => panic!("nothing else is being stored"),
        }
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        self.log.drawing().clone().save().unwrap()
    }

    pub(crate) fn floor(&mut self) -> Vec<u8> {
        self.log.checkpoint(LiveSheet::save).1.unwrap()
    }

    pub(crate) fn checkpoint(&mut self) {
        let (at, bytes) = self.log.checkpoint(LiveSheet::save);
        self.kept = (bytes.unwrap(), at);
    }

    pub(crate) fn restart(&mut self) {
        let mut entries: Vec<Entry<SheetState>> = Vec::new();
        let mut receipts: Vec<Receipt> = Vec::new();
        for row in &self.rows {
            let Record { receipt, entry } = serde_json::from_str(row).unwrap();
            receipts.push(receipt);
            entries.extend(entry);
        }
        self.log = Coordinator::open(Stored {
            drawing: LiveSheet::open(self.kept.0.clone(), self.ext).unwrap(),
            at: self.kept.1,
            floor: Revision(0),
            entries,
            receipts,
        })
        .unwrap();
    }

    pub(crate) fn head(&self) -> u64 {
        self.log.head().0
    }
}

pub(crate) fn landed(answer: &Answer<SheetState>) -> u64 {
    match &answer.verdict {
        Verdict::Landed {
            revision, dropped, ..
        } => {
            assert!(dropped.is_empty(), "{dropped:?}");
            revision.0
        }
        other => panic!("{other:?}"),
    }
}

pub(crate) fn given(answer: &Answer<SheetState>, name: &str) -> String {
    match &answer.verdict {
        Verdict::Landed { handle_map, .. } => handle_map[name].clone(),
        other => panic!("{other:?}"),
    }
}

pub(crate) fn refusal(answer: &Answer<SheetState>) -> &Refusal {
    match &answer.verdict {
        Verdict::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}
