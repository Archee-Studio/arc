mod bar;
mod outline;

use std::f64::consts::TAU;

use arc_kernel::solid::{FeatureKind, Outline, Pose, Shape, Trim, V3, Vertex, compact_kinds};

use super::bevel::Bevel;
use super::corner::cornered;
use super::draft::{drafted, tilted, walled};
use super::tilt::rounded;
use super::trim::{self, trims};
use super::{Kind, Raw};
use crate::value::{Value, Wrong};
use bar::bar;
use outline::{coordinates, corners_tagged, spun};

pub(crate) use outline::corners;
pub use outline::{line, spot};
pub(super) use outline::{area, points, rounded_tagged};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes<'a> {
    pub fields: &'a [(String, Value)],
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
pub(super) enum Ease {
    Round(f64),
    Cut(Bevel),
}

impl Ease {
    pub(super) fn size(self) -> f64 {
        match self {
            Self::Round(radius) => radius,
            Self::Cut(cut) => cut.along,
        }
    }

    pub(super) fn reach(self, turn: f64) -> (f64, f64) {
        match self {
            Self::Round(radius) => {
                let reach = radius / (turn.abs() / 2.0).tan();
                (reach, reach)
            }
            Self::Cut(cut) => (cut.along, cut.reach(turn)),
        }
    }
}

pub(super) fn tidy_tagged(vertices: Vec<(Vertex, FeatureKind)>) -> (Outline, Vec<FeatureKind>) {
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

pub(super) const fn flat(x: f64, y: f64) -> Vertex {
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
    let [(start_end, start_round), (last_end, last_round)] = ends;
    let mut cuts = Vec::new();
    for ((size, round), last) in [((start_end, start_round), false), ((last_end, last_round), true)]
    {
        if size.along > 0.0 {
            let tilt = tilted(sizes, &outline, length, last)?.filter(|_| round);
            if let Some((walls, end)) = tilt {
                cuts.extend(rounded(&walls, end, size.along)?);
                continue;
            }
            let wall = walled(sizes, length, last);
            cuts.extend(trims(&outline, length, trim::Trim { size, round, last, wall })?);
        }
    }
    lean.extend(cuts.into_iter().map(|raw| Trim {
        shape: raw.shape,
        pose: raw.pose,
        kind: raw.kind,
    }));
    if start_end.along + last_end.along > length + 1e-9 {
        return Err(Wrong::new(
            "the chamfers or rounds are larger than the shape",
            "make them smaller",
        ));
    }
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
        .map(|item| match coordinates(item)?.as_slice() {
            &[x, y, z] => Ok(V3::new(x, y, z)),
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
        (stops.last()?, stops.get(stops.len().checked_sub(2)?)?)
    } else {
        (stops.first()?, stops.get(1)?)
    };
    let normal = (*at - *inner).unit();
    Some(Pose::new(*at, normal, normal.normal()))
}

fn sweep_profile_shape(sizes: &Sizes<'_>, stops: &[V3], bend: f64) -> Result<Vec<Raw>, Wrong> {
    let outline = corners_tagged(sizes.list("outline"))?.0;
    let mut holes = Vec::new();
    for item in sizes.list("holes") {
        let Value::List(ring) = item else {
            return Err(Wrong::new(
                "each sweep hole must be an outline",
                "write holes: [[[-5 mm, -5 mm], [5 mm, -5 mm], [5 mm, 5 mm], [-5 mm, 5 mm]]]",
            ));
        };
        holes.push(corners_tagged(ring)?.0);
    }
    let path = if bend > 1e-9 && stops.len() > 2 {
        let raw_pts: Vec<arc_kernel::geom::Vec3> = stops
            .iter()
            .map(|p| arc_kernel::geom::Vec3::new(p.x, p.y, p.z))
            .collect();
        arc_kernel::geom::sample_filleted_path(&raw_pts, bend, 12)
            .map_err(|err| Wrong::new(err.to_string(), "use a smaller bend radius"))?
            .into_iter()
            .map(|p| V3::new(p.x, p.y, p.z))
            .collect()
    } else {
        stops.to_vec()
    };
    let twist = sizes.length("twist").unwrap_or(0.0);
    let scale = sizes.length("scale").unwrap_or(1.0);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Wrong::new(
            "`scale` must be more than zero",
            "use a positive ratio such as 1",
        ));
    }
    Ok(vec![Raw {
        shape: Shape::Sweep {
            outline,
            holes,
            path,
            twist,
            scale,
        },
        pose: Pose::default(),
        hollow: false,
        trims: Vec::new(),
        kind: FeatureKind::Plain,
        edge_kinds: Vec::new(),
    }])
}

fn loft(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let raw_sections = sizes.list("sections");
    if raw_sections.len() < 2 {
        return Err(Wrong::new(
            "a loft needs two or more sections",
            "pass sections: [[[...], [...], [...]], [[...], [...], [...]]]",
        ));
    }
    let mut sections = Vec::with_capacity(raw_sections.len());
    for item in raw_sections {
        let Value::List(ring) = item else {
            return Err(Wrong::new(
                "each loft section must be a list of 3D points",
                "write each point as [x, y, z]",
            ));
        };
        let mut pts = Vec::with_capacity(ring.len());
        for pt in ring {
            match coordinates(pt)?.as_slice() {
                &[x, y, z] => pts.push(V3::new(x, y, z)),
                _ => {
                    return Err(Wrong::new(
                        "a loft section point has three lengths",
                        "write it as [0 mm, 0 mm, 0 mm]",
                    ));
                }
            }
        }
        if pts.len() < 3 {
            return Err(Wrong::new(
                "a loft section needs at least three points",
                "add more points to the section loop",
            ));
        }
        sections.push(pts);
    }
    let steps_f = sizes
        .fields
        .iter()
        .find(|(k, _)| k == "steps")
        .and_then(|(_, v)| v.number())
        .map_or(1.0, |q| q.base)
        .round()
        .max(1.0);
    let steps = format!("{steps_f:.0}").parse::<usize>().unwrap_or(1).max(1);
    let smooth = sizes
        .fields
        .iter()
        .find(|(k, _)| k == "smooth")
        .and_then(|(_, v)| v.flag())
        .unwrap_or(false);
    Ok(vec![Raw {
        shape: Shape::Loft {
            sections,
            steps,
            smooth,
        },
        pose: Pose::default(),
        hollow: false,
        trims: Vec::new(),
        kind: FeatureKind::Plain,
        edge_kinds: Vec::new(),
    }])
}

fn sweep(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let stops = stops(sizes)?;
    let bend = sizes.length("bend").unwrap_or(0.0);
    if !sizes.list("outline").is_empty() {
        return sweep_profile_shape(sizes, &stops, bend);
    }
    let d = sizes.length("d").unwrap_or(0.0);
    let bore = sizes.length("bore").unwrap_or(0.0);
    if d <= 0.0 {
        return Err(Wrong::new(
            "a sweep needs either `d` or `outline`",
            "pass a positive diameter `d` or a closed 2D `outline`",
        ));
    }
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

pub(crate) fn build_shape(kind: &Kind, sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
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
        "loft" => loft(sizes)?,
        kind if super::blends(kind) => Vec::new(),
        _ => sweep(sizes)?,
    })
}
