use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::time::{Duration, Instant};

use arc_geom::sheet::{Refusal, Verdict, Work, Writer};
use serde_json::{Value, json};

use crate::drawings::{drawing, hex, read, same, shown};
use crate::host::{Host, agent, batch, person, undo};

const STEPS: usize = 12;
const LONGEST: Duration = Duration::from_secs(15);
const FEWEST: u64 = 4;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((mixed ^ (mixed >> 31)) % u64::try_from(sides).unwrap()).unwrap()
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.roll(from.len())]
    }

    fn step(&mut self) -> f64 {
        f64::from(u32::try_from(self.roll(400)).unwrap()) / 8.0 - 25.0
    }
}

#[derive(Default)]
struct Seen {
    landed: usize,
    dropped: usize,
    refused: BTreeMap<&'static str, usize>,
    undone: usize,
    whole: usize,
}

struct Play {
    dice: Dice,
    host: Host,
    writers: [Writer; 3],
    keys: usize,
    bytes: Vec<Vec<u8>>,
    edits: BTreeSet<u64>,
    given: BTreeSet<String>,
    seen: Seen,
}

fn op(dice: &mut Dice, id: usize, handles: &[String], layers: &[String]) -> Value {
    let one = dice.pick(handles).clone();
    let two = dice.pick(handles).clone();
    let layer = dice.pick(layers).clone();
    let (x, y) = (dice.step(), dice.step());
    let name = format!("~{id}");
    let (kind, targets, params) = match dice.roll(17) {
        0 | 1 => ("move", vec![one], json!({"dx": x, "dy": y})),
        2 => (
            "rotate",
            vec![one, two],
            json!({"angle": x, "cx": y, "cy": 3}),
        ),
        3 => (
            "scale",
            vec![one],
            json!({"factor": 1.0 + x.abs() / 20.0, "cx": 0, "cy": y}),
        ),
        4 => (
            "mirror",
            vec![one],
            json!({"x0": x, "y0": y, "x1": 7.3, "y1": 90.1}),
        ),
        5 => (
            "copy",
            vec![one],
            json!({"dx": x, "dy": y, "new_handles": [name]}),
        ),
        6 | 7 => ("delete", vec![one], json!({})),
        8 => (
            "delete",
            vec![one, two]
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            json!({}),
        ),
        9 => (
            "set_props",
            vec![one],
            json!({"layer": layer, "color": 3, "linetype": "HIDDEN"}),
        ),
        10 => (
            "create",
            vec![],
            json!({"cmd": "line", "new_handles": [name],
            "items": [{"t": "L", "layer": layer, "p": [x, y, x + 9.0, y]}]}),
        ),
        11 => (
            "create",
            vec![],
            json!({"cmd": "dimension", "new_handles": [name],
            "items": [{"t": "D", "dm": "linear", "layer": layer, "p": [x, y, x + 9.0, y], "at": [x, y + 8.0]}]}),
        ),
        12 => (
            "replace",
            vec![one],
            json!({"cmd": "offset", "distance": 2.5, "new_handles": [name]}),
        ),
        13 => (
            "replace",
            vec![one],
            json!({"cmd": "trim", "edges": [two], "x": x, "y": y, "new_handles": [name]}),
        ),
        14 => (
            "layer",
            vec![],
            json!({"action": "rename", "name": layer, "new_name": format!("N{id}")}),
        ),
        15 => {
            let action = *dice.pick(&[
                "lock", "unlock", "unlock", "current", "color", "freeze", "thaw",
            ]);
            (
                "layer",
                vec![],
                json!({"action": action, "name": layer, "color": 5}),
            )
        }
        _ => (
            "layer",
            vec![],
            json!({"action": "new", "name": format!("M{id}"), "role": "center"}),
        ),
    };
    json!({"id": name, "author": "user", "kind": kind, "handles": targets, "params": params})
}

impl Play {
    fn new(seed: u64, ext: &'static str) -> Self {
        let mut dice = Dice(seed);
        let example = *dice.pick(&["shaft", "bracket", "collar"]);
        let bytes = drawing(example, ext);
        Self {
            dice,
            host: Host::new(bytes.clone(), ext),
            writers: [person("p"), person("q"), agent("a")],
            keys: 0,
            bytes: vec![bytes],
            edits: BTreeSet::new(),
            given: BTreeSet::new(),
            seen: Seen::default(),
        }
    }

    fn step(&mut self) {
        match self.dice.roll(12) {
            0 | 1 => {
                let who = self.dice.roll(3);
                self.undo(who);
            }
            2 => self.restart(),
            3 => {
                self.host.checkpoint();
                self.restart();
            }
            _ => self.edit(),
        }
    }

    fn restart(&mut self) {
        let before = self.host.save();
        self.host.restart();
        let ext = self.host.ext;
        let after = self.host.floor();
        same(&read(&before, ext), &read(&after, ext)).unwrap();
        if let Some(last) = self.bytes.last_mut() {
            *last = after;
        }
    }

    fn key(&mut self) -> String {
        self.keys += 1;
        format!("k{}", self.keys)
    }

    fn landed(&mut self) {
        self.bytes.push(self.host.floor());
        assert_eq!(
            self.bytes.len() - 1,
            usize::try_from(self.host.head()).unwrap()
        );
    }

