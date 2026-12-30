use arc_kernel::solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3, touch};

pub(crate) use crate::ink::flat::{Box2, P2, Path2};
use crate::project::view::camera::Camera;
use crate::project::view::sight::{Plane, Scene};

const EVEN: f64 = 0.2;
const BALL: f64 = 0.02;
const PROBES: u8 = 9;
const GRID: u32 = 8;
const ROOMY: f64 = 0.3;
const SKIN: f64 = 0.02;
const YIELD: f64 = 1.0;
const ROOM_LEAST: f64 = 0.05;

fn spherical(leaf: &Leaf) -> bool {
    let Shape::Turn { outline, .. } = &leaf.shape else {
        return false;
    };
    let (low, high) = outline.bounds();
    let mid_x = f64::midpoint(low.0, high.0);
    let r = (high.0 - low.0) * 0.5;
    if r <= 1e-6 || (high.1 - r).abs() > BALL * r {
        return false;
    }
    outline.edges().all(|edge| {
        edge.round().is_some_and(|round| {
            (round.center.0 - mid_x).abs() <= BALL * r
                && round.center.1.abs() <= BALL * r
                && (round.radius - r).abs() <= BALL * r
        }) || (edge.a.1.abs() <= BALL * r && edge.b.1.abs() <= BALL * r)
    })
}

fn turn_axis(body: &Body) -> Option<V3> {
    let mut solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let first = solid.next()?;
    if !matches!(first.shape, Shape::Turn { .. }) {
        return None;
    }
    let dir = first.pose.turn(V3::X);
    let mut count = 1usize;
    for leaf in solid {
        if !matches!(leaf.shape, Shape::Turn { .. }) {
            return None;
        }
        if leaf.pose.turn(V3::X).dot(dir).abs() < 1.0 - 1e-6 {
            return None;
        }
        count += 1;
    }
    if count == 1 && spherical(first) {
        return None;
    }
    Some(dir)
}

pub(crate) fn axis(body: &Body) -> Option<V3> {
    let first = body.leaves.iter().find(|leaf| !leaf.cut)?;
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let around = solid
        .map(|leaf| leaf.shape.bounds().moved(&first.back.then(&leaf.pose)))
        .reduce(|a, b| a.joined(&b))?;
    let V3 { x, y, z } = around.size();
    let even = |a: f64, b: f64, slack: f64| (a - b).abs() <= slack * a.max(b);
    if even(y, z, BALL) && even(x, y, BALL) {
        return turn_axis(body);
    }
    let way = if even(y, z, EVEN) || (x >= y && x >= z) {
        V3::X
    } else if y >= z {
        V3::Y
    } else {
        V3::Z
    };
    Some(first.pose.turn(way))
}

pub(crate) fn kept(bodies: &[Body], marked: &[bool], plane: Option<Plane>) -> Vec<bool> {
    let Some(plane) = plane else {
        return marked.to_vec();
    };
    let along = |body: &Body| axis(body).is_none_or(|way| way.dot(plane.toward).abs() < 0.7);
    let base: Vec<bool> = bodies
        .iter()
        .zip(marked)
        .map(|(body, marked)| *marked && along(body))
        .collect();
    let stays = |index: usize, body: &Body| {
        if !base.get(index).copied().unwrap_or(false) {
            return false;
        }
        let Some(bounds) = body.bounds() else {
            return true;
        };
        if !plane.clears(&bounds) {
            return true;
        }
        bodies
            .iter()
            .zip(&base)
            .enumerate()
            .any(|(other, (host, host_kept))| {
                other != index
                    && *host_kept
                    && host.bounds().is_some_and(|hb| !plane.clears(&hb))
                    && sunk(body, host)
            })
    };
    bodies
        .iter()
        .enumerate()
        .map(|(index, body)| stays(index, body))
        .collect()
}

type Matchers<'a> = (&'a dyn Fn(&Body) -> bool, &'a dyn Fn(&Leaf) -> bool);

