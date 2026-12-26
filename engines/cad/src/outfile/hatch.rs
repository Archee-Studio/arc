use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, Hatch as Fill, HatchPattern, HatchPatternLine, HatchPatternType,
    PolylineEdge,
};
use acadrust::{EntityType, Handle, Vector2};

use super::{Made, Writer, react};
use crate::flat::{Box2, Ink, P2, Path2, bows, sampled};
use crate::paper::Hatch;

const SAME: f64 = 1e-9;
const ROWS: u8 = 7;
const CHORDS: u8 = 12;

fn point_in_ring(p: P2, ring: &[P2]) -> bool {
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) {
            let x = (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn is_nested(index: usize, rings: &[Vec<P2>]) -> bool {
    let Some(own) = rings.get(index) else {
        return false;
    };
    let Some(probe) = own.first().copied() else {
        return false;
    };
    rings
        .iter()
        .enumerate()
        .any(|(other, ring)| other != index && point_in_ring(probe, ring))
}

fn chords(ring: &[(P2, f64)]) -> Vec<(P2, P2)> {
    let cut = |piece: Path2| {
        let count = if matches!(piece, Path2::Line(..)) {
            1
        } else {
            CHORDS
        };
        let at = move |step: u8| piece.at(f64::from(step) / f64::from(count));
        (0..count).map(move |step| (at(step), at(step + 1)))
    };
    bows(ring).flat_map(cut).collect()
}

fn crossings(chords: &[(P2, P2)], y: f64) -> Vec<f64> {
    let over = |(a, b): &(P2, P2)| {
        let cuts = (a.y > y) != (b.y > y);
        cuts.then(|| (b.x - a.x).mul_add((y - a.y) / (b.y - a.y), a.x))
    };
    let mut out: Vec<f64> = chords.iter().filter_map(over).collect();
    out.sort_by(f64::total_cmp);
    out
}

fn seeds(rings: &[Vec<(P2, f64)>]) -> Vec<P2> {
    let all: Vec<Vec<(P2, P2)>> = rings.iter().map(|ring| chords(ring)).collect();
    let within = |own: &[(P2, P2)], p: P2| {
        let left = crossings(own, p.y).into_iter().filter(|x| *x < p.x);
        left.count() % 2 == 1
    };
    let seed = |own: &Vec<(P2, P2)>| {
        let room = Box2::around(own.iter().map(|(a, _)| *a))?;
        let start = own.first()?.0;
        let around = all.iter().filter(|ring| !std::ptr::eq(*ring, own));
        if around.filter(|ring| within(ring, start)).count() % 2 == 1 {
            return None;
        }
        let rows = (0..ROWS).map(|row| {
            let share = (f64::from(row) + 0.5) / f64::from(ROWS);
            (room.high.y - room.low.y).mul_add(share, room.low.y)
        });
        let spans = rows.flat_map(|y| {
            let xs = crossings(&all.concat(), y);
            let pairs = xs.as_chunks::<2>().0.iter();
            let pairs = pairs.map(|[a, b]| (b - a, P2::new(f64::midpoint(*a, *b), y)));
            pairs.collect::<Vec<_>>()
        });
        let own_spans = spans.filter(|(_, p)| within(own, *p));
        own_spans.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, p)| p)
    };
    all.iter().filter_map(seed).collect()
}

impl Writer {
    pub(super) fn hatch(&mut self, hatch: &Hatch) -> Made<()> {
        let gap = hatch.gap * self.size;
        let origin = self.flat(hatch.origin);
        let mut fill = if hatch.gap > 0.0 {
            lined(hatch, gap, origin)
        } else {
            Fill::solid()
        };
        fill.is_associative = true;
        fill.pixel_size = 0.01 * self.size;
        let sampled_rings: Vec<Vec<P2>> = if hatch.loops.len() > 1 {
            hatch
                .loops
                .iter()
                .map(|points| {
                    let scaled: Vec<(P2, f64)> =
                        points.iter().map(|(p, b)| (self.flat(*p), *b)).collect();
                    sampled(&scaled, 16)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut held: Vec<Handle> = Vec::new();
        let mut rings: Vec<Vec<(P2, f64)>> = Vec::new();
        for (index, points) in hatch.loops.iter().enumerate() {
            let mut points: Vec<(P2, f64)> =
                points.iter().map(|(p, b)| (self.flat(*p), *b)).collect();
            if let [first, .., last] = points.as_slice()
                && first.0.to(last.0) < SAME
            {
                points.pop();
            }
            let mut edge = PolylineEdge {
                vertices: Vec::new(),
                is_closed: true,
            };
            for (p, bulge) in &points {
                edge.add_vertex(Vector2::new(p.x, p.y), *bulge);
            }
            let round: Vec<(P2, f64)> = points.iter().chain(points.first()).copied().collect();
            let mut path = if hatch.loops.len() > 1 && is_nested(index, &sampled_rings) {
                BoundaryPath::new()
            } else {
                BoundaryPath::external()
            };
            path.flags.set_derived(true);
            for piece in bows(&round) {
                let middle = || self.grid.under(piece.at(0.5)).map(|handle| vec![handle]);
                let Some(found) = self.grid.beside(&piece).or_else(middle) else {
                    fill.is_associative = false;
                    continue;
                };
                for handle in found {
                    if !path.boundary_handles.contains(&handle) {
                        path.add_boundary_handle(handle);
                    }
                }
            }
            rings.push(round);
            held.extend(&path.boundary_handles);
            path.add_edge(BoundaryEdge::Polyline(edge));
            fill.add_path(path);
        }
        for seed in seeds(&rings) {
            fill.add_seed_point(Vector2::new(seed.x, seed.y));
        }
        if !fill.is_associative {
            held.clear();
            for path in &mut fill.paths {
                path.boundary_handles.clear();
            }
        }
        let handle = self.put(EntityType::Hatch(Box::new(fill)), Ink::Hatch, None)?;
        if let Some((at, _)) = hatch.loops.first().and_then(|points| points.first()) {
            self.held.faces.push((handle, *at));
        }
        for source in held {
            react(&mut self.doc, source, handle);
        }
        Ok(())
    }
}

fn lined(hatch: &Hatch, gap: f64, origin: P2) -> Fill {
    let shift = hatch.shift(gap);
    let off = |angle: f64| Vector2::new(-gap * angle.sin(), gap * angle.cos());
    let base = |angle: f64| {
        let up = P2::new(-angle.sin(), angle.cos());
        Vector2::new(origin.x + shift * up.x, origin.y + shift * up.y)
    };
    let mut lines = vec![HatchPatternLine {
        angle: hatch.turn,
        base_point: base(hatch.turn),
        offset: off(hatch.turn),
        dash_lengths: Vec::new(),
    }];
    let name = if hatch.cross {
        let turn2 = hatch.turn + FRAC_PI_2;
        lines.push(HatchPatternLine {
            angle: turn2,
            base_point: base(turn2),
            offset: off(turn2),
            dash_lengths: Vec::new(),
        });
        "ANSI37"
    } else {
        "ANSI31"
    };
    let mut fill = Fill::with_pattern(HatchPattern {
        name: name.to_owned(),
        description: String::new(),
        lines,
    });
    fill.pattern_type = HatchPatternType::Predefined;
    fill.pattern_angle = hatch.turn - FRAC_PI_4;
    fill.pattern_scale = gap / 3.175;
    fill
}

#[cfg(test)]
#[path = "hatch.test.rs"]
mod tests;
