mod bar;

use std::f64::consts::TAU;

use arc_solid::{Edge, FeatureKind, Outline, Pose, Shape, V3, Vertex, compact_kinds};

use super::bevel::{self, Bevel};
use super::corner::cornered;
use super::draft::drafted;
use super::trail::{normalize_tagged, sound_tagged, trail};
use super::trim::{Trim, trims};
use super::{Kind, Path, Raw};
use crate::value::{Value, Wrong};
use bar::bar;

pub(crate) struct Sizes<'a> {
    pub(crate) fields: &'a [(String, Value)],
}

impl Sizes<'_> {
    pub(crate) fn length(&self, name: &str) -> Option<f64> {
        let value = self.fields.iter().find(|(known, _)| known == name)?;
        value.1.number().map(|quantity| quantity.base)
    }

    pub(super) fn cut(&self) -> bool {
        let cut = self.fields.iter().find(|(name, _)| name == "cut");
        cut.and_then(|(_, value)| value.flag()) == Some(true)
    }

    pub(crate) fn list(&self, name: &str) -> &[Value] {
        match self.fields.iter().find(|(known, _)| known == name) {
            Some((_, Value::List(items))) => items,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub(crate) x: f64,
    pub(crate) y: f64,
    ease: Ease,
}

fn coordinates(item: &Value) -> Result<Vec<f64>, Wrong> {
    let wrong = || {
        Wrong::new(
            "a corner must be a list of lengths",
            "write it as [10 mm, 20 mm]",
        )
    };
    let Value::List(items) = item else {
        return Err(wrong());
    };
    items
        .iter()
        .map(|item| {
            item.number()
                .filter(|q| q.dims == [6, 0, 0, 0, 0] || (q.base.abs() < 1e-12 && q.dims == [0; 5]))
                .map(|quantity| quantity.base)
                .ok_or_else(wrong)
        })
        .collect()
}

pub(crate) fn points(items: &[Value]) -> Result<Vec<Corner>, Wrong> {
    if !items.iter().all(spot) {
        return Err(Wrong::new(
            "an outline with a round item is a trail, not a list of corners",
            "",
        ));
    }
    let found = items
        .iter()
        .map(
            |item| match *coordinates(item.field("at").unwrap_or(item))?.as_slice() {
                [x, y] => {
                    let cut = item.field("chamfer");
                    let cut = cut.map_or(Ok(Bevel::NONE), |cut| bevel::read("chamfer", cut))?;
                    let ease = Ease::Cut(cut);
                    Ok(Corner { x, y, ease })
                }
                [x, y, radius] if !matches!(item, Value::Record(_)) => {
                    let ease = Ease::Round(radius);
                    Ok(Corner { x, y, ease })
                }
                _ => Err(Wrong::new(
                    "an outline corner has two lengths and an optional radius",
                    "write it as [10 mm, 20 mm] or [10 mm, 20 mm, 3 mm]",
                )),
            },
        )
        .collect::<Result<Vec<_>, _>>()?;
    if found.len() < 3 {
        return Err(Wrong::new("an outline needs three corners or more", ""));
    }
    Ok(found)
}

pub(crate) fn area(points: &[Corner]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x.mul_add(b.y, -(b.x * a.y)))
        .sum::<f64>()
        / 2.0
}

fn tidy_tagged(vertices: Vec<(Vertex, FeatureKind)>) -> (Outline, Vec<FeatureKind>) {
    let mut kept: Vec<(Vertex, FeatureKind)> = Vec::new();
    for item in vertices {
        match kept.last_mut() {
            Some(slot) if (slot.0.x - item.0.x).hypot(slot.0.y - item.0.y) < 1e-9 => *slot = item,
            _ => kept.push(item),
        }
    }
    if let (Some((first, _)), Some((last, _))) = (kept.first().copied(), kept.last().copied())
        && kept.len() > 1
        && (first.x - last.x).hypot(first.y - last.y) < 1e-9
    {
        kept.pop();
    }
    let (vertices, kinds): (Vec<Vertex>, Vec<FeatureKind>) = kept.into_iter().unzip();
    (Outline { vertices }, compact_kinds(kinds))
}

