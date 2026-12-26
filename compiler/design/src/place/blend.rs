mod cut;
mod edge;
mod elem;
mod face;
mod knot;
mod pick;

use arc_solid::{Body, FeatureKind, Leaf, Pose, Trim, V3};
use arc_syntax::Span;

use super::spot::Spot;
use super::{Placed, Placer};
use crate::eval::Found;
use crate::kind::{Bevel, bevel, blends};
use crate::library::Of;
use crate::model::{Piece, Round};
use crate::value::{Quantity, Value, Wrong};
use cut::{Short, Site, Size, Strip};
use edge::{End, Run};
use knot::knots;
use pick::{Item, WORDS, follows, grown, push, sides};

const HALVES: i32 = 24;
const LEAST: f64 = 0.05;

pub(super) struct Lump {
    child: usize,
    solid: usize,
    copy: usize,
    seat: Pose,
    leaf: Leaf,
}

struct Made {
    trims: Vec<Trim>,
    cuts: Vec<bool>,
    refills: Vec<(usize, Trim)>,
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

fn made(solid: &Body, lumps: &[Lump], runs: &[Run], size: Size) -> Result<Made, Short> {
    let kind = feature_kind(size);
    let site = Site { solid, size };
    let mut strips: Vec<Strip> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let smooth = End::BOTH.map(|end| {
            let (at, out) = run.tip(end);
            let rest = runs.iter().enumerate().filter(|(other, _)| *other != index);
            let mut rest = rest.map(|(_, other)| other);
            rest.any(|other| follows(other, at, out))
        });
        strips.push(site.strip(run, smooth)?);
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
    if strips.iter().any(|strip| !site.remains(strip)) {
        return Err(Short::Meet);
    }
    Ok(out)
}

impl Placer<'_, '_> {
    fn lumps(
        &self,
        id: usize,
        child: usize,
        pose: &Pose,
        copy: usize,
        out: &mut Vec<Lump>,
    ) -> Found<()> {
        if let Of::Solid(_) = self.engine.scope(id)?.of {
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
            for (step, own) in inner.poses.iter().enumerate() {
                self.lumps(inner.id, child, &pose.then(own), copy * 1000 + step, out)?;
            }
        }
        Ok(())
    }

    fn under(&self, id: usize, inner: usize) -> Found<bool> {
        if id == inner {
            return Ok(true);
        }
        let mut home = self.engine.scope(inner)?.home;
        while let Some(at) = home {
            if at == id {
                return Ok(true);
            }
            home = self.engine.scope(at)?.home;
        }
        Ok(false)
    }