pub(crate) fn eased(
    bodies: &[Body],
    kept: &[bool],
    (threaded, tapped): Matchers<'_>,
    gap: f64,
    plane: Plane,
) -> Option<Vec<Body>> {
    let bars: Vec<(&Leaf, f64)> = bodies
        .iter()
        .filter(|body| threaded(body))
        .flat_map(|body| body.leaves.iter().filter(|leaf| !leaf.cut))
        .filter(|leaf| matches!(leaf.shape, Shape::Turn { .. }))
        .map(|leaf| (leaf, leaf.shape.outline().bounds().1.1))
        .collect();
    let room = |leaf: &Leaf, is_tapped: bool| -> Option<f64> {
        if !plane.holds(&leaf.bounds) {
            return None;
        }
        let wide = leaf.shape.outline().bounds().1.1;
        let way = leaf.pose.x.unit();
        let inside = |(bar, r): &&(&Leaf, f64)| {
            let off = bar.pose.at - leaf.pose.at;
            let fits = if is_tapped {
                *r < 12.0 && *r >= wide - ROOM_LEAST && (*r - wide).abs() < 2.0
            } else {
                *r < wide - ROOM_LEAST
            };
            fits && bar.pose.x.unit().dot(way).abs() > 1.0 - 1e-6
                && (off - way * off.dot(way)).size() < SKIN
                && bar.bounds.meets(&leaf.bounds, 0.0)
        };
        let most = bars.iter().filter(inside).map(|(_, r)| *r);
        let r = most.fold(f64::NEG_INFINITY, f64::max);
        if !r.is_finite() {
            return None;
        }
        let dy = if way.dot(plane.toward).abs() < 1e-3 {
            plane.toward.dot(leaf.pose.at - plane.at).abs()
        } else {
            0.0
        };
        if dy >= r {
            return None;
        }
        if is_tapped {
            if dy <= SKIN {
                return None;
            }
            let need = r.hypot(dy);
            return (need > wide + SKIN).then_some(need);
        }
        let need = (r + gap).hypot(dy);
        (need > wide).then_some(need)
    };
    let mut out: Option<Vec<Body>> = None;
    let hosts = bodies.iter().zip(kept).enumerate();
    for (at, (body, _)) in hosts.filter(|(_, (body, kept))| !**kept && !threaded(body)) {
        for (spot, leaf) in body.leaves.iter().enumerate() {
            let Shape::Turn { outline, sweep } = &leaf.shape else {
                continue;
            };
            if !leaf.cut {
                continue;
            }
            let Some(wide) = room(leaf, tapped(leaf)) else { continue };
            let (_, (_, high)) = outline.bounds();
            let mut outline = outline.clone();
            for vertex in &mut outline.vertices {
                if high - vertex.y < 1e-6 {
                    vertex.y = wide;
                }
            }
            let shape = Shape::Turn { outline, sweep: *sweep };
            let next = Leaf::new(leaf.path.clone(), shape, leaf.pose).like(leaf);
            let all = out.get_or_insert_with(|| bodies.to_vec());
            if let Some(slot) = all.get_mut(at).and_then(|body| body.leaves.get_mut(spot)) {
                *slot = next;
            }
        }
    }
    out
}

fn pushed(body: &Body, by: V3) -> Body {
    let mut body = body.clone();
    for leaf in &mut body.leaves {
        leaf.pose.at = leaf.pose.at + by;
        leaf.back = leaf.pose.inverse();
        leaf.bounds.low = leaf.bounds.low + by;
        leaf.bounds.high = leaf.bounds.high + by;
    }
    body
}