pub fn spot(item: &Value) -> bool {
    let Value::Record(fields) = item else {
        return matches!(item, Value::List(_));
    };
    let plain = |(name, _): &(String, Value)| matches!(name.as_str(), "at" | "chamfer" | "name");
    item.field("at").is_some()
        && (item.field("chamfer").is_some() || item.field("name").is_some())
        && fields.iter().all(plain)
}

fn spun(items: &[Value]) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    if !items.iter().all(spot) {
        return corners_tagged(items);
    }
    let points = points(items)?;
    let before = points.iter().cycle().skip(points.len() - 1);
    let turned = points.iter().zip(before).map(|(corner, before)| {
        let steep = (corner.x - before.x).abs() < (corner.y - before.y).abs();
        let (vertex, ease) = sharp(corner);
        match ease {
            Ease::Cut(cut) if steep => (vertex, Ease::Cut(cut.turned())),
            _ => (vertex, ease),
        }
    });
    rounded_tagged(&turned.collect::<Vec<_>>())
}

pub(crate) fn corners(items: &[Value]) -> Result<Outline, Wrong> {
    corners_tagged(items).map(|(outline, _)| outline)
}

fn corners_tagged(items: &[Value]) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    if items.iter().all(spot) {
        let points = points(items)?;
        let (mut outline, mut kinds) =
            rounded_tagged(&points.iter().map(sharp).collect::<Vec<_>>())?;
        normalize_tagged(&mut outline, &mut kinds);
        return Ok((outline, compact_kinds(kinds)));
    }
    let (mut outline, mut kinds) = rounded_tagged(&trail(items, Path::Closed)?)?;
    sound_tagged(&mut outline, &mut kinds)?;
    Ok((outline, compact_kinds(kinds)))
}

pub(crate) fn line(items: &[Value], path: Path) -> Result<Vec<Edge>, Wrong> {
    let open = path == Path::Open;
    let (outline, kinds) = if open {
        rounded_tagged(&trail(items, path)?)?
    } else {
        corners_tagged(items)?
    };
    let count = outline.vertices.len();
    Ok(outline
        .edges_with_kinds(&kinds)
        .take(if open { count.saturating_sub(1) } else { count })
        .collect())
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Ease {
    Round(f64),
    Cut(Bevel),
}

impl Ease {
    fn size(self) -> f64 {
        match self {
            Self::Round(radius) => radius,
            Self::Cut(cut) => cut.along,
        }
    }

    fn reach(self, turn: f64) -> (f64, f64) {
        match self {
            Self::Round(radius) => {
                let reach = radius / (turn.abs() / 2.0).tan();
                (reach, reach)
            }
            Self::Cut(cut) => (cut.along, cut.reach(turn)),
        }
    }
}

const fn sharp(corner: &Corner) -> (Vertex, Ease) {
    let Corner { x, y, ease } = *corner;
    (Vertex { x, y, bulge: 0.0 }, ease)
}

pub(super) fn rounded_tagged(
    points: &[(Vertex, Ease)],
) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    let count = points.len();
    let mut vertices = Vec::new();
    let mut used = vec![0.0_f64; count];
    for (index, (corner, ease)) in points.iter().enumerate() {
        let (Some((before, _)), Some((after, _))) = (
            points.get((index + count - 1) % count),
            points.get((index + 1) % count),
        ) else {
            continue;
        };
        if ease.size() < 0.0 {
            return Err(Wrong::new(
                format!(
                    "the radius or chamfer at corner {} cannot be negative",
                    index + 1
                ),
                "use a zero or positive value",
            ));
        }
        if ease.size() == 0.0 {
            vertices.push((*corner, FeatureKind::Plain));
            continue;
        }
        if before.bulge.abs() + corner.bulge.abs() > 0.0 {
            return Err(Wrong::new(
                format!(
                    "corner {} does not stand between two straight lines",
                    index + 1
                ),
                "leave its radius or chamfer out, or use a line with `fillet` or `round`",
            ));
        }
        let (ax, ay) = (before.x - corner.x, before.y - corner.y);
        let (bx, by) = (after.x - corner.x, after.y - corner.y);
        let (a, b) = (ax.hypot(ay), bx.hypot(by));
        let turn = ax.mul_add(by, -(ay * bx)).atan2(ax.mul_add(bx, ay * by));
        let (back, ahead) = ease.reach(turn);
        let fits = back > 0.0 && ahead > 0.0;
        for (slot, size, reach) in [((index + count - 1) % count, a, back), (index, b, ahead)] {
            if let Some(used) = used.get_mut(slot) {
                *used += reach;
                if !fits || *used > size + 1e-6 {
                    return Err(Wrong::new(
                        format!("the radius or chamfer at corner {} does not fit", index + 1),
                        "use a smaller one or a longer side",
                    ));
                }
            }
        }
        let (bulge, kind) = match ease {
            Ease::Round(_) => (
                (std::f64::consts::PI - turn.abs()) / 4.0,
                FeatureKind::Round,
            ),
            Ease::Cut(_) => (0.0, FeatureKind::Chamfer),
        };
        vertices.push((
            Vertex {
                x: (ax / a).mul_add(back, corner.x),
                y: (ay / a).mul_add(back, corner.y),
                bulge: -turn.signum() * bulge.tan(),
            },
            kind,
        ));
        vertices.push((
            Vertex {
                x: (bx / b).mul_add(ahead, corner.x),
                y: (by / b).mul_add(ahead, corner.y),
                bulge: 0.0,
            },
            FeatureKind::Plain,
        ));
    }
    Ok(tidy_tagged(vertices))
}

