use std::collections::VecDeque;

use arc_kernel::solid::{Body, Box3, Leaf, Pose, Shape, V3};

use crate::ink::flat::{Ink, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::open::{Spot, matches_prefix};

const GAP_FACTOR: f64 = 0.35;
const MIN_GAP: f64 = 4.0;
const MAX_GAP: f64 = 28.0;
const COAXIAL_SHARE: f64 = 0.60;
const LINEAR_RATIO: f64 = 1.35;

fn shift_leaf(leaf: &mut Leaf, shift: &Pose) {
    leaf.pose = shift.then(&leaf.pose);
    leaf.back = leaf.pose.inverse();
    leaf.bounds = leaf.bounds.moved(shift);
    for trim in &mut leaf.trims {
        shift_leaf(trim, shift);
    }
}

fn shift_body(body: &Body, delta: V3) -> Body {
    if delta.size() < 1e-6 {
        return body.clone();
    }
    let shift = Pose::shift(delta);
    let mut out = body.clone();
    for leaf in &mut out.leaves {
        shift_leaf(leaf, &shift);
    }
    out
}

fn canonical(v: V3) -> V3 {
    let u = v.unit();
    if u.x < -1e-6 || (u.x.abs() <= 1e-6 && u.y < -1e-6) || (u.x.abs() <= 1e-6 && u.y.abs() <= 1e-6 && u.z < 0.0) {
        -u
    } else {
        u
    }
}

fn turn_axis(body: &Body) -> Option<(V3, f64)> {
    let mut total = 0.0;
    let mut clusters: Vec<(V3, f64)> = Vec::new();
    for leaf in &body.leaves {
        if leaf.cut {
            continue;
        }
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
        if *sweep < std::f64::consts::TAU * 0.5 {
            continue;
        }
        let (lo, hi) = outline.bounds();
        let len = (hi.0 - lo.0).max(0.1);
        let ax = canonical(leaf.pose.x);
        total += len;
        if let Some(slot) = clusters.iter_mut().find(|(d, _)| d.dot(ax).abs() > 0.96) {
            slot.1 += len;
        } else {
            clusters.push((ax, len));
        }
    }
    let best = clusters.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (best.1 >= total * 0.5).then_some(best)
}

fn mat_get(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn mat_set(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(slot) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *slot = val;
    }
}

fn jacobi_pca(cov: [[f64; 3]; 3]) -> ([f64; 3], [V3; 3]) {
    let mut a = cov;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..25 {
        let pairs = [(0, 1), (0, 2), (1, 2)];
        let (p, q) = pairs
            .into_iter()
            .max_by(|&(i1, j1), &(i2, j2)| {
                mat_get(&a, i1, j1).abs().total_cmp(&mat_get(&a, i2, j2).abs())
            })
            .unwrap_or((0, 1));
        let apq = mat_get(&a, p, q);
        if apq.abs() < 1e-12 {
            break;
        }
        let app = mat_get(&a, p, p);
        let aqq = mat_get(&a, q, q);
        let diff = aqq - app;
        let t = if apq.abs() < diff.abs() * 1e-18 {
            apq / diff
        } else {
            let phi = diff / (2.0 * apq);
            let root = 1.0 / (phi.abs() + phi.hypot(1.0));
            if phi < 0.0 { -root } else { root }
        };
        let c = 1.0 / t.hypot(1.0);
        let s = t * c;
        mat_set(&mut a, p, p, c * c * app - 2.0 * s * c * apq + s * s * aqq);
        mat_set(&mut a, q, q, s * s * app + 2.0 * s * c * apq + c * c * aqq);
        mat_set(&mut a, p, q, 0.0);
        mat_set(&mut a, q, p, 0.0);
        for r in 0..3 {
            if r != p && r != q {
                let arp = mat_get(&a, r, p);
                let arq = mat_get(&a, r, q);
                let new_rp = c * arp - s * arq;
                let new_rq = s * arp + c * arq;
                mat_set(&mut a, r, p, new_rp);
                mat_set(&mut a, p, r, new_rp);
                mat_set(&mut a, r, q, new_rq);
                mat_set(&mut a, q, r, new_rq);
            }
            let vrp = mat_get(&v, r, p);
            let vrq = mat_get(&v, r, q);
            mat_set(&mut v, r, p, c * vrp - s * vrq);
            mat_set(&mut v, r, q, s * vrp + c * vrq);
        }
    }
    let mut eig = [
        (a[0][0], V3::new(v[0][0], v[1][0], v[2][0]).unit()),
        (a[1][1], V3::new(v[0][1], v[1][1], v[2][1]).unit()),
        (a[2][2], V3::new(v[0][2], v[1][2], v[2][2]).unit()),
    ];
    eig.sort_by(|x, y| y.0.total_cmp(&x.0));
    (
        [eig[0].0, eig[1].0, eig[2].0],
        [canonical(eig[0].1), canonical(eig[1].1), canonical(eig[2].1)],
    )
}

fn pick_axis(items: &[(usize, &Body, Box3)]) -> V3 {
    let mut clusters: Vec<(V3, f64)> = Vec::new();
    let mut total_len = 0.0;
    for (_, body, _) in items {
        if let Some((ax, len)) = turn_axis(body) {
            total_len += len;
            if let Some(slot) = clusters.iter_mut().find(|(d, _)| d.dot(ax).abs() > 0.96) {
                slot.1 += len;
            } else {
                clusters.push((ax, len));
            }
        }
    }
    if total_len > 0.0
        && let Some((ax, len)) = clusters.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))
        && len / total_len >= COAXIAL_SHARE
    {
        return ax;
    }
    let n = f64::from(u32::try_from(items.len()).unwrap_or(1));
    let mean = items
        .iter()
        .map(|(_, _, b)| b.middle())
        .fold(V3::default(), |acc, p| acc + p)
        * (1.0 / n);
    let mut cov = [[0.0_f64; 3]; 3];
    for (_, _, b) in items {
        let d = b.middle() - mean;
        let arr = [d.x, d.y, d.z];
        for (r, &ar) in arr.iter().enumerate() {
            for (c, &ac) in arr.iter().enumerate() {
                let val = mat_get(&cov, r, c) + ar * ac / n;
                mat_set(&mut cov, r, c, val);
            }
        }
    }
    let (vals, vecs) = jacobi_pca(cov);
    if vals[0] > 1e-6 && vals[0] / vals[1].max(1e-6) > LINEAR_RATIO {
        vecs[0]
    } else if vals[1] > 1e-6 {
        vecs[2]
    } else {
        V3::Z
    }
}

