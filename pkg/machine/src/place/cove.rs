mod ball;
mod cast;
mod clip;
mod ends;
mod face;
mod fill;
mod heel;
mod lean;
mod made;

use crate::model::{Piece, Round};
use crate::value::{Quantity, Value};
use arc_kernel::solid::{Body, FeatureKind, Leaf, Pose, Shape};

use super::Placer;
use super::fields::Fields;
use super::spot::Spot;
use super::store::RawPiece;
use super::things::Things;
use super::types::{Found, Placed, Wrong};
use ball::balls;
use cast::{Pairs, casts};
use clip::Lap;
use ends::size;
use face::{Rim, planes, sections};
use fill::{Fill, Short, Site};
use lean::{leans, leant};
use made::Made;

const HALVES: i32 = 30;
const LEAST: f64 = 0.1;
const SKIN: f64 = 1e-6;
const TOP: f64 = 1e-7;
const BRIM: f64 = 0.05;
const THIN: f64 = 1e-6;

#[derive(Clone, Debug)]
pub(super) struct Cove {
    mover: usize,
    host: usize,
    r: f64,
}

struct One {
    child: usize,
    body: Body,
    cut: bool,
}

struct Pair<'o> {
    own: &'o One,
    host: &'o One,
    rest: Body,
    laps: Vec<Lap>,
}

impl Placed {
    pub(super) fn cove(&mut self, fields: &Fields, pair: &[Spot]) {
        if let (Some(r), [mover, host]) = (fields.round, pair) {
            let pair = (mover.child.min(host.child), mover.child.max(host.child));
            self.said.push(pair);
            self.plain.extend((r <= 0.0).then_some(mover.child));
            let cove = Cove {
                mover: mover.child,
                host: host.child,
                r,
            };
            self.coves.extend((r > 0.0).then_some(cove));
        }
    }
}

fn posed(raws: &[RawPiece], pose: &Pose, cut: bool) -> Vec<Leaf> {
    let leaves = raws.iter().filter(|raw| !(cut && raw.hollow)).map(|raw| {
        let leaf = Leaf::new(String::new(), raw.shape.clone(), pose.then(&raw.pose))
            .with_kind(raw.kind)
            .with_edge_kinds(raw.edge_kinds.clone())
            .trimmed(&raw.trims);
        if cut || raw.hollow { leaf.hole() } else { leaf }
    });
    leaves.collect()
}

fn part(leaves: Vec<Leaf>) -> Body {
    Body {
        path: String::new(),
        leaves,
    }
}

fn faces(host: &One) -> Vec<Pose> {
    let mut faces: Vec<Pose> = Vec::new();
    for leaf in host.body.leaves.iter().filter(|leaf| leaf.cut == host.cut) {
        for plane in planes(&leaf.shape) {
            let mut plane = leaf.pose.then(&plane);
            if leans(leaf) && !leaf.contains(plane.at - plane.x * SKIN) {
                continue;
            }
            if host.cut {
                plane = Pose::new(plane.at, -plane.x, plane.y);
            }
            let same = |face: &Pose| {
                (face.x - plane.x).size() < 1e-9 && plane.x.dot(face.at - plane.at).abs() < 1e-9
            };
            if !faces.iter().any(same) {
                faces.push(plane);
            }
        }
    }
    faces
}

fn around(leaf: &Leaf, face: &Pose) -> Vec<Vec<Rim>> {
    let found = sections(&leaf.shape, &leaf.back.then(face));
    let seated = found.into_iter().map(|mut rims| {
        for rim in &mut rims {
            rim.face = leaf.pose.then(&rim.face);
        }
        leant(leaf, rims)
    });
    seated.collect()
}

