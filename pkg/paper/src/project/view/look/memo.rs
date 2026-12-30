use arc_kernel::solid::Body;

pub(crate) use crate::layout::order::Order;
pub(crate) use crate::project::part::axle::Axle;
pub(crate) use crate::layout::table::block::RingMemo;
use crate::project::view::camera::Camera;
use crate::project::view::open::{Made, Spot};
use crate::project::view::sight::Plane;
use crate::project::view::window;

pub(crate) struct Task {
    pub(crate) name: String,
    pub(crate) camera: Camera,
    pub(crate) cell: (i32, i32),
    pub(crate) key: Key,
    pub(crate) cached: Option<(Made, Vec<bool>)>,
    pub(crate) plain: Plain,
}

impl Task {
    pub(crate) fn weight(&self) -> usize {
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
pub(crate) struct Key {
    pub(crate) name: String,
    pub(crate) hidden: bool,
    pub(crate) bores: bool,
    pub(crate) upper: bool,
    pub(crate) rooms: Vec<String>,
}

struct Kept {
    key: Key,
    spots: Vec<Spot>,
    made: Made,
    used: Vec<bool>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Cut {
    pub(crate) plane: Option<Plane>,
    pub(crate) keep: Vec<bool>,
    pub(crate) whole: Vec<bool>,
    pub(crate) bodies: Vec<Body>,
}

#[derive(Clone, Default)]
pub(crate) struct Plain {
    kept: Vec<(Key, Made)>,
    cuts: Vec<(Key, Cut, Made)>,
}

impl Plain {
    pub(crate) fn made(&mut self, key: &Key, make: impl FnOnce() -> Made) -> Made {
        if let Some((_, made)) = self.kept.iter().find(|(own, _)| own == key) {
            return made.clone();
        }
        let made = make();
        self.kept.push((key.clone(), made.clone()));
        made
    }

    pub(crate) fn cut(&mut self, key: &Key, cut: Cut, make: impl FnOnce(&[Body]) -> Made) -> Made {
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

    pub(crate) fn for_key(&self, key: &Key) -> Self {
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

    pub(crate) fn merge(&mut self, other: Self) {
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
pub(crate) struct Memo {
    kept: Vec<Kept>,
    plain: Plain,
    pub(crate) rings: RingMemo,
}

impl Memo {
    pub(crate) fn get(&self, key: &Key, spots: &[Spot]) -> Option<(Made, Vec<bool>)> {
        let shows = |spot: &&Spot| spot.shows(&key.name);
        let shown: Vec<Spot> = spots.iter().filter(shows).cloned().collect();
        let kept = self
            .kept
            .iter()
            .find(|kept| kept.key == *key && kept.spots == shown)?;
        Some((kept.made.clone(), kept.used.clone()))
    }

    pub(crate) fn plain_for(&self, key: &Key) -> Plain {
        self.plain.for_key(key)
    }

    pub(crate) fn record(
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

    pub(crate) fn apply_used(name: &str, spots: &[Spot], own: &[bool], used: &mut [bool]) {
        let mine = spots
            .iter()
            .zip(used.iter_mut())
            .filter(|(spot, _)| spot.shows(name));
        for ((_, slot), flag) in mine.zip(own) {
            *slot |= *flag;
        }
    }
}

pub(crate) fn peeked(
    order: &Order<'_>,
    bodies: &[Body],
    (names, fixed, axles): (&[String], &[bool], &[Axle]),
    mut spots: Vec<Spot>,
) -> Vec<Spot> {
    let views: Vec<(String, Camera)> = names
        .iter()
        .filter(|name| *name != "iso" && *name != "half")
        .filter_map(|name| Some((name.clone(), Camera::named(name)?)))
        .collect();
    window::named(bodies, (fixed, &views, axles), &mut spots);
    if ![order.flag("open"), order.flag("auto")].contains(&Some(false))
        && !spots.iter().any(Spot::polygon)
    {
        let usual = window::usual((order.root, bodies), (fixed, &views, axles), &spots);
        spots.extend(usual);
    }
    spots
}
