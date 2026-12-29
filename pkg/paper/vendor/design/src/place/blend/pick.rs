use arc_solid::{Body, Pose, V3, seams};
use arc_syntax::{Name, Path, Span};

use super::Lump;
use super::edge::{End, Met, Run, Track, meet};
use super::face::{Skin, skins};

const LEVEL: f64 = 1e-6;
const BEND: f64 = 0.05;

pub(super) struct Item {
    pub(super) text: String,
    pub(super) paths: Vec<Path>,
    upright: Option<bool>,
    hollow: Option<bool>,
}

pub(super) const WORDS: [&str; 4] = ["vertical", "level", "outer", "inner"];

pub(super) struct Side<'l> {
    pub(super) skin: Skin,
    pub(super) lump: &'l Lump,
}

impl Item {
    pub(super) fn new(text: &str, span: Span, things: &[(String, usize)]) -> Self {
        let mut out = Self {
            text: text.to_owned(),
            paths: Vec::new(),
            upright: None,
            hollow: None,
        };
        for word in text.split([' ', ',']).filter(|word| !word.is_empty()) {
            let thing = things.iter().any(|(name, _)| name == word);
            match word {
                "vertical" if !thing => out.upright = Some(true),
                "level" if !thing => out.upright = Some(false),
                "outer" if !thing => out.hollow = Some(false),
                "inner" if !thing => out.hollow = Some(true),
                _ => out.paths.push(Path {
                    names: word
                        .split('.')
                        .map(|text| Name {
                            text: text.to_owned(),
                            span,
                        })
                        .collect(),
                    span,
                }),
            }
        }
        out
    }

    fn wants(&self, run: &Run) -> bool {
        let lift = match run.edge.track {
            Track::Line { way, .. } => way.z.abs(),
            Track::Ring { axis, .. } => 1.0 - axis.z.abs(),
        };
        let upright = match self.upright {
            Some(true) => matches!(run.edge.track, Track::Line { .. }) && lift > 1.0 - LEVEL,
            Some(false) => lift < LEVEL,
            None => true,
        };
        upright && self.hollow.is_none_or(|hollow| hollow == run.corner.hollow)
    }

    pub(super) fn runs(
        &self,
        solid: &Body,
        one: &[Side<'_>],
        two: &[Side<'_>],
    ) -> Result<Vec<Run>, ()> {
        let mut out: Vec<Run> = Vec::new();
        for a in one {
            for b in two {
                if !a.lump.leaf.bounds.meets(&b.lump.leaf.bounds, 1e-6) {
                    continue;
                }
                match meet(&a.skin, &b.skin) {
                    Met::Curved if self.curved(solid, a, b) => return Err(()),
                    Met::Curved => {}
                    Met::Edges(edges) => {
                        let pair = (&a.lump.leaf, &b.lump.leaf);
                        for edge in edges {
                            for run in edge.runs(solid, pair) {
                                if self.wants(&run) {
                                    push(&mut out, run);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    fn curved(&self, solid: &Body, a: &Side<'_>, b: &Side<'_>) -> bool {
        if self.upright.is_some() {
            return false;
        }
        let found = if std::ptr::eq(a.lump, b.lump) {
            a.lump.leaf.edges()
        } else {
            seams(&a.lump.leaf, &b.lump.leaf)
        };
        found
            .iter()
            .filter(|curve| curve.length() > 0.05)
            .any(|curve| {
                [0.23, 0.5, 0.71].into_iter().any(|t| {
                    let (p, way) = (curve.at(t), curve.tangent(t));
                    let on = a.skin.off(p) < 1e-3 && b.skin.off(p) < 1e-3;
                    on && self.sharp(solid, p, way)
                })
            })
    }

    fn sharp(&self, solid: &Body, p: V3, way: V3) -> bool {
        let side = way.normal();
        let up = way.cross(side);
        let held = (0..36).filter(|step| {
            let (sin, cos) = (f64::from(*step) + 0.4)
                .to_radians()
                .mul_add(10.0, 0.0)
                .sin_cos();
            solid.contains(p + side * (0.02 * cos) + up * (0.02 * sin))
        });
        let share = f64::from(u32::try_from(held.count()).unwrap_or(0)) / 36.0;
        let edge = share > 0.0 && share < 1.0 && (share - 0.5).abs() > BEND;
        edge && self.hollow.is_none_or(|hollow| hollow == (share > 0.5))
    }
}

pub(super) fn push(out: &mut Vec<Run>, run: Run) {
    if !out.iter().any(|known| known.same(&run)) {
        out.push(run);
    }
}

pub(super) fn sides<'l>(
    lumps: impl Iterator<Item = &'l Lump>,
    face: Option<&Pose>,
) -> Vec<Side<'l>> {
    let mut out = Vec::new();
    for lump in lumps {
        let named = face.map(|face| lump.seat.then(face));
        for skin in skins(&lump.leaf) {
            if named.as_ref().is_none_or(|face| skin.lies(face)) {
                out.push(Side { skin, lump });
            }
        }
    }
    out
}

pub(super) fn grown(solid: &Body, lumps: &[Lump], runs: &mut Vec<Run>) {
    let mut index = 0;
    while let Some(run) = runs.get(index).copied() {
        index += 1;
        if run.full {
            continue;
        }
        for end in End::BOTH {
            let (at, out) = run.tip(end);
            let near = lumps.iter().filter(|lump| lump.leaf.bounds.holds(at, 1e-3));
            let mut near = sides(near, None);
            near.retain(|side| side.skin.off(at) < 1e-3);
            for (step, a) in near.iter().enumerate() {
                for b in near.iter().skip(step) {
                    let Met::Edges(edges) = meet(&a.skin, &b.skin) else {
                        continue;
                    };
                    let pair = (&a.lump.leaf, &b.lump.leaf);
                    for edge in edges {
                        for next in edge.runs(solid, pair) {
                            if next.corner.hollow == run.corner.hollow && follows(&next, at, out) {
                                push(runs, next);
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn follows(next: &Run, at: V3, out: V3) -> bool {
    !next.full
        && End::BOTH.into_iter().any(|end| {
            let (tip, way) = next.tip(end);
            (tip - at).size() < 1e-2 && way.dot(out) < -(1.0 - 1e-4)
        })
}
