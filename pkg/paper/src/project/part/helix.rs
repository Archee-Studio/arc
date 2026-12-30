use arc_machine::{Node, Quantity};
use arc_kernel::solid::{Body, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::detail::clipped;
pub(crate) use crate::project::view::open::matches_prefix;
pub(crate) use crate::project::view::sight::Plane;

const LOW: f64 = 0.55;
const LIMIT: f64 = 0.95;
const APART: f64 = 0.045;
const BAND_SHARE: f64 = 0.14;
const RADIUS_SHARE: f64 = 0.30;
const MAX_PAPER_GAP: f64 = 2.5;
const MAX_PAPER_PAIR: f64 = 3.0;
const ABOVE: f64 = 0.01;
const FLAT: f64 = 1e-9;
const MOST: f64 = 1.4;
const STUB_SHARE: f64 = 0.12;
const PAIR: f64 = 0.35;
const WORM_PAIR: f64 = 0.5;

fn span_len(path: &Path2) -> f64 {
    let a = path.at(0.0);
    let b = path.at(1.0);
    (b.x - a.x).hypot(b.y - a.y)
}

fn drop_stubs(parts: Vec<Path2>, full: f64) -> Vec<Path2> {
    if parts.len() <= 1 || full <= FLAT {
        return parts;
    }
    let min_keep = full * STUB_SHARE;
    let longest = parts.iter().map(span_len).fold(0.0_f64, f64::max);
    if longest < min_keep * 2.0 {
        return parts;
    }
    parts
        .into_iter()
        .filter(|part| span_len(part) >= min_keep)
        .collect()
}

pub(crate) fn drop_thin(parts: Vec<Path2>, original: &Path2) -> Vec<Path2> {
    match original {
        Path2::Line(a, b) => drop_stubs(parts, a.to(*b)),
        _ => parts,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Helix {
    path: String,
    pose: Pose,
    ends: (f64, f64),
    r: f64,
    root_r: f64,
    turn: f64,
    worm: bool,
}

fn read_one(node: &Node) -> Result<Option<Helix>, String> {
    let Some(value) = node.hint("cad", "slant") else {
        return Ok(None);
    };
    let wrong = || {
        format!(
            "`{}.cad.slant` is an angle below 80 deg on a cylinder or a tube, such as 20 deg",
            node.path
        )
    };
    let turn = value.number().and_then(Quantity::angle);
    let turn = turn.filter(|turn| turn.abs() < MOST).ok_or_else(wrong)?;
    let piece = node.pieces.first().ok_or_else(wrong)?;
    let Shape::Turn { outline, .. } = &piece.shape else {
        return Err(wrong());
    };
    let (low, high) = outline.bounds();
    if turn.abs() < FLAT {
        return Ok(None);
    }
    let mut tip_lo = f64::INFINITY;
    let mut tip_hi = f64::NEG_INFINITY;
    let mut tip_count = 0_usize;
    for vertex in &outline.vertices {
        if vertex.y >= high.1 - 1e-4 {
            tip_lo = tip_lo.min(vertex.x);
            tip_hi = tip_hi.max(vertex.x);
            tip_count += 1;
        }
    }
    let ends = if tip_count >= 2 && tip_hi - tip_lo > 1e-3 {
        (tip_lo, tip_hi)
    } else {
        (low.0, high.0)
    };
    let worm = node
        .hint("cad", "kind")
        .and_then(arc_machine::Value::text)
        .is_some_and(|k| k == "worm");
    let root_r = if low.1 > FLAT && low.1 < high.1 - FLAT {
        low.1
    } else {
        0.0
    };
    Ok(Some(Helix {
        path: node.path.clone(),
        pose: piece.pose,
        ends,
        r: high.1,
        root_r,
        turn,
        worm,
    }))
}

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Helix>, wrong: &mut Vec<String>) {
    match read_one(node) {
        Ok(Some(slant)) => out.extend(poses.iter().map(|pose| Helix {
            pose: pose.then(&slant.pose),
            ..slant.clone()
        })),
        Ok(None) => {}
        Err(message) => wrong.push(message),
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, out, wrong);
    }
}

pub(crate) fn read(root: &Node) -> (Vec<Helix>, Vec<String>) {
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    walk(root, &[Pose::default()], &mut out, &mut wrong);
    (out, wrong)
}

impl Helix {
    pub(crate) fn selected(&self, bodies: &[Body], unmasked: &[bool]) -> bool {
        selected_bodies(bodies, self)
            .into_iter()
            .zip(unmasked)
            .any(|(matched, flag)| matched && *flag)
    }
}

pub(crate) struct Sight<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) keep: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) upper: bool,
    pub(crate) scale: f64,
}

