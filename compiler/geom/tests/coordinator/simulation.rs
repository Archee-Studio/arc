use std::collections::BTreeMap;

use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

use crate::model::Sheet;
use crate::world::World;

const SEEDS: u64 = 1500;
pub(super) const BUSY: u64 = 700;
pub(super) const SETTLING: u64 = 6000;
pub(super) const RETRY: u64 = 25;
pub(super) const LAYERS: [&str; 4] = ["0", "DIM", "AUX", "Nét mảnh"];

pub(super) type Told<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    None,
    AnswersBeforeStoring,
    RebasesAgents,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen {
    pub(super) landed: u64,
    pub(super) merged: u64,
    pub(super) over: u64,
    pub(super) conflicts: u64,
    pub(super) blocked: u64,
    pub(super) undone: u64,
    pub(super) held: u64,
    pub(super) reloads: u64,
    pub(super) repeats: u64,
    pub(super) raced: u64,
    pub(super) waited: u64,
    pub(super) lost: u64,
    pub(super) doubled: u64,
    pub(super) cut: u64,
    pub(super) crashes: u64,
    pub(super) crashed_after_storing: u64,
    pub(super) crashed_after_committing: u64,
}

impl Seen {
    pub(super) const fn all(&self) -> [(&'static str, u64); 17] {
        [
            ("landed", self.landed),
            ("merged", self.merged),
            ("over", self.over),
            ("conflicts", self.conflicts),
            ("blocked", self.blocked),
            ("undone", self.undone),
            ("held", self.held),
            ("reloads", self.reloads),
            ("repeats", self.repeats),
            ("raced", self.raced),
            ("waited", self.waited),
            ("lost", self.lost),
            ("doubled", self.doubled),
            ("cut", self.cut),
            ("crashes", self.crashes),
            ("crashed_after_storing", self.crashed_after_storing),
            ("crashed_after_committing", self.crashed_after_committing),
        ]
    }
}

pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    pub(super) fn below(&mut self, sides: u64) -> u64 {
        self.roll() % sides
    }

    pub(super) fn percent(&mut self, chance: u64) -> bool {
        self.below(100) < chance
    }

    pub(super) fn pick<'a, T>(&mut self, all: &'a [T]) -> Option<&'a T> {
        let size = u64::try_from(all.len()).unwrap();
        let at = self.below(size.max(1));
        all.get(usize::try_from(at).unwrap())
    }
}

pub(super) fn drawn(dice: &mut Dice, sheet: &Sheet, at: u64) -> SheetOp {
    let marks: Vec<String> = sheet.marks.keys().map(|own| format!("{own:X}")).collect();
    let layer = (*dice.pick(&LAYERS).unwrap()).to_owned();
    let other = (*dice.pick(&LAYERS).unwrap()).to_owned();
    let (dx, dy) = (dice.below(9), dice.below(9));
    let fresh = format!("~{at}");
    let op = |kind: &str, handles: Vec<&String>, params: Value| json!({"id": at.to_string(), "kind": kind, "handles": handles, "params": params});
    let made = match (dice.below(100), dice.pick(&marks), dice.pick(&marks)) {
        (0..34, Some(one), _) => op("move", vec![one], json!({"dx": dx, "dy": dy})),
        (34..42, Some(one), _) => op(
            "copy",
            vec![one],
            json!({"dx": dx, "dy": dy, "new_handles": [fresh]}),
        ),
        (42..54, Some(one), _) => op("delete", vec![one], json!({})),
        (54..70, Some(one), Some(two)) => op(
            "replace",
            vec![one],
            json!({"cmd": "extend", "bounds": [two], "x": 0, "y": 0}),
        ),
        (70..78, Some(one), _) => op("set_props", vec![one], json!({"layer": layer})),
        (78..81, ..) => op("layer", vec![], json!({"action": "lock", "name": layer})),
        (81..86, ..) => op("layer", vec![], json!({"action": "unlock", "name": layer})),
        (86..89, ..) => op("layer", vec![], json!({"action": "new", "name": layer})),
        (89..91, ..) => op(
            "layer",
            vec![],
            json!({"action": "rename", "name": layer, "new_name": other}),
        ),
        _ => op(
            "create",
            vec![],
            json!({"cmd": "line", "new_handles": [fresh],
                "items": [{"t": "L", "layer": layer, "p": [dx, dy, dx, dy]}]}),
        ),
    };
    serde_json::from_value(made).unwrap()
}

fn seeds() -> (Vec<u64>, bool) {
    match std::env::var("SHEET_SEED") {
        Ok(seed) => (vec![seed.parse().unwrap()], true),
        Err(_) => {
            let count = std::env::var("SHEET_SEEDS").map_or(SEEDS, |own| own.parse().unwrap());
            ((0..count).collect(), false)
        }
    }
}

#[test]
fn every_seed_keeps_every_edit_and_every_client_agrees() {
    let (seeds, replay) = seeds();
    let mut total = BTreeMap::new();
    for seed in seeds {
        let seen = World::new(seed, Fault::None)
            .run()
            .unwrap_or_else(|err| panic!("SHEET_SEED={seed}: {err}"));
        for (name, count) in seen.all() {
            *total.entry(name).or_insert(0) += count;
        }
    }
    println!("{total:?}");
    if !replay {
        for (name, count) in total {
            assert!(count > 100, "{name} happened {count} times");
        }
    }
}

#[test]
fn a_seed_replays_the_same_run() {
    let run = || World::new(7, Fault::None).run().unwrap().all();
    assert_eq!(run(), run());
}

fn first_failure(fault: Fault) -> Option<String> {
    (0..60).find_map(|seed| World::new(seed, fault).run().err())
}

#[test]
fn the_simulation_catches_a_host_that_answers_before_it_stores() {
    let caught = first_failure(Fault::AnswersBeforeStoring).unwrap();
    assert!(caught.contains("was told"), "{caught}");
}

#[test]
fn the_simulation_catches_a_host_that_moves_an_agents_base() {
    let caught = first_failure(Fault::RebasesAgents).unwrap();
    assert!(caught.contains("saw"), "{caught}");
}