fn rounded(leaf: &Leaf, rim: &Rim) -> f64 {
    if leaf.trims.is_empty() || rim.edge.round().is_some() {
        return 0.0;
    }
    let (at, out) = (rim.at(0.5), rim.out(0.5));
    let inset = |deep: f64| {
        let holds = |far: f64| leaf.contains(at + rim.up() * deep - out * far);
        let far = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0]
            .into_iter()
            .find(|far| holds(*far));
        let (mut low, mut high) = (0.0, far.filter(|_| !holds(SKIN))?);
        for _ in 0..HALVES {
            let middle = f64::midpoint(low, high);
            if holds(middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(high)
    };
    match (inset(TOP), inset(4.0 * TOP)) {
        (Some(near), Some(deep)) => 2.0_f64.mul_add(near, -deep),
        _ => 0.0,
    }
}

fn laps(own: &Body, host: &One) -> Vec<Lap> {
    let mut out = Vec::new();
    for face in faces(host) {
        let below = Pose::new(face.at, -face.x, face.y);
        let ground = host
            .body
            .leaves
            .iter()
            .filter(|leaf| !leaf.cut && !host.cut);
        let (mut edges, mut brim): (Vec<Rim>, Vec<Rim>) = (Vec::new(), Vec::new());
        for leaf in ground {
            for rim in around(leaf, &below).into_iter().flatten() {
                let far = rounded(leaf, &rim);
                let rim = if far > BRIM { rim.inset(far) } else { rim };
                brim.extend((far > BRIM).then_some(rim));
                edges.push(rim);
            }
        }
        for leaf in own.leaves.iter().filter(|leaf| !leaf.cut) {
            out.extend(around(leaf, &face).into_iter().map(|own| Lap {
                own,
                host: edges.clone(),
                brim: brim.clone(),
            }));
        }
    }
    out
}

fn filled(pairs: &[Pair<'_>], r: f64) -> Result<Made, Short> {
    let mut out = Made::default();
    for pair in pairs {
        let site = Site {
            own: &pair.own.body,
            host: if pair.host.cut {
                &pair.rest
            } else {
                &pair.host.body
            },
            rest: &pair.rest,
            r,
        };
        for lap in &pair.laps {
            site.fills(lap, &mut out)?;
        }
    }
    out.whole()
}

fn largest(pairs: &[Pair<'_>], r: f64) -> Option<f64> {
    let (mut low, mut high) = (0.0, r);
    for _ in 0..HALVES {
        let middle = f64::midpoint(low, high);
        if filled(pairs, middle).is_ok() {
            low = middle;
        } else {
            high = middle;
        }
    }
    let size = low.mul_add(10.0, 1e-3).floor() / 10.0;
    (size >= LEAST).then_some(size)
}

impl Placer<'_> {
    fn melts(&self, placed: &Placed, cove: &Cove) -> Found<Option<Wrong>> {
        for index in [cove.mover, cove.host] {
            let Some(child) = placed.children.get(index) else {
                continue;
            };
            let room = index == cove.host && self.cuts(child.id)? == Some(true);
            let entry = self.entry(child.id)?;
            let what = if !entry.solid && !entry.fused && !room {
                "is a part of its own"
            } else if !room && self.cuts(child.id)? == Some(true) {
                "takes material away"
            } else {
                continue;
            };
            return Ok(Some(Wrong::new(
                format!(
                    "`round` fills the corner between two solids cast in one piece, but `{}` {what}",
                    child.name
                ),
                "leave `round` out of this join",
            )));
        }
        Ok(None)
    }

    fn ones(&self, placed: &Placed) -> Found<Vec<One>> {
        let mut out = Vec::new();
        for (index, child) in placed.children.iter().enumerate() {
            let entry = self.entry(child.id)?;
            let cut = self.cuts(child.id)? == Some(true);
            if cut && !placed.coves.iter().any(|cove| cove.host == index) {
                continue;
            }
            if !(entry.solid || entry.fused) {
                continue;
            }
            if entry.fused {
                for pose in &child.poses {
                    let mut lumps = Vec::new();
                    self.lumps(child.id, index, pose, 0, &mut lumps)?;
                    out.push(One {
                        child: index,
                        body: part(lumps.into_iter().map(|lump| lump.leaf).collect()),
                        cut,
                    });
                }
                continue;
            }
            let raws = self.raws(child.id)?;
            out.extend(child.poses.iter().map(|pose| One {
                child: index,
                body: part(posed(&raws, pose, cut)),
                cut,
            }));
        }
        Ok(out)
    }

    pub(super) fn coved(
        &self,
        id: usize,
        placed: &mut Placed,
        things: &Things,
        auto: bool,
    ) -> Found<()> {
        let cast = auto && self.cast(id)?;
        if placed.coves.is_empty() && !cast {
            return Ok(());
        }
        for cove in &placed.coves {
            if let Some(wrong) = self.melts(placed, cove)? {
                return Err(wrong);
            }
        }
        let ones = self.ones(placed)?;
        let (mut typed, mut last) = (Made::default(), 0);
        for cove in std::mem::take(&mut placed.coves) {
            let made = joined(placed, &ones, &cove)?;
            typed.join(&made);
            last = cove.mover;
            if let Some(child) = placed.children.get_mut(last) {
                child
                    .rounds
                    .push(round(cove.r, made.fills, FeatureKind::Round));
                if !made.heels.is_empty() {
                    child
                        .rounds
                        .push(round(cove.r, made.heels, FeatureKind::Blend));
                }
            }
        }
        if cast {
            self.softened(id, placed, (things, &ones), &mut typed)?;
            last = placed
                .children
                .iter()
                .position(|child| !child.rounds.is_empty())
                .unwrap_or(last);
        }
        let mut balls = balls(&typed.bars);
        balls.sort_by(|a, b| size(a).total_cmp(&size(b)));
        if let Some(child) = placed.children.get_mut(last) {
            for alike in balls.chunk_by(|a, b| size(a).total_cmp(&size(b)).is_eq()) {
                let each = alike.first().map_or(0.0, size);
                let rounds = round(each, alike.to_vec(), FeatureKind::Round);
                child.rounds.push(rounds);
            }
        }
        Ok(())
    }
}

impl Placer<'_> {
    fn softened(
        &self,
        id: usize,
        placed: &mut Placed,
        (things, ones): (&Things, &[One]),
        typed: &mut Made,
    ) -> Found<()> {
        let pairs = Pairs {
            said: placed.said.clone(),
            plain: placed.plain.clone(),
            blent: self.blent(things)?,
            on: self.standing(id, placed)?,
        };
        let (holes, flats) = (self.holes(placed)?, self.flats(id, placed, things)?);
        for cast in casts(ones, &holes, &flats, &pairs, typed) {
            typed.bars.extend(cast.bars);
            let rounds = [
                (cast.fills, FeatureKind::Round),
                (cast.heels, FeatureKind::Blend),
            ];
            let rounds = rounds.into_iter().filter(|(fills, _)| !fills.is_empty());
            let rounds = rounds.map(|(fills, kind)| round(cast.r, fills, kind));
            if let Some(child) = placed.children.get_mut(cast.child) {
                child.rounds.extend(rounds);
            }
        }
        Ok(())
    }
}

fn round(size: f64, fills: Vec<Fill>, kind: FeatureKind) -> Round {
    let solid = |fill: &Fill| match &fill.shape {
        Shape::Extrude { length, .. } => *length > THIN,
        Shape::Turn { sweep, .. } => *sweep > THIN,
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => true,
    };
    let pieces = fills.into_iter().filter(solid).map(|fill| Piece {
        shape: fill.shape,
        pose: fill.pose,
        cut: false,
        trims: fill.trims,
    });
    Round {
        size,
        pieces: pieces.collect(),
        kind,
    }
}

fn joined(placed: &Placed, ones: &[One], cove: &Cove) -> Result<Made, Wrong> {
    let name = |index: usize| {
        let child = placed.children.get(index);
        child.map_or("", |child| child.name.as_str())
    };
    let (mover, host) = (name(cove.mover), name(cove.host));
    let mut pairs = Vec::new();
    let ways = [(cove.mover, cove.host), (cove.host, cove.mover)];
    let ways = ways.into_iter().flat_map(|(child, other)| {
        let own = ones.iter().enumerate();
        own.filter(move |(_, one)| one.child == child && !one.cut)
            .map(move |(index, own)| (index, own, other))
    });
    for (index, own, other) in ways {
        let near = own.body.bounds();
        for host in ones.iter().filter(|one| one.child == other) {
            let mut leaves = host.body.leaves.iter();
            let meets = near.is_some_and(|near| leaves.any(|leaf| near.meets(&leaf.bounds, 1e-6)));
            if !meets {
                continue;
            }
            let others = ones.iter().enumerate().filter(|(at, _)| *at != index);
            let rest = others.flat_map(|(_, one)| one.body.leaves.iter().cloned());
            pairs.push(Pair {
                own,
                host,
                rest: part(rest.collect()),
                laps: laps(&own.body, host),
            });
        }
    }
    let size = |mm: f64| Value::Number(Quantity::plain(mm)).to_string();
    let r = cove.r;
    let found = match filled(&pairs, r) {
        Ok(found) => found,
        Err(short) => {
            let why = match short {
                Short::Floor => "the flat face ends too near",
                Short::Wall => "the wall beside the corner is too low",
                Short::Corner => "an inner corner or a gap is too narrow",
            };
            let fix = largest(&pairs, r).map_or_else(
                || "leave `round` out here, or give the joint more room".to_owned(),
                |most| format!("the largest that fits is {} mm", size(most)),
            );
            let message = format!(
                "a round of {} mm does not fit where `{mover}` meets `{host}`: {why}",
                size(r)
            );
            return Err(Wrong::new(message, fix));
        }
    };
    if found.fills.is_empty() {
        return Err(Wrong::new(
            format!("`round` finds no open inner corner where `{mover}` meets `{host}`"),
            "it fills the corner beside a solid that stands on a flat face; leave it out where the sides are flush or the face is round",
        ));
    }
    Ok(found)
}