fn cylinder_plane_span(slant: &Helix, plane: Plane) -> (f64, f64) {
    let (from, to) = slant.ends;
    let (lo, hi) = (from.min(to), from.max(to));
    let p0 = slant.pose.at + slant.pose.x * lo;
    let p1 = slant.pose.at + slant.pose.x * hi;
    let d0 = plane.toward.dot(p0 - plane.at);
    let d1 = plane.toward.dot(p1 - plane.at);
    let radial = slant.r
        * plane
            .toward
            .dot(slant.pose.y)
            .hypot(plane.toward.dot(slant.pose.z));
    (d0.min(d1) - radial, d0.max(d1) + radial)
}

fn leaf_matches(leaf_path: &str, target: &str) -> bool {
    matches_prefix(leaf_path, target) || matches_prefix(target, leaf_path)
}

fn selected_bodies(bodies: &[Body], slant: &Helix) -> Vec<bool> {
    let exact = |body: &Body| {
        body.leaves.iter().any(|leaf| {
            leaf_matches(&leaf.path, &slant.path) && (leaf.pose.at - slant.pose.at).size() < 1e-3
        })
    };
    let has_exact = bodies.iter().any(exact);
    bodies
        .iter()
        .map(|body| {
            if has_exact {
                exact(body)
            } else {
                body.leaves
                    .iter()
                    .any(|leaf| leaf_matches(&leaf.path, &slant.path))
            }
        })
        .collect()
}