    fn edit(&mut self) {
        let ext = self.host.ext;
        let before = self.bytes.last().unwrap().clone();
        let doc = read(&before, ext);
        let handles: Vec<String> = shown(&doc).into_iter().map(hex).collect();
        let layers: Vec<String> = doc.layers.names().map(str::to_owned).collect();
        if handles.is_empty() {
            return;
        }
        let count = 1 + self.dice.roll(3);
        let ops: Vec<Value> = (0..count)
            .map(|at| op(&mut self.dice, self.keys * 10 + at, &handles, &layers))
            .collect();
        let writer = self.dice.pick(&self.writers).clone();
        let behind = u64::try_from(self.dice.roll(3)).unwrap();
        let key = self.key();
        let sent = batch(
            &writer,
            &key,
            self.host.head().saturating_sub(behind),
            Value::Array(ops),
        );
        let Work::Edit(edit) = &sent.work else {
            return;
        };
        let alone = arc::sheet_edit(&before, ext, None, &edit.ops);
        let answer = self.host.send(&sent);
        match &answer.verdict {
            Verdict::Landed {
                dropped,
                handle_map,
                revision,
                ..
            } => {
                let alone = alone.unwrap();
                assert_eq!(&alone.dropped, dropped);
                assert_eq!(&alone.handle_map, handle_map);
                for real in handle_map.values() {
                    assert!(self.given.insert(real.clone()), "{real} is given twice");
                }
                self.edits.insert(revision.0);
                self.seen.landed += 1;
                self.seen.dropped += dropped.len();
                self.landed();
                same(
                    &read(&alone.bytes, ext),
                    &read(self.bytes.last().unwrap(), ext),
                )
                .unwrap_or_else(|err| panic!("not as sheet_edit: {err}\n{:?}", edit.ops));
            }
            Verdict::Refused { why, .. } => {
                let word = match why {
                    Refusal::Conflict { .. } => "conflict",
                    Refusal::Blocked { .. } => "blocked",
                    Refusal::CannotSave { reason } => {
                        let alone = alone.map(|own| own.applied);
                        assert_eq!(alone.as_ref(), Err(reason), "{:?}", edit.ops);
                        "unsaved"
                    }
                    Refusal::NeededBy { .. } | Refusal::NothingToUndo => panic!("{why:?}"),
                };
                *self.seen.refused.entry(word).or_default() += 1;
            }
            Verdict::Reload { .. } => panic!("the whole log is kept"),
        }
        if self.dice.roll(3) == 0 {
            let head = self.host.head();
            assert_eq!(self.host.send(&sent).verdict, answer.verdict);
            assert_eq!(self.host.head(), head);
        }
    }

    fn undo(&mut self, who: usize) -> bool {
        let key = self.key();
        let sent = undo(&self.writers[who], &key, self.host.head());
        let answer = self.host.send(&sent);
        let Verdict::Landed { revision, .. } = answer.verdict else {
            return false;
        };
        let entries = self
            .host
            .log
            .since(arc_geom::sheet::Revision(revision.0 - 1));
        let arc_geom::sheet::CatchUp::Entries(entries) = entries else {
            panic!("the whole log is kept");
        };
        let target = entries[0].undoes.unwrap().0;
        assert!(self.edits.remove(&target));
        self.seen.undone += 1;
        self.landed();
        if target + 1 == revision.0 {
            let ext = self.host.ext;
            let (was, now) = (usize::try_from(target - 1).unwrap(), self.bytes.len() - 1);
            same(&read(&self.bytes[was], ext), &read(&self.bytes[now], ext))
                .unwrap_or_else(|err| panic!("undo: {err}"));
        }
        true
    }

    fn unwind(&mut self) {
        while (0..3).any(|who| self.undo(who)) {
            if self.dice.roll(4) == 0 {
                self.host.checkpoint();
                self.restart();
            }
        }
        if self.edits.is_empty() {
            let ext = self.host.ext;
            let now = self.bytes.last().unwrap();
            same(&read(&self.bytes[0], ext), &read(now, ext))
                .unwrap_or_else(|err| panic!("undoing everything: {err}"));
            self.seen.whole += 1;
        }
    }
}

fn played(seed: u64, ext: &'static str) -> Seen {
    let run = catch_unwind(AssertUnwindSafe(|| {
        let mut play = Play::new(seed, ext);
        for _ in 0..STEPS {
            play.step();
        }
        play.unwind();
        play.seen
    }));
    run.unwrap_or_else(|cause| {
        eprintln!("SHEET_SEED={seed} fails on {ext}");
        resume_unwind(cause)
    })
}

#[test]
fn random_days_match_sheet_edit_and_undo_to_the_first_drawing() {
    if let Ok(seed) = std::env::var("SHEET_SEED") {
        let seed = seed.parse().unwrap();
        for ext in ["dxf", "dwg"] {
            played(seed, ext);
        }
        return;
    }
    let start = Instant::now();
    let mut total = Seen::default();
    let mut seeds = 0;
    let asked: Option<u64> = std::env::var("SHEET_SEEDS")
        .ok()
        .map(|text| text.parse().unwrap());
    let more = |seeds: u64| match asked {
        Some(asked) => seeds < asked,
        None => seeds < FEWEST || start.elapsed() < LONGEST,
    };
    while more(seeds) {
        let seen = played(seeds, if seeds % 2 == 0 { "dxf" } else { "dwg" });
        total.landed += seen.landed;
        total.dropped += seen.dropped;
        total.undone += seen.undone;
        total.whole += seen.whole;
        for (word, count) in seen.refused {
            *total.refused.entry(word).or_default() += count;
        }
        seeds += 1;
    }
    println!(
        "{seeds} seeds: {} landed, {} dropped, {:?} refused, {} undone, {} back to the start",
        total.landed, total.dropped, total.refused, total.undone, total.whole
    );
    assert!(total.landed > 10 && total.undone > 10 && total.whole > 0);
    assert!(!total.refused.is_empty());
}