fn orthogonal_pair(items: &[(usize, &Body, Box3)]) -> Option<(V3, V3)> {
    let mut clusters: Vec<(V3, f64, usize)> = Vec::new();
    let mut total = 0.0;
    for (_, body, _) in items {
        if let Some((ax, len)) = turn_axis(body) {
            total += len;
            if let Some(slot) = clusters.iter_mut().find(|(d, _, _)| d.dot(ax).abs() > 0.96) {
                slot.1 += len;
                slot.2 += 1;
            } else {
                clusters.push((ax, len, 1));
            }
        }
    }
    if total <= 0.0 || clusters.len() < 2 {
        return None;
    }
    clusters.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (a1, l1, c1) = clusters.first().copied()?;
    let (a2, l2, c2) = clusters.get(1).copied()?;
    (l1 / total >= 0.20 && l2 / total >= 0.20 && c1 >= 1 && c2 >= 1 && a1.dot(a2).abs() < 0.25)
        .then_some((a1, a2))
}

fn project_interval(b: &Box3, axis: V3) -> (f64, f64) {
    b.corners()
        .iter()
        .map(|p| p.dot(axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

fn project_perp(b: &Box3, u: V3, v: V3) -> (f64, f64, f64, f64) {
    b.corners().iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY),
        |(umin, umax, vmin, vmax), p| {
            let pu = p.dot(u);
            let pv = p.dot(v);
            (umin.min(pu), umax.max(pu), vmin.min(pv), vmax.max(pv))
        },
    )
}

fn boxes_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.1 > b.0 + 1e-3 && b.1 > a.0 + 1e-3 && a.3 > b.2 + 1e-3 && b.3 > a.2 + 1e-3
}