pub(crate) fn yielded(
    bodies: &[Body],
    (keep, ahead): (&[bool], &[bool]),
    plain: &[String],
    plane: Plane,
) -> Option<Vec<Body>> {
    fn whole(body: &Body) -> &str {
        let base = body_base(body);
        base.rsplit_once('.').map_or(base, |(whole, _)| whole)
    }
    let teeth = |body: &Body| {
        let own = body.leaves.iter().filter(|leaf| !leaf.cut && plain.contains(&leaf.path));
        own.map(|leaf| leaf.bounds).collect::<Vec<Box3>>()
    };
    let named = |index: usize| ahead.get(index) == Some(&true);
    let sliced = bodies.iter().zip(keep).filter(|(body, keep)| {
        !**keep && body.bounds().is_some_and(|bounds| plane.holds(&bounds))
    });
    let sliced: Vec<Box3> = sliced.flat_map(|(body, _)| teeth(body)).collect();
    let wheels = bodies.iter().enumerate().filter(|(index, body)| {
        let meets = |own: &Box3| sliced.iter().any(|other| own.meets(other, -EVEN));
        named(*index) && teeth(body).iter().any(meets)
    });
    let wheels: Vec<&str> = wheels.map(|(_, body)| whole(body)).collect();
    let yields = |(index, body): (usize, &Body)| {
        named(index) && wheels.iter().any(|wheel| within(body_base(body), wheel))
    };
    let flags: Vec<bool> = bodies.iter().enumerate().map(yields).collect();
    let boxes = bodies.iter().zip(&flags).filter(|(_, flag)| **flag);
    let boxes = boxes.filter_map(|(body, _)| body.bounds());
    let front = boxes
        .flat_map(|bounds| bounds.corners())
        .map(|p| plane.toward.dot(p - plane.at))
        .fold(f64::NEG_INFINITY, f64::max);
    (front > -YIELD).then(|| {
        let by = plane.toward * -(front + YIELD);
        let each = bodies.iter().zip(flags);
        each.map(|(body, flag)| if flag { pushed(body, by) } else { body.clone() }).collect()
    })
}

