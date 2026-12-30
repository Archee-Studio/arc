mod cut;
mod edge;
mod elem;
mod face;
mod keep;
mod knot;
mod pick;

use crate::kind::{Bevel, bevel};
use crate::value::{Quantity, Value};
use arc_kernel::solid::{Body, FeatureKind, Leaf, Pose, Trim, V3};

use super::Placer;
use super::things::Things;
use super::types::{Found, Placed, Wrong, blends};
use cut::{Short, Site, Size, Strip};
use edge::{End, Run};
use knot::knots;
use pick::{Item, follows, grown, push};

const HALVES: i32 = 24;
const LEAST: f64 = 0.05;

pub(super) struct Lump {
    pub(super) child: usize,
    pub(super) solid: usize,
    pub(super) copy: usize,
    pub(super) seat: Pose,
    pub(super) leaf: Leaf,
}

pub(super) struct Made {
    pub(super) trims: Vec<Trim>,
    pub(super) cuts: Vec<bool>,
    pub(super) refills: Vec<(usize, Trim)>,
}

fn whole(lumps: &[Lump]) -> Body {
    Body {
        path: String::new(),
        leaves: lumps.iter().map(|lump| lump.leaf.clone()).collect(),
    }
}

fn scaled(size: Size, by: f64) -> Size {
    match size {
        Size::Round(r) => Size::Round(r * by),
        Size::Bevel(cut) => Size::Bevel(Bevel {
            along: cut.along * by,
            deep: cut.deep * by,
            angle: cut.angle,
        }),
    }
}

fn wide(size: Size) -> f64 {
    match size {
        Size::Round(r) => r,
        Size::Bevel(cut) => cut.along,
    }
}

fn number(mm: f64) -> String {
    Value::Number(Quantity::plain(mm)).to_string()
}

fn feature_kind(size: Size) -> FeatureKind {
    match size {
        Size::Round(_) => FeatureKind::Fillet,
        Size::Bevel(_) => FeatureKind::Chamfer,
    }
}

struct Chain {
    runs: Vec<Run>,
    named: usize,
    left: Vec<Run>,
}

impl Chain {
    fn drop(&mut self, index: usize) -> bool {
        if self.runs.len() == self.named {
            return false;
        }
        if index < self.named {
            self.left.extend(self.runs.drain(self.named..));
            return true;
        }
        self.left.push(self.runs.remove(index));
        let mut held: Vec<Run> = self.runs.drain(..self.named).collect();
        let mut at = 0;
        while let Some(run) = held.get(at).copied() {
            at += 1;
            for (tip, out) in End::BOTH.map(|end| run.tip(end)) {
                let next = |other: &mut Run| follows(other, tip, out);
                held.extend(self.runs.extract_if(.., next));
            }
        }
        self.left.append(&mut self.runs);
        self.runs = held;
        true
    }
}

fn fitted(
    solid: &Body,
    lumps: &[Lump],
    (runs, named): (&[Run], usize),
    size: Size,
) -> Result<Made, Short> {
    let mut chain = Chain {
        runs: runs.to_vec(),
        named,
        left: Vec::new(),
    };
    loop {
        match made(solid, lumps, &chain, size) {
            Ok(found) => return Ok(found),
            Err((short, index)) if !chain.drop(index) => return Err(short),
            Err(_) => {}
        }
    }
}