fn dag_shifts(items: &[(usize, &Body, Box3)], axis: V3) -> Vec<(usize, V3, V3)> {
    let n = items.len();
    if n < 2 {
        return Vec::new();
    }
    let u = axis.normal();
    let v = axis.cross(u).unit();
    let spans: Vec<(f64, f64)> = items.iter().map(|(_, _, b)| project_interval(b, axis)).collect();
    let thicks: Vec<f64> = spans.iter().map(|(lo, hi)| (hi - lo).max(0.5)).collect();
    let mids: Vec<f64> = items.iter().map(|(_, _, b)| b.middle().dot(axis)).collect();
    let rects: Vec<(f64, f64, f64, f64)> = items
        .iter()
        .map(|(_, _, b)| project_perp(b, u, v))
        .collect();
    let vols: Vec<f64> = items
        .iter()
        .map(|(_, _, b)| {
            let s = b.size();
            s.x * s.y * s.z
        })
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let ma = mids.get(a).copied().unwrap_or(0.0);
        let mb = mids.get(b).copied().unwrap_or(0.0);
        let va = vols.get(a).copied().unwrap_or(0.0);
        let vb = vols.get(b).copied().unwrap_or(0.0);
        ma.total_cmp(&mb)
            .then_with(|| vb.total_cmp(&va))
            .then_with(|| a.cmp(&b))
    });
    let mut rank = vec![0_usize; n];
    for (r, &idx) in order.iter().enumerate() {
        if let Some(slot) = rank.get_mut(idx) {
            *slot = r;
        }
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0_usize; n];
    for (i, &ri) in rects.iter().enumerate() {
        let rank_i = rank.get(i).copied().unwrap_or(0);
        for (j, &rj) in rects.iter().enumerate() {
            let rank_j = rank.get(j).copied().unwrap_or(0);
            if rank_i >= rank_j {
                continue;
            }
            if boxes_overlap(ri, rj) {
                if let Some(edges) = adj.get_mut(i) {
                    edges.push(j);
                }
                if let Some(deg) = indeg.get_mut(j) {
                    *deg += 1;
                }
            }
        }
    }
    let mut queue: VecDeque<usize> = indeg
        .iter()
        .enumerate()
        .filter_map(|(i, &d)| (d == 0).then_some(i))
        .collect();
    let mut shifts = vec![0.0_f64; n];
    while let Some(i) = queue.pop_front() {
        let si = shifts.get(i).copied().unwrap_or(0.0);
        let ti = thicks.get(i).copied().unwrap_or(0.0);
        let neighbors = adj.get(i).cloned().unwrap_or_default();
        for j in neighbors {
            let tj = thicks.get(j).copied().unwrap_or(0.0);
            let gap = (GAP_FACTOR * ti.max(tj)).clamp(MIN_GAP, MAX_GAP);
            let need = si + ti + gap;
            if let Some(sj) = shifts.get_mut(j)
                && need > *sj
            {
                *sj = need;
            }
            if let Some(deg) = indeg.get_mut(j) {
                *deg = deg.saturating_sub(1);
                if *deg == 0 {
                    queue.push_back(j);
                }
            }
        }
    }
    if shifts.iter().all(|&s| s.abs() < 1e-6) {
        for pair in order.windows(2) {
            let [prev, i] = *pair else { continue };
            let tp = thicks.get(prev).copied().unwrap_or(0.0);
            let ti = thicks.get(i).copied().unwrap_or(0.0);
            let sp = shifts.get(prev).copied().unwrap_or(0.0);
            let gap = (GAP_FACTOR * tp.max(ti)).clamp(MIN_GAP, MAX_GAP);
            if let Some(si) = shifts.get_mut(i) {
                *si = sp + tp + gap;
            }
        }
    }
    let mut sorted_s = shifts.clone();
    sorted_s.sort_by(f64::total_cmp);
    let median = sorted_s.get(n / 2).copied().unwrap_or(0.0);
    items
        .iter()
        .enumerate()
        .map(|(local, &(orig_idx, _, b))| {
            let sl = shifts.get(local).copied().unwrap_or(0.0);
            let delta = axis * (sl - median);
            (orig_idx, b.middle(), delta)
        })
        .collect()
}

pub(crate) struct Exploded {
    pub(crate) bodies: Vec<Body>,
    pub(crate) kept_indices: Vec<usize>,
    pub(crate) trails: Vec<(V3, V3)>,
}

fn select_bodies(bodies: &[Body], spot: &Spot) -> Vec<usize> {
    let has_filter = !spot.path.is_empty() || !spot.also.is_empty();
    bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| {
            if spot.excludes(&body.path) {
                return false;
            }
            if !has_filter {
                return true;
            }
            matches_prefix(&body.path, &spot.path)
                || spot.also.iter().any(|(p, _)| matches_prefix(&body.path, p))
        })
        .map(|(idx, _)| idx)
        .collect()
}

pub(crate) fn compute_for(bodies: &[Body], spot: &Spot) -> Exploded {
    let selected = select_bodies(bodies, spot);
    compute_selected(bodies, &selected, selected.len() < bodies.len())
}

#[cfg(test)]
pub(crate) fn compute(bodies: &[Body], focus: Option<&str>) -> Exploded {
    let selected: Vec<usize> = bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| match focus {
            Some(prefix) if !prefix.is_empty() => body.path.starts_with(prefix),
            _ => true,
        })
        .map(|(idx, _)| idx)
        .collect();
    compute_selected(bodies, &selected, false)
}