fn within(path: &str, host: &str) -> bool {
    path.strip_prefix(host)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn body_base(body: &Body) -> &str {
    body.path.split('#').next().unwrap_or("")
}

fn box_volume(bounds: Box3) -> f64 {
    let size = bounds.size();
    size.x * size.y * size.z
}

fn coaxial(a: &Body, b: &Body) -> bool {
    let (Some(da), Some(db)) = (axis(a), axis(b)) else {
        return false;
    };
    if da.dot(db).abs() < 0.99 {
        return false;
    }
    let (Some(ba), Some(bb)) = (a.bounds(), b.bounds()) else {
        return false;
    };
    let off = ba.middle() - bb.middle();
    let perp = off - db * off.dot(db);
    let span = bb.size().x.min(bb.size().y).min(bb.size().z).max(1.0);
    perp.size() < 0.05 * span
}

pub(crate) fn opened(bodies: &[Body], marked: &[bool], path: &str) -> Vec<bool> {
    let named: Vec<&Body> = bodies
        .iter()
        .filter(|body| within(body_base(body), path))
        .collect();
    let holds = |body: &Body| {
        if named.is_empty() {
            return within(path, body_base(body));
        }
        let own = named.iter().any(|piece| std::ptr::eq(*piece, body));
        !own && named.iter().any(|piece| sunk(piece, body))
    };
    let pairs = bodies.iter().zip(marked);
    pairs.map(|(body, marked)| *marked && holds(body)).collect()
}

pub(crate) fn astride(
    bodies: &[Body],
    fixed: &[bool],
    camera: &Camera,
    plane: Plane,
    holds: &dyn Fn(P2) -> bool,
) -> Vec<bool> {
    let ahead: Vec<bool> = bodies
        .iter()
        .zip(fixed)
        .map(|(body, fixed)| *fixed && body.bounds().is_some_and(|b| plane.clears(&b)))
        .collect();
    let crossed = |body: &Body| {
        body.bounds().is_some_and(|b| {
            let inside = b.corners().into_iter().filter(|p| holds(camera.flat(*p))).count();
            (1..8).contains(&inside)
        })
    };
    let through = |body: &Body| {
        let around = body.bounds().and_then(|b| Box2::around(b.corners().map(|p| camera.flat(p))));
        around.is_some_and(|b| {
            let step = |index: u32| f64::from(index) / f64::from(GRID);
            let at = |(i, j): (u32, u32)| {
                P2::new(
                    (b.high.x - b.low.x).mul_add(step(i), b.low.x),
                    (b.high.y - b.low.y).mul_add(step(j), b.low.y),
                )
            };
            (0..=GRID).flat_map(|i| (0..=GRID).map(move |j| (i, j))).any(|spot| holds(at(spot)))
        })
    };
    let mut out: Vec<bool> = bodies
        .iter()
        .zip(&ahead)
        .map(|(body, ahead)| *ahead && crossed(body))
        .collect();
    let first: Vec<&Body> = bodies.iter().zip(&out).filter(|(_, own)| **own).map(|(body, _)| body).collect();
    if first.is_empty() {
        return out;
    }
    for ((body, own), ahead) in bodies.iter().zip(&mut out).zip(&ahead) {
        *own |= *ahead && !through(body) && first.iter().any(|other| touch(other, body, SKIN));
    }
    out
}

pub(crate) fn auto_sliced(bodies: &[Body], fixed: &[bool], path: &str) -> Vec<bool> {
    let named: Vec<&Body> = bodies
        .iter()
        .filter(|body| within(body_base(body), path))
        .collect();
    let hosts_target = |host: &Body| {
        if named.is_empty() {
            return within(path, body_base(host));
        }
        if named.iter().any(|piece| std::ptr::eq(*piece, host)) {
            return false;
        }
        let Some(host_box) = host.bounds() else {
            return false;
        };
        let host_vol = box_volume(host_box);
        named.iter().any(|piece| {
            let Some(piece_box) = piece.bounds() else {
                return false;
            };
            host_vol > box_volume(piece_box) && !coaxial(piece, host) && sunk(piece, host)
        })
    };
    bodies
        .iter()
        .zip(fixed)
        .map(|(body, is_fixed)| *is_fixed && hosts_target(body))
        .collect()
}

pub(crate) fn sunk(piece: &Body, host: &Body) -> bool {
    let (Some(ours), Some(theirs)) = (piece.bounds(), host.bounds()) else {
        return false;
    };
    if !ours.meets(&theirs, 0.0) {
        return false;
    }
    let solid = |p: V3| {
        let mut leaves = host.leaves.iter().filter(|leaf| !leaf.cut);
        leaves.any(|leaf| leaf.contains(p))
    };
    let Box3 { low, .. } = ours;
    let size = ours.size();
    let step = |index: u8| (f64::from(index) + 0.5) / f64::from(PROBES);
    (0..PROBES).any(|i| {
        (0..PROBES).any(|j| {
            (0..PROBES).any(|k| {
                let p = low + V3::new(size.x * step(i), size.y * step(j), size.z * step(k));
                piece.contains(p) && solid(p)
            })
        })
    })
}

pub(crate) fn seated(scene: &Scene<'_>, body: &Body, plane: &Plane) -> bool {
    let mut hosts = scene.bodies.iter().zip(scene.whole);
    hosts.any(|(host, whole)| {
        *whole
            && !std::ptr::eq(host, body)
            && host.bounds().is_some_and(|bounds| !plane.clears(&bounds))
            && sunk(body, host)
    })
}

pub(crate) fn rooms(bodies: &[Body]) -> Vec<String> {
    let mut out = Vec::new();
    let middles: Vec<V3> = bodies
        .iter()
        .filter_map(|body| body.bounds().map(|b| b.middle()))
        .collect();
    for body in bodies {
        let Some(V3 { x, y, z }) = body.bounds().map(|b| b.size()) else {
            continue;
        };
        let wide = |cut: V3| cut.x > ROOMY * x && cut.y > ROOMY * y && cut.z > ROOMY * z;
        let cuts = body.leaves.iter().filter(|leaf| leaf.cut);
        let found = cuts.filter(|leaf| {
            let held = middles
                .iter()
                .filter(|p| leaf.contains(**p) && !body.contains(**p));
            wide(leaf.bounds.size()) && held.count() > 1
        });
        out.extend(found.map(|leaf| leaf.path.clone()));
    }
    out
}

pub(crate) fn parted(faces: &mut Vec<Path2>, body: &Body, camera: &Camera, plane: Plane) {
    let Camera { right, up, toward } = *camera;
    let above = |p: P2| {
        let at = right * p.x + up * p.y + toward * (toward.dot(plane.at) + SKIN);
        (0..PROBES).any(|index| {
            let (sin, cos) =
                (f64::from(index) * std::f64::consts::TAU / f64::from(PROBES)).sin_cos();
            body.contains(at + (right * cos + up * sin) * SKIN)
        })
    };
    let cut = |path: &Path2| [0.23, 0.5, 0.77].iter().any(|t| above(path.at(*t)));
    let held: Vec<Path2> = faces.iter().filter(|path| cut(path)).cloned().collect();
    if held.is_empty() || crate::project::view::section::closed(&held) {
        *faces = held;
    }
}

pub(crate) fn bare(all: &mut [Body], cuts: &[bool], plain: &dyn Fn(&String) -> bool) -> Vec<Body> {
    let mut skins = Vec::new();
    for (body, _) in all.iter_mut().zip(cuts).filter(|(_, cut)| **cut) {
        let own = |leaf: &Leaf| !leaf.cut && plain(&leaf.path);
        let flat = |leaf: &Leaf| own(leaf) && matches!(leaf.shape, Shape::Extrude { .. });
        if !body.leaves.iter().any(own) {
            continue;
        }
        let mut skin = body.clone();
        if body.leaves.iter().any(flat) {
            for leaf in &mut skin.leaves {
                leaf.cut |= !own(leaf);
            }
        } else {
            skin.leaves.retain(|leaf| leaf.cut || own(leaf));
        }
        body.leaves.retain(|leaf| !own(leaf));
        skins.push(skin);
    }
    skins
}

pub(crate) fn halves(body: &Body, plane: &Plane) -> Option<Body> {
    let bounds = body.bounds()?;
    let reach = bounds.size().size().mul_add(0.5, 7.31);
    let off = plane.toward.dot(plane.at - bounds.middle());
    let (low, high) = bounds
        .corners()
        .iter()
        .map(|p| plane.toward.dot(*p - plane.at))
        .fold((f64::MAX, f64::MIN), |(low, high), d| {
            (low.min(d), high.max(d))
        });
    if low > -1e-6 || high < -1e-6 {
        return None;
    }
    let at = bounds.middle() + plane.toward * off;
    let outline = Outline::polygon(&[
        (-reach, -reach),
        (reach, -reach),
        (reach, reach),
        (-reach, reach),
    ]);
    let shape = Shape::Extrude {
        outline,
        length: high + 3.7,
    };
    let pose = Pose::new(at, plane.toward, plane.toward.normal());
    let mut half = body.clone();
    half.leaves.push(Leaf::new("", shape, pose).hole());
    Some(half)
}

#[cfg(test)]
mod tests {
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    use super::{Plane, eased};

    fn bolt_and_plate(hole_y: f64, hole_r: f64) -> (Vec<Body>, Vec<bool>) {
        let cyl = |r: f64| Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, r), (0.0, r)]),
            sweep: std::f64::consts::TAU,
        };
        let pose = Pose::new(V3::new(0.0, hole_y, 0.0), V3::X, V3::Y);
        let bolt = Body {
            path: "bolt".to_owned(),
            leaves: vec![Leaf::new("shank", cyl(4.0), pose)],
        };
        let plate = Body {
            path: "plate".to_owned(),
            leaves: vec![
                Leaf::new(
                    "slab",
                    Shape::Extrude {
                        outline: Outline::polygon(&[
                            (-20.0, -20.0),
                            (20.0, -20.0),
                            (20.0, 20.0),
                            (-20.0, 20.0),
                        ]),
                        length: 20.0,
                    },
                    Pose::new(V3::default(), V3::X, V3::Y),
                ),
                Leaf::new("hole", cyl(hole_r), pose).hole(),
            ],
        };
        (vec![bolt, plate], vec![true, false])
    }

    #[test]
    fn eased_accounts_for_off_axis_cut_and_skips_missed_holes() {
        let plane = Plane { at: V3::default(), toward: V3::Y };
        let threaded = |b: &Body| b.path == "bolt";
        let not_tapped = |_: &Leaf| false;
        let (hit, kept) = bolt_and_plate(1.9, 4.5);
        let out = eased(&hit, &kept, (&threaded, &not_tapped), 1.4, plane);
        let r = out.and_then(|bs| bs.get(1).and_then(|b| b.leaves.get(1)).map(|l| l.shape.outline().bounds().1.1));
        assert!(r.is_some_and(|v| (v - (4.0_f64 + 1.4).hypot(1.9)).abs() < 1e-6));
        let (miss, kept) = bolt_and_plate(5.0, 4.5);
        assert!(eased(&miss, &kept, (&threaded, &not_tapped), 1.4, plane).is_none());
    }
}