fn made(
    solid: &Body,
    lumps: &[Lump],
    Chain { runs, left, .. }: &Chain,
    size: Size,
) -> Result<Made, (Short, usize)> {
    let kind = feature_kind(size);
    let site = Site { solid, size };
    let mut strips: Vec<Strip> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let smooth = End::BOTH.map(|end| {
            let (at, out) = run.tip(end);
            let rest = runs.iter().enumerate().filter(|(other, _)| *other != index);
            let mut rest = rest.map(|(_, other)| other).chain(left);
            rest.any(|other| follows(other, at, out))
        });
        strips.push(site.strip(run, smooth).map_err(|short| (short, index))?);
    }
    let mut out = Made {
        trims: Vec::new(),
        cuts: Vec::new(),
        refills: Vec::new(),
    };
    let mut keep = |trim: Trim, at: V3, hollow: bool| {
        if hollow {
            for (index, lump) in lumps.iter().enumerate().filter(|(_, lump)| lump.leaf.cut) {
                let near = |way: V3| {
                    [1e-3, -1e-3]
                        .iter()
                        .any(|by| lump.leaf.contains(at + way * *by))
                };
                let diagonal = V3::new(1.0, 1.0, 1.0);
                let others = [
                    V3::new(1.0, 1.0, -1.0),
                    V3::new(1.0, -1.0, 1.0),
                    V3::new(-1.0, 1.0, 1.0),
                ];
                let ways = [V3::X, V3::Y, V3::Z, diagonal].into_iter().chain(others);
                if ways.into_iter().any(near) {
                    let local = Trim {
                        pose: lump.leaf.back.then(&trim.pose),
                        shape: trim.shape.clone(),
                        kind: trim.kind,
                    };
                    out.refills.push((index, local));
                }
            }
        }
        out.trims.push(trim);
        out.cuts.push(!hollow);
    };
    for strip in &strips {
        let at = strip.run.edge.spot(strip.run.middle());
        let hollow = strip.run.corner.hollow;
        keep(strip.trim(kind), at, hollow);
    }
    for (trim, at, hollow) in knots(&strips, size, kind) {
        keep(trim, at, hollow);
    }
    let mut after = solid.clone();
    for (index, trim) in &out.refills {
        if let Some(leaf) = after.leaves.get_mut(*index) {
            *leaf = leaf.clone().trimmed(std::slice::from_ref(trim));
        }
    }
    let new = out.trims.iter().zip(&out.cuts).map(|(trim, cut)| {
        let leaf = Leaf::new(String::new(), trim.shape.clone(), trim.pose).with_kind(trim.kind);
        if *cut { leaf.hole() } else { leaf }
    });
    after.leaves.extend(new);
    let site = Site {
        solid: &after,
        size,
    };
    if let Some(index) = strips.iter().position(|strip| !site.remains(strip)) {
        return Err((Short::Meet, index));
    }
    Ok(out)
}