fn compute_selected(bodies: &[Body], selected: &[usize], isolate: bool) -> Exploded {
    let items: Vec<(usize, &Body, Box3)> = selected
        .iter()
        .filter_map(|&idx| {
            let body = bodies.get(idx)?;
            Some((idx, body, body.bounds()?))
        })
        .collect();
    if items.len() < 2 {
        let out_indices: Vec<usize> = if isolate && !selected.is_empty() {
            selected.to_vec()
        } else {
            (0..bodies.len()).collect()
        };
        let out_bodies = out_indices
            .iter()
            .filter_map(|&i| bodies.get(i).cloned())
            .collect();
        return Exploded {
            bodies: out_bodies,
            kept_indices: out_indices,
            trails: Vec::new(),
        };
    }
    let deltas = if let Some((a1, a2)) = orthogonal_pair(&items) {
        let mut g1 = Vec::new();
        let mut g2 = Vec::new();
        for item in &items {
            let on_second = turn_axis(item.1)
                .is_some_and(|(ax, _)| ax.dot(a2).abs() > ax.dot(a1).abs());
            if on_second {
                g2.push(*item);
            } else {
                g1.push(*item);
            }
        }
        let mut all = dag_shifts(&g1, a1);
        all.extend(dag_shifts(&g2, a2));
        all
    } else {
        let axis = pick_axis(&items);
        dag_shifts(&items, axis)
    };
    let mut out_bodies: Vec<Body> = bodies.to_vec();
    let mut trails = Vec::new();
    for (idx, orig_center, delta) in deltas {
        if let Some(body) = out_bodies.get_mut(idx) {
            *body = shift_body(body, delta);
            if delta.size() > 1e-3 {
                trails.push((orig_center, orig_center + delta));
            }
        }
    }
    let kept_indices: Vec<usize> = if isolate {
        selected.to_vec()
    } else {
        (0..bodies.len()).collect()
    };
    let bodies = if isolate {
        kept_indices
            .iter()
            .filter_map(|&i| out_bodies.get(i).cloned())
            .collect()
    } else {
        out_bodies
    };
    Exploded {
        bodies,
        kept_indices,
        trails,
    }
}

pub(crate) fn trail_strokes(trails: &[(V3, V3)], camera: &Camera) -> Vec<Stroke> {
    trails
        .iter()
        .filter_map(|(a, b)| {
            let p = camera.flat(*a);
            let q = camera.flat(*b);
            (p.to(q) > 0.5).then_some(Stroke {
                ink: Ink::Center,
                path: Path2::Line(p, q),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::compute;
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    fn disc(name: &str, x: f64) -> Body {
        let outline = Outline::polygon(&[(-2.0, 0.0), (2.0, 0.0), (2.0, 10.0), (-2.0, 10.0)]);
        let shape = Shape::Turn {
            outline,
            sweep: std::f64::consts::TAU,
        };
        let pose = Pose::shift(V3::new(x, 0.0, 0.0));
        let leaf = Leaf::new(name.to_owned(), shape, pose);
        Body {
            path: name.to_owned(),
            leaves: vec![leaf],
        }
    }

    fn box_at(name: &str, at: V3) -> Body {
        let outline = Outline::polygon(&[(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]);
        let shape = Shape::Extrude {
            outline,
            length: 4.0,
        };
        Body {
            path: name.to_owned(),
            leaves: vec![Leaf::new(name.to_owned(), shape, Pose::shift(at))],
        }
    }

    #[test]
    fn coaxial_parts_separate_monotonically_without_overlap() {
        let bodies = vec![disc("a.p1", 0.0), disc("a.p2", 3.0), disc("a.p3", 6.0)];
        let exploded = compute(&bodies, Some("a."));
        let xs: Vec<f64> = exploded
            .bodies
            .iter()
            .filter_map(|b| Some(b.bounds()?.middle().x))
            .collect();
        assert_eq!(xs.len(), 3);
        let [x0, x1, x2] = *xs.as_slice() else {
            return;
        };
        assert!(x0 < x1 && x1 < x2);
        assert!(x1 - x0 > 10.0);
        assert!(x2 - x1 > 10.0);
    }

    #[test]
    fn xy_bolt_circle_explodes_along_z_not_x() {
        let mut bodies = Vec::new();
        for i in 0..6 {
            let ang = f64::from(i) * std::f64::consts::TAU / 6.0;
            bodies.push(box_at(
                &format!("b.s{i}"),
                V3::new(30.0 * ang.cos(), 30.0 * ang.sin(), 0.0),
            ));
        }
        let exploded = compute(&bodies, Some("b."));
        let dz: Vec<f64> = exploded
            .bodies
            .iter()
            .filter_map(|b| Some(b.bounds()?.middle().z))
            .collect();
        let spread = dz.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - dz.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(spread > 10.0, "expected Z explosion spread, got {spread}");
    }
}