impl Sight<'_> {
    fn open(&self, p: V3) -> bool {
        let toward = self.camera.toward;
        let room = self
            .plane
            .map_or(f64::INFINITY, |plane| toward.dot(plane.at - p));
        !self.bodies.iter().zip(self.keep).any(|(body, keep)| {
            let until = if *keep { f64::INFINITY } else { room };
            let spans = body.spans(p, toward);
            spans.iter().any(|(a, b)| b.min(until) - a.max(0.0) > 1e-5)
        })
    }

    fn shut(&self, slant: &Helix, widest: f64) -> bool {
        let Some(plane) = self.plane else {
            return false;
        };
        let (min_d, max_d) = cylinder_plane_span(slant, plane);
        if min_d > -1e-6 {
            return true;
        }
        if max_d < 1e-6 {
            return false;
        }
        let selected = selected_bodies(self.bodies, slant);
        if self.bodies.len() <= 1 || self.keep.iter().any(|keep| *keep) {
            return selected
                .into_iter()
                .zip(self.keep)
                .any(|(matched, keep)| matched && !*keep);
        }
        if !selected.into_iter().any(|matched| matched) {
            return true;
        }
        slant.r < widest - FLAT
    }

    pub(crate) fn seen(&self, helices: &[Helix]) -> Vec<Stroke> {
        self.seen_toward(helices, None)
    }

    pub(crate) fn seen_toward(&self, helices: &[Helix], prefer: Option<P2>) -> Vec<Stroke> {
        let Camera { right, up, toward } = self.camera;
        let widest = helices.iter().map(|slant| slant.r).fold(0.0, f64::max);
        let mut out = Vec::new();
        for slant in helices {
            let level = slant.pose.x.dot(toward).abs() < FLAT;
            if !level || self.shut(slant, widest) {
                continue;
            }
            let along = slant.pose.x;
            let side = toward.cross(along);
            let sign = if self.upper { 1.0 } else { -1.0 };
            let ups = side.dot(up);
            let lift = if ups.abs() > 0.5 { ups.signum() } else { 1.0 };
            let (from, to) = slant.ends;
            let (lo, hi) = (from.min(to), from.max(to));
            let span = hi - lo;
            if span <= 1e-3 {
                continue;
            }
            let core = slant.pose.at;
            let held = |p: P2| {
                let flat = right * p.x + up * p.y;
                let x = (flat - core).dot(along);
                let y = (flat - core).dot(side);
                let rise = slant.r.mul_add(slant.r, -(y * y));
                let deep = toward.dot(core) + rise.max(0.0).sqrt() + ABOVE;
                (lo..=hi).contains(&x)
                    && rise >= -1e-6
                    && self.open(flat + toward * (deep - toward.dot(flat)))
            };
            let eff_scale = if self.scale.is_finite() && self.scale > 1e-6 {
                self.scale
            } else {
                1.0
            };
            if slant.worm {
                let middle = f64::midpoint(lo, hi);
                let pitch = (span * BAND_SHARE)
                    .min(slant.r * RADIUS_SHARE)
                    .min(MAX_PAPER_PAIR / eff_scale);
                let tan_a = slant.turn.tan();
                let limit = slant.r;
                let dx = limit * tan_a;
                for step in [-WORM_PAIR, WORM_PAIR] {
                    let cx = step.mul_add(pitch, middle);
                    let (x0, x1) = (cx + dx, cx - dx);
                    let mut t0 = 0.0_f64;
                    let mut t1 = 1.0_f64;
                    if (x1 - x0).abs() > 1e-9 {
                        let ta = (lo - x0) / (x1 - x0);
                        let tb = (hi - x0) / (x1 - x0);
                        t0 = t0.max(ta.min(tb));
                        t1 = t1.min(ta.max(tb));
                    } else if !(lo..=hi).contains(&x0) {
                        continue;
                    }
                    if t1 <= t0 + 1e-6 {
                        continue;
                    }
                    let y0 = (2.0 * limit).mul_add(t0, -limit);
                    let y1 = (2.0 * limit).mul_add(t1, -limit);
                    let p0 = (x1 - x0).mul_add(t0, x0);
                    let p1 = (x1 - x0).mul_add(t1, x0);
                    let a = self.camera.flat(core + along * p0 + side * y0);
                    let b = self.camera.flat(core + along * p1 + side * y1);
                    let full = (b.x - a.x).hypot(b.y - a.y);
                    for path in drop_stubs(clipped(&Path2::Line(a, b), &held), full) {
                        out.push(Stroke {
                            ink: Ink::Thin,
                            path,
                        });
                    }
                }
                if slant.root_r > FLAT && slant.root_r < slant.r - FLAT {
                    let root_y = lift * slant.root_r;
                    let a = self.camera.flat(core + along * lo + side * root_y);
                    let b = self.camera.flat(core + along * hi + side * root_y);
                    let full = (b.x - a.x).hypot(b.y - a.y);
                    for path in drop_stubs(clipped(&Path2::Line(a, b), &held), full) {
                        out.push(Stroke {
                            ink: Ink::Hidden,
                            path,
                        });
                    }
                }
                continue;
            }
            let middle = f64::midpoint(lo, hi);
            let core_mid = slant.pose.at + along * middle;
            let side_2d = self.camera.flat(side);
            let side_len = side_2d.x.hypot(side_2d.y);
            let picked = prefer.and_then(|target| {
                if side_len <= 1e-6 {
                    return None;
                }
                let center = self.camera.flat(core_mid);
                let off = P2::new(target.x - center.x, target.y - center.y);
                let proj = off.x.mul_add(side_2d.x, off.y * side_2d.y) / side_len;
                (proj.abs() > 1e-3).then_some(proj)
            });
            let dir = picked.map_or(sign * lift, f64::signum);
            let apart = if slant.r <= FLAT {
                APART
            } else {
                APART
                    .min(span * BAND_SHARE / slant.r)
                    .min(MAX_PAPER_GAP / (eff_scale * slant.r))
            };
            let reach = if slant.r <= FLAT {
                0.0
            } else {
                0.5 * span * slant.turn.tan().abs() / slant.r
            };
            let room = (LIMIT - reach - PAIR * apart).max(0.0);
            let low = LOW.min(room);
            let base = picked.map_or(low, |proj| {
                if slant.r <= FLAT {
                    LOW
                } else {
                    (proj.abs() / slant.r).clamp(low, room)
                }
            });
            for step in [-PAIR, PAIR] {
                let frac = (sign * step).mul_add(apart, base).clamp(-LIMIT, LIMIT);
                let height = dir * slant.r * frac;
                let spot = |x: f64| {
                    let y = (x - middle).mul_add(-slant.turn.tan(), height);
                    slant.pose.at + along * x + side * y
                };
                let (a, b) = (self.camera.flat(spot(from)), self.camera.flat(spot(to)));
                let full = (b.x - a.x).hypot(b.y - a.y);
                let parts = drop_stubs(clipped(&Path2::Line(a, b), &held), full).into_iter();
                out.extend(parts.map(|path| Stroke {
                    ink: Ink::Thin,
                    path,
                }));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helix_lines_stay_inside_outer_edge_from_end_to_end() {
        let helix = Helix {
            path: "wheel".to_owned(),
            pose: Pose::default(),
            ends: (1.5, 66.0),
            r: 73.0,
            root_r: 67.0,
            turn: 17.25_f64.to_radians(),
            worm: false,
        };
        let sight = Sight {
            bodies: &[],
            keep: &[],
            camera: Camera {
                right: V3::X,
                up: V3::Y,
                toward: V3::Z,
            },
            plane: None,
            upper: true,
            scale: 0.6667,
        };
        let strokes = sight.seen_toward(&[helix], Some(P2::new(33.75, 70.0)));
        assert_eq!(strokes.len(), 2);
        for stroke in strokes {
            let (a, b) = (stroke.path.at(0.0), stroke.path.at(1.0));
            assert!((a.x - 1.5).abs() < 1e-4 && (b.x - 66.0).abs() < 1e-4);
            assert!(a.y.abs() < 73.0 && b.y.abs() < 73.0);
        }
    }
}