    pub(super) fn blended(
        &self,
        id: usize,
        placed: &mut Placed,
        things: &super::Things,
    ) -> Found<()> {
        let mut asked = Vec::new();
        for (index, (_, child)) in things.rows.iter().enumerate() {
            if matches!(self.engine.scope(*child)?.of, Of::Solid(kind) if blends(kind.name)) {
                asked.push(index);
            }
        }
        if asked.is_empty() {
            return Ok(());
        }
        let mut lumps = Vec::new();
        for (index, child) in placed.children.iter().enumerate() {
            let melts = matches!(self.engine.scope(child.id)?.of, Of::Solid(_))
                || self.cuts(child.id)? == Some(true);
            if !melts {
                continue;
            }
            for (copy, pose) in child.poses.iter().enumerate() {
                self.lumps(child.id, index, pose, copy, &mut lumps)?;
            }
            for round in &child.rounds {
                for piece in &round.pieces {
                    let leaf = Leaf::new(String::new(), piece.shape.clone(), piece.pose)
                        .with_kind(round.kind);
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

    fn blend(
        &self,
        id: usize,
        (index, things): (usize, &super::Things),
        lumps: &mut Vec<Lump>,
        placed: &mut Placed,
    ) -> Found<()> {
        let Some((name, own)) = things.get(index) else {
            return Ok(());
        };
        let file = self.engine.scope(id)?.file;
        let scope = self.engine.scope(*own)?;
        let span = scope
            .given("edges")
            .map_or(scope.span, |field| field.value.span);
        let sizes = self.sizes(*own)?;
        let given = |name: &str| sizes.iter().find(|(known, _)| known == name);
        let size = if let Some((_, value)) = given("size") {
            let found = bevel(value).ok_or_else(|| {
                Wrong::new(
                    format!("`size` is not a chamfer: {value}"),
                    "write 2 mm, or [3 mm, 15 deg] for a length and its angle",
                )
            });
            Size::Bevel(self.engine.check(file, scope.span, found)?)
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
            return self.engine.fail(
                file,
                span,
                format!("`{name}` names no edge"),
                "write edges = [\"base.top wall.front\"], the two faces that meet there",
            );
        }
        for item in &items {
            let Some(text) = item.text() else {
                return self.engine.fail(
                    file,
                    span,
                    "an edge is named by text",
                    "write \"base.top wall.front\", \"boss.end\", or \"base vertical\"",
                );
            };
            let item = Item::new(text, span, &things.rows);
            let found = self.picked(id, &item, (&solid, lumps), things, span)?;
            for run in found {
                push(&mut runs, run);
            }
        }
        grown(&solid, lumps, &mut runs);
        let found = made(&solid, lumps, &runs, size)
            .map_err(|short| wrong(short, &solid, lumps, &runs, size));
        let found = self.engine.check(file, span, found)?;
        self.keep(id, (index, *own), found, lumps, placed, wide(size), span)
    }

    fn picked(
        &self,
        id: usize,
        item: &Item,
        (solid, lumps): (&Body, &[Lump]),
        things: &super::Things,
        span: Span,
    ) -> Found<Vec<Run>> {
        let file = self.engine.scope(id)?.file;
        let mut groups = Vec::new();
        for path in &item.paths {
            let spot: Spot = self.spot(id, path, things)?;
            let mut own = Vec::new();
            for lump in lumps.iter().filter(|lump| lump.child == spot.child) {
                if self.under(spot.id, lump.solid)? {
                    own.push(lump);
                }
            }
            if own.is_empty() {
                return self.engine.fail(
                    file,
                    span,
                    format!(
                        "`{}` is a part of its own, not a shape melted into this one",
                        path.text()
                    ),
                    "put the fillet or chamfer inside that part",
                );
            }
            let face = if spot.face {
                let name = path.names.last().map_or("", |name| name.text.as_str());
                self.face(spot.id, name)?
            } else {
                None
            };
            groups.push(sides(own.into_iter(), face.as_ref()));
        }
        let found = match groups.as_slice() {
            [one] => item.runs(solid, one, &sides(lumps.iter(), None)),
            [one, two] => item.runs(solid, one, two),
            _ => {
                return self.engine.fail(
                    file,
                    span,
                    format!("`{}` does not name an edge", item.text),
                    format!(
                        "name one face or shape, or the two that meet: \"base.top wall.front\"; {} narrow it",
                        WORDS.join(", ")
                    ),
                );
            }
        };
        let text = &item.text;
        match found {
            Err(()) => self.engine.fail(
                file,
                span,
                format!("`{text}` meets along a bent edge, neither straight nor a circle, which cannot be rounded or chamfered yet"),
                "name the other edges by their two faces and leave this one out, or note it on the sheet",
            ),
            Ok(found) if found.is_empty() => self.engine.fail(
                file,
                span,
                format!("there is no open edge at `{text}`"),
                "name two faces that meet, such as \"base.top wall.front\", or one face for all edges around it",
            ),
            Ok(found) => Ok(found),
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one step of `blend`")]
    fn keep(
        &self,
        id: usize,
        (index, own): (usize, usize),
        found: Made,
        lumps: &mut Vec<Lump>,
        placed: &mut Placed,
        size: f64,
        span: Span,
    ) -> Found<()> {
        let mut solids: Vec<usize> = Vec::new();
        for (at, trim) in found.refills {
            let Some(lump) = lumps.get_mut(at) else {
                continue;
            };
            lump.leaf = lump.leaf.clone().trimmed(std::slice::from_ref(&trim));
            if !solids.contains(&lump.solid) {
                solids.push(lump.solid);
            }
        }
        for solid in solids {
            let copies: Vec<&Lump> = lumps.iter().filter(|lump| lump.solid == solid).collect();
            let first = copies.first().map_or(0, |lump| lump.copy);
            let trims = |copy: usize| -> Vec<&[Leaf]> {
                let own = copies.iter().filter(|lump| lump.copy == copy);
                own.map(|lump| lump.leaf.trims.as_slice()).collect()
            };
            if !copies
                .iter()
                .all(|lump| alike(&trims(lump.copy), &trims(first)))
            {
                let name = self.engine.scope(solid)?.name.clone();
                return self.engine.fail(
                    self.engine.scope(id)?.file,
                    span,
                    format!("the copies of `{name}` do not all have this edge"),
                    "make the copy that differs a shape of its own",
                );
            }
            let refills = trims(first).into_iter();
            let refills = refills.map(|leaves| {
                let own = leaves.iter().map(|leaf| Trim {
                    shape: leaf.shape.clone(),
                    pose: leaf.pose,
                    kind: leaf.kind,
                });
                own.collect()
            });
            self.refills.borrow_mut().insert(solid, refills.collect());
        }
        let mut pieces = Vec::new();
        let mut kind = FeatureKind::Plain;
        for (trim, cut) in found.trims.into_iter().zip(found.cuts) {
            kind = trim.kind;
            let leaf = Leaf::new(String::new(), trim.shape.clone(), trim.pose).with_kind(trim.kind);
            lumps.push(Lump {
                child: index,
                solid: own,
                copy: 0,
                seat: Pose::default(),
                leaf: if cut { leaf.hole() } else { leaf },
            });
            pieces.push(Piece {
                shape: trim.shape,
                pose: trim.pose,
                cut,
                trims: Vec::new(),
            });
        }
        if let Some(child) = placed.children.get_mut(index) {
            child.rounds.push(Round { size, pieces, kind });
        }
        Ok(())
    }
}

fn alike(one: &[&[Leaf]], two: &[&[Leaf]]) -> bool {
    one.len() == two.len()
        && one.iter().zip(two).all(|(a, b)| {
            a.len() == b.len()
                && a.iter().all(|leaf| {
                    b.iter().any(|other| {
                        let (p, q) = (leaf.bounds, other.bounds);
                        (p.low - q.low).size() < 1e-3 && (p.high - q.high).size() < 1e-3
                    })
                })
        })
}

fn wrong(short: Short, solid: &Body, lumps: &[Lump], runs: &[Run], size: Size) -> Wrong {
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
        if made(solid, lumps, runs, scaled(size, middle)).is_ok() {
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
