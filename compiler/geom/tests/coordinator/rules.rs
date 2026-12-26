use std::collections::BTreeSet;

use arc_geom::sheet::ops::{Author, SheetOp};
use arc_geom::sheet::{
    Answer, Batch, CatchUp, Coordinator, CoordinatorError, Decision, Edit, Entry, Key, Receipt,
    Refusal, Revision, Stored, Verdict, Work, Writer,
};

use crate::model::{Sheet, State};

type Log = Coordinator<Sheet>;

fn person(id: &str) -> Writer {
    Writer {
        id: id.to_owned(),
        kind: Author::User,
    }
}

fn agent(id: &str) -> Writer {
    Writer {
        id: id.to_owned(),
        kind: Author::Agent,
    }
}

fn ops(json: &str) -> Vec<SheetOp> {
    serde_json::from_str(json).unwrap()
}

fn shift(handle: &str, dx: i32) -> String {
    format!(r#"[{{"id":"m","kind":"move","handles":["{handle}"],"params":{{"dx":{dx},"dy":0}}}}]"#)
}

fn extend(handle: &str, bound: &str) -> String {
    format!(
        r#"[{{"id":"e","kind":"replace","handles":["{handle}"],"params":{{"cmd":"extend","bounds":["{bound}"],"x":0,"y":0}}}}]"#
    )
}

const DELETE_ONE: &str = r#"[{"id":"d","kind":"delete","handles":["1"],"params":{}}]"#;

fn edit(writer: &Writer, key: &str, base: u64, json: &str) -> Batch {
    Batch {
        writer: writer.clone(),
        key: key.to_owned(),
        base: Revision(base),
        work: Work::Edit(Edit {
            ops: ops(json),
            view: None,
        }),
    }
}

fn undo(writer: &Writer, key: &str, base: u64) -> Batch {
    Batch {
        writer: writer.clone(),
        key: key.to_owned(),
        base: Revision(base),
        work: Work::Undo,
    }
}

fn send(log: &mut Log, batch: &Batch) -> Answer<State> {
    match log.decide(batch).unwrap() {
        Decision::Settled(answer) => answer,
        Decision::Store(record) => log.commit(*record).unwrap(),
        Decision::Waiting => panic!("waiting"),
    }
}

fn landed(answer: &Answer<State>) -> (u64, Vec<u64>) {
    match &answer.verdict {
        Verdict::Landed {
            revision,
            conflicts,
            ..
        } => (revision.0, conflicts.iter().map(|own| own.0).collect()),
        other => panic!("{other:?}"),
    }
}

fn refusal(answer: &Answer<State>) -> &Refusal {
    match &answer.verdict {
        Verdict::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}

fn revisions(missed: &CatchUp<State>) -> Vec<u64> {
    match missed {
        CatchUp::Entries(entries) => entries.iter().map(|own| own.revision.0).collect(),
        CatchUp::Reload => panic!("reload"),
    }
}

fn log() -> Log {
    Coordinator::new(Sheet::new(4, &["0", "DIM"]))
}

fn x(log: &Log, handle: u64) -> f64 {
    log.drawing().marks[&handle].x
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn disjoint_batches_and_shared_reads_land_on_one_base() {
    let mut log = log();
    let (an, bot) = (person("an"), agent("bot"));
    assert_eq!(
        landed(&send(&mut log, &edit(&an, "1", 0, &extend("1", "3")))),
        (1, vec![])
    );
    let second = send(&mut log, &edit(&bot, "1", 0, &extend("2", "3")));
    assert_eq!(landed(&second), (2, vec![]));
    assert_eq!(revisions(&second.missed), [1]);
    assert!(near(x(&log, 1), 20.0) && near(x(&log, 2), 20.0));
}

#[test]
fn an_agent_is_refused_for_what_it_touches_or_reads_and_told_what_it_missed() {
    let mut log = log();
    let (an, bot) = (person("an"), agent("bot"));
    send(&mut log, &edit(&an, "1", 0, &shift("3", 5)));
    for (key, work) in [("1", shift("3", 1)), ("2", extend("1", "3"))] {
        let answer = send(&mut log, &edit(&bot, key, 0, &work));
        assert_eq!(
            refusal(&answer),
            &Refusal::Conflict {
                with: vec![Revision(1)]
            }
        );
        assert_eq!(revisions(&answer.missed), [1]);
    }
    assert_eq!(log.head(), Revision(1));
    assert!(near(x(&log, 3), 25.0));
    let again = send(&mut log, &edit(&bot, "3", 1, &shift("3", 1)));
    assert_eq!(landed(&again), (2, vec![]));
}

#[test]
fn an_agent_conflicts_with_the_lock_on_a_layer_its_op_never_names() {
    let mut log = log();
    let lock = r#"[{"id":"l","kind":"layer","params":{"action":"lock","name":"0"}}]"#;
    send(&mut log, &edit(&person("an"), "1", 0, lock));
    let answer = send(&mut log, &edit(&agent("bot"), "1", 0, &shift("1", 1)));
    assert!(matches!(refusal(&answer), Refusal::Conflict { with } if with == &[Revision(1)]));
}

#[test]
fn an_agent_batch_lands_whole_or_not_at_all() {
    let mut log = log();
    let half = r#"[
        {"id":"a","kind":"move","handles":["1"],"params":{"dx":1,"dy":0}},
        {"id":"b","kind":"move","handles":["FF"],"params":{"dx":1,"dy":0}}]"#;
    let answer = send(&mut log, &edit(&agent("bot"), "1", 0, half));
    assert!(
        matches!(refusal(&answer), Refusal::Blocked { dropped, .. } if dropped.len() == 1 && dropped[0].op == "b")
    );
    assert!(near(x(&log, 1), 0.0));
    let answer = send(&mut log, &edit(&person("an"), "1", 0, half));
    assert!(
        matches!(&answer.verdict, Verdict::Landed { dropped, .. } if dropped.len() == 1 && dropped[0].op == "b")
    );
    assert!(near(x(&log, 1), 1.0));
}

#[test]
fn the_later_person_lands_and_both_edits_stay_on_record() {
    let mut log = log();
    let (an, binh) = (person("an"), person("binh"));
    send(&mut log, &edit(&an, "1", 0, &shift("1", 5)));
    let second = send(&mut log, &edit(&binh, "1", 0, &shift("1", 7)));
    assert_eq!(landed(&second), (2, vec![1]));
    assert!(near(x(&log, 1), 12.0));
    let CatchUp::Entries(entries) = log.since(Revision(0)) else {
        panic!("reload");
    };
    let writers: Vec<&str> = entries
        .iter()
        .map(|own| own.batch.writer.id.as_str())
        .collect();
    assert_eq!(writers, ["an", "binh"]);
}

#[test]
fn a_person_whose_every_op_is_gone_is_told_who_took_them() {
    let mut log = log();
    send(&mut log, &edit(&person("an"), "1", 0, DELETE_ONE));
    let answer = send(&mut log, &edit(&person("binh"), "1", 0, &shift("1", 7)));
    assert!(matches!(
        refusal(&answer),
        Refusal::Blocked { dropped, with } if dropped.len() == 1 && with == &[Revision(1)]
    ));
    assert_eq!(log.head(), Revision(1));
}

#[test]
fn a_key_answers_once_and_names_one_batch_per_writer() {
    let mut log = log();
    let an = person("an");
    let batch = edit(&an, "k", 0, &shift("1", 5));
    let first = send(&mut log, &batch);
    send(&mut log, &edit(&person("binh"), "k", 0, &shift("2", 5)));
    assert_eq!(send(&mut log, &batch), first);
    let mut rebased = batch.clone();
    rebased.base = Revision(2);
    assert_eq!(send(&mut log, &rebased).verdict, first.verdict);
    assert!(near(x(&log, 1), 5.0));
    assert!(matches!(
        log.decide(&edit(&an, "k", 0, &shift("1", 6))),
        Err(CoordinatorError::KeyReused { .. })
    ));
}

#[test]
fn a_refusal_stays_refused_when_its_batch_arrives_again() {
    let mut log = log();
    let (an, binh) = (person("an"), person("binh"));
    send(&mut log, &edit(&an, "1", 0, DELETE_ONE));
    let late = edit(&binh, "1", 0, &shift("1", 7));
    let first = send(&mut log, &late);
    send(&mut log, &undo(&an, "2", 1));
    assert_eq!(send(&mut log, &late), first);
    assert!(near(x(&log, 1), 0.0));
}

#[test]
fn a_key_still_answers_after_its_entry_is_trimmed() {
    let mut log = log();
    let an = person("an");
    let batch = edit(&an, "1", 0, &shift("1", 5));
    let first = send(&mut log, &batch);
    send(&mut log, &edit(&an, "2", 1, &shift("1", 5)));
    log.trim(Revision(2));
    let again = send(&mut log, &batch);
    assert_eq!(again.verdict, first.verdict);
    assert_eq!(again.missed, CatchUp::Reload);
    assert!(near(x(&log, 1), 10.0));
}

#[test]
fn catch_up_is_in_order_or_a_reload() {
    let mut log = log();
    let an = person("an");
    for at in 0..5 {
        send(&mut log, &edit(&an, &at.to_string(), at, &shift("1", 1)));
    }
    assert_eq!(revisions(&log.since(Revision(2))), [3, 4, 5]);
    assert_eq!(revisions(&log.since(Revision(5))), Vec::<u64>::new());
    assert_eq!(log.since(Revision(6)), CatchUp::Reload);
    log.trim(Revision(3));
    assert_eq!(log.since(Revision(2)), CatchUp::Reload);
    assert_eq!(revisions(&log.since(Revision(3))), [4, 5]);
    let stale = send(&mut log, &edit(&an, "stale", 2, &shift("1", 1)));
    assert_eq!(stale.verdict, Verdict::Reload { head: Revision(5) });
    assert_eq!(log.head(), Revision(5));
}

#[test]
fn undo_takes_back_only_its_writers_last_batch() {
    let mut log = log();
    let (an, binh) = (person("an"), person("binh"));
    send(&mut log, &edit(&an, "1", 0, &shift("1", 5)));
    send(&mut log, &edit(&an, "2", 1, DELETE_ONE));
    send(&mut log, &edit(&binh, "1", 2, &shift("2", 3)));
    assert_eq!(landed(&send(&mut log, &undo(&an, "3", 3))).0, 4);
    assert!(near(x(&log, 1), 5.0));
    assert_eq!(landed(&send(&mut log, &undo(&an, "4", 4))).0, 5);
    assert!(near(x(&log, 1), 0.0) && near(x(&log, 2), 13.0));
    assert_eq!(
        refusal(&send(&mut log, &undo(&an, "5", 5))),
        &Refusal::NothingToUndo
    );
}

#[test]
fn a_named_batch_comes_back_past_later_ones_that_leave_it_alone() {
    let mut log = log();
    let (an, binh) = (person("an"), person("binh"));
    let back = |writer: &Writer, key: &str, base: u64, only: u64| Batch {
        work: Work::TakeBack(Revision(only)),
        ..undo(writer, key, base)
    };
    send(&mut log, &edit(&an, "1", 0, DELETE_ONE));
    send(&mut log, &edit(&an, "2", 1, &shift("2", 3)));
    assert_eq!(
        refusal(&send(&mut log, &back(&binh, "1", 2, 1))),
        &Refusal::NothingToUndo
    );
    assert_eq!(landed(&send(&mut log, &back(&an, "3", 2, 1))).0, 3);
    assert!(near(x(&log, 1), 0.0) && near(x(&log, 2), 13.0));
    assert_eq!(
        refusal(&send(&mut log, &back(&an, "4", 3, 1))),
        &Refusal::NothingToUndo
    );
}

#[test]
fn undo_waits_for_a_later_edit_that_touches_or_reads_its_work() {
    for later in [shift("1", 3), extend("2", "1")] {
        let mut log = log();
        let (an, binh) = (person("an"), person("binh"));
        send(&mut log, &edit(&an, "1", 0, &shift("1", 5)));
        send(&mut log, &edit(&binh, "1", 1, &later));
        let held = send(&mut log, &undo(&an, "2", 2));
        assert_eq!(
            refusal(&held),
            &Refusal::NeededBy {
                undoing: Revision(1),
                by: vec![Revision(2)]
            }
        );
        send(&mut log, &undo(&binh, "2", 2));
        send(&mut log, &undo(&an, "3", 3));
        assert!(log.drawing().same(&Sheet::new(4, &["0", "DIM"])));
    }
}

#[test]
fn a_decision_that_waited_too_long_is_not_committed() {
    let mut log = log();
    let decide = |log: &mut Log, batch: &Batch| match log.decide(batch).unwrap() {
        Decision::Store(record) => *record,
        other => panic!("{other:?}"),
    };
    let (one, two) = (
        edit(&person("an"), "1", 0, &shift("1", 5)),
        edit(&agent("bot"), "1", 0, &shift("1", 7)),
    );
    let (first, second) = (decide(&mut log, &one), decide(&mut log, &two));
    log.commit(first.clone()).unwrap();
    assert!(matches!(
        log.commit(second),
        Err(CoordinatorError::OutOfTurn { .. })
    ));
    assert!(matches!(
        log.commit(first),
        Err(CoordinatorError::AlreadySettled { .. })
    ));
    assert!(near(x(&log, 1), 5.0));
}

#[test]
fn a_batch_sent_again_while_it_is_stored_waits_even_past_a_trim() {
    let mut log = log();
    let an = person("an");
    send(&mut log, &edit(&an, "1", 0, &shift("2", 5)));
    let batch = edit(&agent("bot"), "1", 0, &shift("1", 5));
    let Decision::Store(record) = log.decide(&batch).unwrap() else {
        panic!("settled");
    };
    log.trim(Revision(1));
    assert_eq!(log.decide(&batch).unwrap(), Decision::Waiting);
    log.release(&record);
    assert!(matches!(
        log.decide(&batch).unwrap(),
        Decision::Settled(Answer {
            verdict: Verdict::Reload { .. },
            ..
        })
    ));
}

#[test]
fn opening_refuses_a_log_with_a_hole_or_a_drawing_that_does_not_fit() {
    let start = Sheet::new(4, &["0"]);
    let mut log = Coordinator::new(start.clone());
    let mut entries: Vec<Entry<State>> = Vec::new();
    let mut receipts: Vec<Receipt> = Vec::new();
    for at in 0..3 {
        let batch = edit(&person("an"), &at.to_string(), at, &shift("1", 1));
        let Decision::Store(record) = log.decide(&batch).unwrap() else {
            panic!("settled");
        };
        entries.extend(record.entry.clone());
        receipts.push(record.receipt.clone());
        log.commit(*record).unwrap();
    }
    let stored = Stored {
        drawing: start,
        at: Revision(0),
        floor: Revision(0),
        entries,
        receipts,
    };
    let whole = Coordinator::open(stored.clone()).unwrap();
    assert!(whole.drawing().same(log.drawing()));
    let mut hole = stored.clone();
    hole.entries.remove(1);
    assert!(matches!(
        Coordinator::open(hole),
        Err(CoordinatorError::OutOfTurn { .. })
    ));
    let mut cut = stored.clone();
    cut.entries.pop();
    assert!(matches!(
        Coordinator::open(cut),
        Err(CoordinatorError::OutOfTurn { .. })
    ));
    let mut mute = stored.clone();
    mute.receipts.remove(1);
    assert!(matches!(
        Coordinator::open(mute),
        Err(CoordinatorError::NoReceipt(Revision(2)))
    ));
    let mut late = stored.clone();
    late.at = Revision(9);
    assert!(matches!(
        Coordinator::open(late),
        Err(CoordinatorError::Checkpoint { .. })
    ));
    let mut other = stored;
    other.drawing = Sheet::new(0, &["0"]);
    assert!(matches!(
        Coordinator::open(other),
        Err(CoordinatorError::Diverged { .. })
    ));
}

#[test]
fn the_log_keeps_the_signed_writer_and_what_was_read() {
    let mut log = log();
    let claims =
        r#"[{"id":"m","author":"user","kind":"move","handles":["1"],"params":{"dx":1,"dy":0}}]"#;
    send(&mut log, &edit(&agent("bot"), "1", 0, claims));
    let CatchUp::Entries(entries) = log.since(Revision(0)) else {
        panic!("reload");
    };
    let Work::Edit(work) = &entries[0].batch.work else {
        panic!("undo");
    };
    assert_eq!(work.ops[0].author, Author::Agent);
    assert_eq!(entries[0].reads, BTreeSet::from([Key::layer("0")]));
}

#[test]
fn a_batch_the_file_cannot_hold_is_refused_whole() {
    let mut log = Log::new(Sheet::new(2, &["0"]));
    let far = r#"[
        {"id":"a","kind":"move","handles":["1"],"params":{"dx":1,"dy":0}},
        {"id":"b","kind":"move","handles":["2"],"params":{"dx":1e12,"dy":0}}
    ]"#;
    let answer = send(&mut log, &edit(&person("p"), "k1", 0, far));
    assert!(matches!(refusal(&answer), Refusal::CannotSave { .. }));
    assert_eq!(log.head(), Revision(0));
    assert_eq!(log.drawing().marks[&1].x, 0.0);
}

#[test]
fn a_handle_given_and_deleted_in_one_batch_is_never_given_again() {
    let copy = |name: &str| {
        format!(
            r#"{{"id":"c","kind":"copy","handles":["1"],"params":{{"dx":1,"dy":0,"new_handles":["{name}"]}}}}"#
        )
    };
    let given = |answer: &Answer<State>, name: &str| match &answer.verdict {
        Verdict::Landed { handle_map, .. } => handle_map[name].clone(),
        other => panic!("{other:?}"),
    };
    let mut log = Log::new(Sheet::new(1, &["0"]));
    let gone = format!(
        r#"[{},{{"id":"d","kind":"delete","handles":["~1"],"params":{{}}}}]"#,
        copy("~1")
    );
    let first = send(&mut log, &edit(&person("p"), "k1", 0, &gone));
    let second = send(
        &mut log,
        &edit(&person("p"), "k2", 1, &format!("[{}]", copy("~2"))),
    );
    assert_ne!(given(&first, "~1"), given(&second, "~2"));
}