fn turned(outline: Outline, sweep: f64, edge_kinds: Vec<FeatureKind>) -> Vec<Raw> {
    vec![Raw {
        shape: Shape::Turn {
            outline,
            sweep: if sweep > TAU - 1e-9 { TAU } else { sweep },
        },
        pose: Pose::default(),
        hollow: false,
        trims: Vec::new(),
        kind: FeatureKind::Plain,
        edge_kinds,
    }]
}

pub(super) fn flat(x: f64, y: f64) -> Vertex {
    Vertex { x, y, bulge: 0.0 }
}

pub(super) fn ends(sizes: &Sizes<'_>) -> Result<[(Bevel, bool); 2], Wrong> {
    let end = |chamfer: &str, round: &str| {
        let (cut, radius) = (sizes.bevel(chamfer)?, sizes.length(round).unwrap_or(0.0));
        if cut.along > 0.0 && radius > 0.0 {
            return Err(Wrong::new(
                format!("`{chamfer}` and `{round}` ask for two shapes on one edge"),
                "keep one of them",
            ));
        }
        Ok(if radius > 0.0 {
            (Bevel::even(radius), true)
        } else {
            (cut, false)
        })
    };
    Ok([
        end("start_chamfer", "start_round")?,
        end("end_chamfer", "end_round")?,
    ])
}

pub(super) fn pushed(
    sizes: &Sizes<'_>,
    (outline, edge_kinds): (Outline, Vec<FeatureKind>),
    length: f64,
) -> Result<Vec<Raw>, Wrong> {
    let mut lean = drafted(sizes, &outline, length)?;
    let ends = ends(sizes)?;
    let mut cuts = Vec::new();
    for ((size, round), last) in ends.into_iter().zip([false, true]) {
        if size.along > 0.0 {
            cuts.extend(trims(&outline, length, Trim { size, round, last })?);
        }
    }
    if !cuts.is_empty() && sizes.cut() {
        return Err(Wrong::new(
            "a cut with flat sides cannot have rounded or chamfered ends",
            "leave them out, or cut twice",
        ));
    }
    if ends[0].0.along + ends[1].0.along > length + 1e-9 {
        return Err(Wrong::new(
            "the chamfers or rounds are larger than the shape",
            "make them smaller",
        ));
    }
    lean.extend(cuts.into_iter().map(|cut| arc_solid::Trim {
        shape: cut.shape,
        pose: cut.pose,
        kind: cut.kind,
    }));
    Ok(vec![Raw {
        shape: Shape::Extrude { outline, length },
        pose: Pose::default(),
        hollow: false,
        trims: lean,
        kind: FeatureKind::Plain,
        edge_kinds,
    }])
}

