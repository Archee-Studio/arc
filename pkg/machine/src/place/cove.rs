mod ball;
mod face;
mod fill;

use crate::model::{Piece, Round};
use crate::value::{Quantity, Value};
use arc_kernel::solid::{Body, FeatureKind, Leaf, Pose};

use super::Placer;
use super::fields::Fields;
use super::spot::Spot;
use super::store::RawPiece;
use super::types::{Found, Placed, Wrong};
use ball::{Bar, balls};
use face::{Rim, planes, sections};
use fill::{Fill, Made, Short, Site};

const HALVES: i32 = 30;
const LEAST: f64 = 0.1;

#[derive(Clone, Debug)]
pub(super) struct Cove {
    mover: usize,
    host: usize,
    r: f64,
}

struct One {
    child: usize,
    body: Body,
}

struct Pair<'o> {
    own: &'o One,
    host: &'o One,
    rest: Body,
    rims: Vec<Vec<Rim>>,
}

impl Placed {
    pub(super) fn cove(&mut self, fields: &Fields, pair: &[Spot]) {
        if let (Some(r), [mover, host]) = (fields.round, pair) {
            self.coves.push(Cove {
                mover: mover.child,
                host: host.child,
                r,
            });
        }
    }
}

fn posed(raws: &[RawPiece], pose: &Pose) -> Vec<Leaf> {
    let leaves = raws.iter().map(|raw| {
        let leaf = Leaf::new(String::new(), raw.shape.clone(), pose.then(&raw.pose))
            .with_kind(raw.kind)
            .with_edge_kinds(raw.edge_kinds.clone());
        if raw.hollow { leaf.hole() } else { leaf }
    });
    leaves.collect()
}

fn part(leaves: Vec<Leaf>) -> Body {
    Body {
        path: String::new(),
        leaves,
    }
}

fn rims(own: &Body, host: &Body) -> Vec<Vec<Rim>> {
    let mut faces: Vec<Pose> = Vec::new();
    for leaf in host.leaves.iter().filter(|leaf| !leaf.cut) {
        for plane in planes(&leaf.shape) {
            let plane = leaf.pose.then(&plane);
            let same = |face: &Pose| {
                (face.x - plane.x).size() < 1e-9 && plane.x.dot(face.at - plane.at).abs() < 1e-9
            };
            if !faces.iter().any(same) {
                faces.push(plane);
            }
        }
    }
    let mut out = Vec::new();
    for leaf in own.leaves.iter().filter(|leaf| !leaf.cut) {
        for face in &faces {
            let found = sections(&leaf.shape, &leaf.back.then(face));
            out.extend(found.into_iter().map(|mut rims| {
                for rim in &mut rims {
                    rim.face = leaf.pose.then(&rim.face);
                }
                rims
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
            host: &pair.host.body,
            rest: &pair.rest,
            r,
        };
        for rims in &pair.rims {
            site.fills(rims, &mut out)?;
        }
    }
    Ok(out)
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
            if self.raws(child.id)?.iter().any(|raw| !raw.trims.is_empty()) {
                return Ok(Some(Wrong::new(
                    format!(
                        "`round` cannot follow the leaning walls of `{}` yet",
                        child.name
                    ),
                    "leave it out here, and round that edge last: fillet { r = 3 mm, edges = [\"rib.start floor.top\"] }",
                )));
            }
            let entry = self.entry(child.id)?;
            let what = if !entry.solid && !entry.fused {
                "is a part of its own"
            } else if self.cuts(child.id)? == Some(true) {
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
            if !(entry.solid || entry.fused) || self.cuts(child.id)? != Some(false) {
                continue;
            }
            if entry.fused {
                for pose in &child.poses {
                    let mut lumps = Vec::new();
                    self.lumps(child.id, index, pose, 0, &mut lumps)?;
                    out.push(One {
                        child: index,
                        body: part(lumps.into_iter().map(|lump| lump.leaf).collect()),
                    });
                }
                continue;
            }
            let raws = self.raws(child.id)?;
            out.extend(child.poses.iter().map(|pose| One {
                child: index,
                body: part(posed(&raws, pose)),
            }));
        }
        Ok(out)
    }

    pub(super) fn coved(&self, placed: &mut Placed) -> Found<()> {
        if placed.coves.is_empty() {
            return Ok(());
        }
        for cove in &placed.coves {
            if let Some(wrong) = self.melts(placed, cove)? {
                return Err(wrong);
            }
        }
        let ones = self.ones(placed)?;
        let (mut bars, mut last): (Vec<Bar>, usize) = (Vec::new(), 0);
        for cove in std::mem::take(&mut placed.coves) {
            let made = joined(placed, &ones, &cove)?;
            bars.extend(made.bars);
            last = cove.mover;
            if let Some(child) = placed.children.get_mut(last) {
                child.rounds.push(round(cove.r, made.fills));
            }
        }
        let balls = balls(&bars);
        let size = bars.first().map_or(0.0, |bar| bar.r);
        if let Some(child) = placed.children.get_mut(last).filter(|_| !balls.is_empty()) {
            child.rounds.push(round(size, balls));
        }
        Ok(())
    }
}

fn round(size: f64, fills: Vec<Fill>) -> Round {
    let pieces = fills.into_iter().map(|fill| Piece {
        shape: fill.shape,
        pose: fill.pose,
        cut: false,
        trims: Vec::new(),
    });
    Round {
        size,
        pieces: pieces.collect(),
        kind: FeatureKind::Round,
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
        own.filter(move |(_, one)| one.child == child)
            .map(move |(index, own)| (index, own, other))
    });
    for (index, own, other) in ways {
        let near = own.body.bounds();
        for host in ones.iter().filter(|one| one.child == other) {
            let meets = near
                .zip(host.body.bounds())
                .is_some_and(|(a, b)| a.meets(&b, 1e-6));
            if !meets {
                continue;
            }
            let others = ones.iter().enumerate().filter(|(at, _)| *at != index);
            let rest = others.flat_map(|(_, one)| one.body.leaves.iter().cloned());
            pairs.push(Pair {
                own,
                host,
                rest: part(rest.collect()),
                rims: rims(&own.body, &host.body),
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