impl Placer<'_> {
    pub(super) fn lumps(
        &self,
        id: usize,
        child: usize,
        pose: &Pose,
        copy: usize,
        out: &mut Vec<Lump>,
    ) -> Found<()> {
        if self.entry(id)?.solid {
            let cut = self.cuts(id)? == Some(true);
            for raw in self.raws(id)? {
                if cut && raw.hollow {
                    continue;
                }
                let leaf = Leaf::new(String::new(), raw.shape, pose.then(&raw.pose))
                    .with_kind(raw.kind)
                    .with_edge_kinds(raw.edge_kinds);
                let leaf = leaf.trimmed(&raw.trims);
                out.push(Lump {
                    child,
                    solid: id,
                    copy,
                    seat: *pose,
                    leaf: if cut != raw.hollow { leaf.hole() } else { leaf },
                });
            }
            return Ok(());
        }
        for inner in &self.place(id)?.children {
            if !self.melted(inner.id)? {
                continue;
            }
            for (step, own) in inner.poses.iter().enumerate() {
                self.lumps(inner.id, child, &pose.then(own), copy * 1000 + step, out)?;
            }
        }
        Ok(())
    }

    pub(super) fn blended(&self, id: usize, placed: &mut Placed, things: &Things) -> Found<()> {
        let mut asked = Vec::new();
        for (index, (_, child)) in things.rows.iter().enumerate() {
            let entry = self.entry(*child)?;
            if entry.solid && blends(&entry.of) {
                asked.push(index);
            }
        }
        if asked.is_empty() {
            return Ok(());
        }
        let mut lumps = Vec::new();
        for (index, child) in placed.children.iter().enumerate() {
            if !self.melted(child.id)? {
                continue;
            }
            for (copy, pose) in child.poses.iter().enumerate() {
                self.lumps(child.id, index, pose, copy, &mut lumps)?;
            }
            for round in &child.rounds {
                for piece in &round.pieces {
                    let leaf = Leaf::new(String::new(), piece.shape.clone(), piece.pose)
                        .with_kind(round.kind)
                        .trimmed(&piece.trims);
                    lumps.push(Lump {
                        child: index,
                        solid: child.id,
                        copy: 0,
                        seat: Pose::default(),
                        leaf,
                    });
                }
            }
        }
        for index in asked {
            self.blend(id, (index, things), &mut lumps, placed)?;
        }
        Ok(())
    }

    pub(super) fn blent(&self, things: &Things) -> Found<Vec<(usize, usize)>> {
        let mut out = Vec::new();
        for (_, id) in &things.rows {
            let entry = self.entry(*id)?;
            let Some(Value::List(items)) = entry.fact("edges").filter(|_| blends(&entry.of)) else {
                continue;
            };
            for item in items.iter().filter_map(Value::text) {
                let paths = Item::new(item, &things.rows).paths.into_iter();
                let named = paths.filter_map(|path| things.position(path.first()?));
                if let [one, two] = named.collect::<Vec<_>>().as_slice() {
                    out.push((*one.min(two), *one.max(two)));
                }
            }
        }
        Ok(out)
    }

    fn blend(
        &self,
        id: usize,
        (index, things): (usize, &Things),
        lumps: &mut Vec<Lump>,
        placed: &mut Placed,
    ) -> Found<()> {
        let Some((name, own)) = things.get(index) else {
            return Ok(());
        };
        let sizes = self.sizes(*own)?;
        let given = |known: &str| sizes.iter().find(|(k, _)| k == known);
        let size = if let Some((_, value)) = given("size") {
            let found = bevel(value).ok_or_else(|| {
                Wrong::new(
                    format!("`size` is not a chamfer: {value}"),
                    "write 2 mm, or [3 mm, 15 deg] for a length and its angle",
                )
            })?;
            Size::Bevel(found)
        } else {
            let r = given("r").and_then(|(_, value)| value.number());
            Size::Round(r.map_or(0.0, |r| r.base))
        };
        let items = match given("edges") {
            Some((_, Value::List(items))) if items.is_empty() => return Ok(()),
            Some((_, Value::List(items))) => items.clone(),
            _ => Vec::new(),
        };
        let mut runs: Vec<Run> = Vec::new();
        let solid = whole(lumps);
        if items.is_empty() {
            return Err(Wrong::new(
                format!("`{name}` names no edge"),
                "write edges = [\"base.top wall.front\"], the two faces that meet there",
            ));
        }
        for item in &items {
            let Some(text) = item.text() else {
                return Err(Wrong::new(
                    "an edge is named by text",
                    "write \"base.top wall.front\", \"boss.end\", or \"base vertical\"",
                ));
            };
            let item = Item::new(text, &things.rows);
            let found = self.picked(id, &item, (&solid, lumps), things)?;
            for run in found {
                push(&mut runs, run);
            }
        }
        let named = runs.len();
        grown(&solid, lumps, &mut runs);
        let chain = (runs.as_slice(), named);
        let found = fitted(&solid, lumps, chain, size)
            .map_err(|short| wrong(short, &solid, lumps, chain, size))?;
        self.keep(keep::KeepArgs {
            index,
            own: *own,
            found,
            size: wide(size),
        }, lumps, placed)
    }
}

fn wrong(
    short: Short,
    solid: &Body,
    lumps: &[Lump],
    chain: (&[Run], usize),
    size: Size,
) -> Wrong {
    let own = wide(size);
    let word = match size {
        Size::Round(_) => "a round",
        Size::Bevel(_) => "a chamfer",
    };
    let why = match short {
        Short::Face => "a face beside the edge is too narrow",
        Short::Meet => "it runs into the next one",
        Short::Slant => "the edge ends against a face that is not square to it",
        Short::Fade => "the edge fades out into a face",
        Short::Axis => "it passes the axis",
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..HALVES {
        let middle = f64::midpoint(low, high);
        if fitted(solid, lumps, chain, scaled(size, middle)).is_ok() {
            low = middle;
        } else {
            high = middle;
        }
    }
    let grain = if low * own < 1.0 { 100.0 } else { 10.0 };
    let most = (low * own).mul_add(grain, 1e-3).floor() / grain;
    let fix = if most >= LEAST {
        format!("the largest that fits is {} mm", number(most))
    } else {
        "no size fits here: end the edge square, or name the neighbouring edges too".to_owned()
    };
    Wrong::new(
        format!("{word} of {} mm does not fit: {why}", number(own)),
        fix,
    )
}
