use arc_solid::Body;

use super::super::block::RingMemo;
use super::super::open::{Made, Spot};
use crate::camera::Camera;
use crate::sight::Plane;

pub(super) struct Task {
    pub(super) name: String,
    pub(super) camera: Camera,
    pub(super) cell: (i32, i32),
    pub(super) key: Key,
    pub(super) cached: Option<(Made, Vec<bool>)>,
    pub(super) plain: Plain,
}

impl Task {
    pub(super) fn weight(&self) -> usize {
        if self.cached.is_some() {
            1
        } else if self.name == "iso" {
            4
        } else if self.name.starts_with("section") {
            3
        } else {
            2
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) name: String,
    pub(super) hidden: bool,
    pub(super) bores: bool,
    pub(super) upper: bool,
}

struct Kept {
    key: Key,
    spots: Vec<Spot>,
    made: Made,
    used: Vec<bool>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Cut {
    pub(super) plane: Option<Plane>,
    pub(super) keep: Vec<bool>,
    pub(super) bodies: Vec<Body>,
}

#[derive(Clone, Default)]
pub(super) struct Plain {
    kept: Vec<(Key, Made)>,
    cuts: Vec<(Key, Cut, Made)>,
}

impl Plain {
    pub(super) fn made(&mut self, key: &Key, make: impl FnOnce() -> Made) -> Made {
        if let Some((_, made)) = self.kept.iter().find(|(own, _)| own == key) {
            return made.clone();
        }
        let made = make();
        self.kept.push((key.clone(), made.clone()));
        made
    }

    pub(super) fn cut(&mut self, key: &Key, cut: Cut, make: impl FnOnce(&[Body]) -> Made) -> Made {
        let found = self
            .cuts
            .iter()
            .find(|(own, known, _)| own == key && *known == cut);
        if let Some((_, _, made)) = found {
            return made.clone();
        }
        let made = make(&cut.bodies);
        self.cuts.push((key.clone(), cut, made.clone()));
        made
    }

    pub(super) fn for_key(&self, key: &Key) -> Self {
        Self {
            kept: self
                .kept
                .iter()
                .filter(|(own, _)| own == key)
                .cloned()
                .collect(),
            cuts: self
                .cuts
                .iter()
                .filter(|(own, _, _)| own == key)
                .cloned()
                .collect(),
        }
    }

    pub(super) fn merge(&mut self, other: Self) {
        for (key, made) in other.kept {
            if !self.kept.iter().any(|(own, _)| *own == key) {
                self.kept.push((key, made));
            }
        }
        for (key, cut, made) in other.cuts {
            if !self
                .cuts
                .iter()
                .any(|(own, known, _)| *own == key && *known == cut)
            {
                self.cuts.push((key, cut, made));
            }
        }
    }
}

#[derive(Default)]
pub(in crate::sheet) struct Memo {
    kept: Vec<Kept>,
    plain: Plain,
    pub(in crate::sheet) rings: RingMemo,
}

impl Memo {
    pub(super) fn get(&self, key: &Key, spots: &[Spot]) -> Option<(Made, Vec<bool>)> {
        let shows = |spot: &&Spot| spot.shows(&key.name);
        let shown: Vec<Spot> = spots.iter().filter(shows).cloned().collect();
        let kept = self
            .kept
            .iter()
            .find(|kept| kept.key == *key && kept.spots == shown)?;
        Some((kept.made.clone(), kept.used.clone()))
    }

    pub(super) fn plain_for(&self, key: &Key) -> Plain {
        self.plain.for_key(key)
    }

    pub(super) fn record(
        &mut self,
        key: Key,
        spots: &[Spot],
        made: Made,
        own: Vec<bool>,
        plain: Plain,
    ) {
        let shows = |spot: &&Spot| spot.shows(&key.name);
        let shown: Vec<Spot> = spots.iter().filter(shows).cloned().collect();
        self.plain.merge(plain);
        if !self
            .kept
            .iter()
            .any(|kept| kept.key == key && kept.spots == shown)
        {
            self.kept.push(Kept {
                key,
                spots: shown,
                made,
                used: own,
            });
        }
    }

    pub(super) fn apply_used(name: &str, spots: &[Spot], own: &[bool], used: &mut [bool]) {
        let mine = spots
            .iter()
            .zip(used.iter_mut())
            .filter(|(spot, _)| spot.shows(name));
        for ((_, slot), flag) in mine.zip(own) {
            *slot |= *flag;
        }
    }
}