fn boxed(sizes: &Sizes<'_>) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    let size = |name: &str| sizes.length(name).unwrap_or(0.0);
    let (y, z) = (size("width") / 2.0, size("height") / 2.0);
    let (ease, turned) = match eased(sizes)? {
        Ease::Cut(cut) => (Ease::Cut(cut), Ease::Cut(cut.turned())),
        round => (round, round),
    };
    rounded_tagged(&[
        (flat(-y, -z), turned),
        (flat(y, -z), ease),
        (flat(y, z), turned),
        (flat(-y, z), ease),
    ])
}

pub(super) fn eased(sizes: &Sizes<'_>) -> Result<Ease, Wrong> {
    let (cut, radius) = (
        sizes.bevel("chamfer")?,
        sizes.length("round").unwrap_or(0.0),
    );
    if cut.along > 0.0 && radius > 0.0 {
        return Err(Wrong::new(
            "`chamfer` and `round` ask for two shapes on one edge",
            "keep one of them",
        ));
    }
    Ok(if cut.along > 0.0 {
        Ease::Cut(cut)
    } else {
        Ease::Round(radius)
    })
}

fn stops(sizes: &Sizes<'_>) -> Result<Vec<V3>, Wrong> {
    let found = sizes
        .list("path")
        .iter()
        .map(|item| match *coordinates(item)?.as_slice() {
            [x, y, z] => Ok(V3::new(x, y, z)),
            _ => Err(Wrong::new(
                "a path corner has three lengths",
                "write it as [0 mm, 0 mm, 0 mm]",
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if found.len() < 2 {
        return Err(Wrong::new("a path needs two corners or more", ""));
    }
    Ok(found)
}

pub(super) fn sweep_end(sizes: &Sizes<'_>, name: &str) -> Option<Pose> {
    let stops = stops(sizes).ok()?;
    let (at, inner) = if name == "end" {
        (stops.last()?, stops.get(stops.len() - 2)?)
    } else {
        (stops.first()?, stops.get(1)?)
    };
    let normal = (*at - *inner).unit();
    Some(Pose::new(*at, normal, normal.normal()))
}

fn sweep(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let stops = stops(sizes)?;
    let d = sizes.length("d").unwrap_or(0.0);
    let bore = sizes.length("bore").unwrap_or(0.0);
    let bend = sizes.length("bend").unwrap_or(0.0);
    if stops.len() > 2 && bend <= d / 2.0 {
        return Err(Wrong::new(
            "the path turns, so it needs a bend radius above half the diameter",
            format!("add bend = {d} mm"),
        ));
    }
    let mut rounds = vec![(d / 2.0, false)];
    if bore > 0.0 {
        rounds.push((bore / 2.0, true));
    }
    let mut out = Vec::new();
    let mut from = stops.first().copied().unwrap_or_default();
    for (index, pair) in stops.windows(2).enumerate() {
        let [a, b] = *pair else { continue };
        let way = (b - a).unit();
        let after = stops.get(index + 2).map(|c| (*c - b).unit());
        let angle = after.map_or(0.0, |next| way.cross(next).size().atan2(way.dot(next)));
        let reach = bend * (angle / 2.0).tan();
        let to = b - way * reach;
        let length = (to - from).dot(way);
        if length < -1e-9 {
            return Err(Wrong::new(
                format!("the bend at corner {} does not fit", index + 2),
                "use a smaller bend or a longer straight",
            ));
        }
        for &(radius, hollow) in &rounds {
            if length > 1e-9 {
                out.push(Raw {
                    shape: Shape::Turn {
                        outline: Outline::polygon(&[
                            (0.0, 0.0),
                            (0.0, radius),
                            (length, radius),
                            (length, 0.0),
                        ]),
                        sweep: TAU,
                    },
                    pose: Pose::new(from, way, way.normal()),
                    hollow,
                    trims: Vec::new(),
                    kind: FeatureKind::Plain,
                    edge_kinds: Vec::new(),
                });
            }
            if let Some(next) = after.filter(|_| angle > 1e-9) {
                let axis = way.cross(next).unit();
                let out_way = way.cross(axis);
                out.push(Raw {
                    shape: Shape::Turn {
                        outline: Outline::circle(0.0, bend, radius),
                        sweep: angle,
                    },
                    pose: Pose::new(to - out_way * bend, axis, out_way),
                    hollow,
                    trims: Vec::new(),
                    kind: FeatureKind::Plain,
                    edge_kinds: Vec::new(),
                });
            }
        }
        from = after.map_or(b, |next| b + next * reach);
    }
    Ok(out)
}

pub(crate) fn build(kind: &Kind, sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    for slot in kind.slots.iter().filter(|slot| slot.kind == "length") {
        let size = sizes.length(slot.name);
        let floor = if slot.need && slot.name != "d_end" {
            1e-9
        } else {
            0.0
        };
        if size.is_some_and(|size| size < floor) {
            return Err(Wrong::new(
                format!("`{}` must be more than zero", slot.name),
                "check the value or the sizes it is worked out from",
            ));
        }
    }
    let length = sizes.length("length").unwrap_or(0.0);
    let size = |name: &str| sizes.length(name).unwrap_or(0.0);
    Ok(match kind.name {
        "cylinder" => {
            let (outline, edge_kinds) = bar(sizes, 0.0)?;
            turned(outline, TAU, edge_kinds)
        }
        "tube" => {
            if size("bore") >= size("d") {
                return Err(Wrong::new(
                    "the bore is not smaller than the outside",
                    "check `bore` and `d`",
                ));
            }
            let (outline, edge_kinds) = bar(sizes, size("bore") / 2.0)?;
            turned(outline, TAU, edge_kinds)
        }
        "cone" => turned(
            Outline::polygon(&[
                (0.0, 0.0),
                (0.0, size("d") / 2.0),
                (length, size("d_end") / 2.0),
                (length, 0.0),
            ]),
            TAU,
            Vec::new(),
        ),
        "block" if !sizes.list("corners").is_empty() => cornered(sizes)?,
        "block" => pushed(sizes, boxed(sizes)?, length)?,
        "extrude" => pushed(sizes, corners_tagged(sizes.list("outline"))?, length)?,
        "revolve" => {
            let (outline, edge_kinds) = spun(sizes.list("outline"))?;
            if outline.bounds().0.1 < -1e-9 {
                return Err(Wrong::new(
                    "the outline crosses the axis",
                    "keep every second number at zero or above",
                ));
            }
            let sweep = sizes.length("sweep").unwrap_or(TAU);
            if !sweep.is_finite() || sweep <= 0.0 || sweep > TAU + 1e-9 {
                return Err(Wrong::new(
                    "`sweep` must be above 0 deg and at most 360 deg",
                    "write an angle such as 180 deg",
                ));
            }
            turned(outline, sweep, edge_kinds)
        }
        kind if super::blends(kind) => Vec::new(),
        "sheet" => super::sheet::build_sheet(sizes)?,
        "loft" => super::loft::build_loft(sizes)?,
        "shell" => super::loft::build_shell(sizes)?,
        "route" => super::route::build_route(sizes)?,
        _ => sweep(sizes)?,
    })
}

#[cfg(test)]
#[path = "build.test.rs"]
mod tests;
