use std::collections::BTreeMap;

const NORM_EPS: f64 = 1e-12;
const SEG_EPS_SQ: f64 = 1e-24;
const HASH_CLAMP: f64 = 4.5e15;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Collider {
    Plane { origin: [f64; 3], normal: [f64; 3], friction: f64 },
    Sphere { center: [f64; 3], radius: f64, friction: f64 },
    Capsule { a: [f64; 3], b: [f64; 3], radius: f64, friction: f64 },
    Aabb { min: [f64; 3], max: [f64; 3], friction: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactPoint {
    pub penetration: f64,
    pub normal: [f64; 3],
    pub push: [f64; 3],
    pub friction: f64,
}

pub(crate) fn v_add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ax + bx, ay + by, az + bz]
}

pub(crate) fn v_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ax - bx, ay - by, az - bz]
}

pub(crate) fn v_scale(a: [f64; 3], s: f64) -> [f64; 3] {
    let [ax, ay, az] = a;
    [ax * s, ay * s, az * s]
}

pub(crate) fn v_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    ax * bx + ay * by + az * bz
}

pub(crate) fn v_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

pub(crate) fn v_norm_sq(a: [f64; 3]) -> f64 {
    v_dot(a, a)
}

pub(crate) fn v_norm(a: [f64; 3]) -> f64 {
    v_norm_sq(a).sqrt()
}

pub(crate) fn v_is_finite(a: [f64; 3]) -> bool {
    let [ax, ay, az] = a;
    ax.is_finite() && ay.is_finite() && az.is_finite()
}

fn clean_friction(friction: f64) -> f64 {
    if friction.is_finite() { friction.max(0.0) } else { 0.0 }
}

fn make_contact(penetration: f64, normal: [f64; 3], friction: f64) -> Option<ContactPoint> {
    if penetration > 0.0 {
        Some(ContactPoint {
            penetration,
            normal,
            push: v_scale(normal, penetration),
            friction: clean_friction(friction),
        })
    } else {
        None
    }
}

fn perpendicular_unit(axis: [f64; 3]) -> [f64; 3] {
    let [_, _, az] = axis;
    let ref_vec = if az.abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let perp = v_cross(axis, ref_vec);
    let len = v_norm(perp);
    if len > NORM_EPS { v_scale(perp, 1.0 / len) } else { [0.0, 0.0, 1.0] }
}

fn resolve_plane(
    pos: [f64; 3],
    margin: f64,
    origin: [f64; 3],
    normal: [f64; 3],
    friction: f64,
) -> Option<ContactPoint> {
    if !v_is_finite(origin) || !v_is_finite(normal) {
        return None;
    }
    let len = v_norm(normal);
    if !len.is_finite() || len <= NORM_EPS {
        return None;
    }
    let n = v_scale(normal, 1.0 / len);
    make_contact(margin - v_dot(v_sub(pos, origin), n), n, friction)
}

fn resolve_sphere(
    pos: [f64; 3],
    margin: f64,
    center: [f64; 3],
    radius: f64,
    friction: f64,
) -> Option<ContactPoint> {
    if !v_is_finite(center) || !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let eff_r = radius + margin;
    let delta = v_sub(pos, center);
    let dist_sq = v_norm_sq(delta);
    if dist_sq >= eff_r * eff_r {
        return None;
    }
    let dist = dist_sq.sqrt();
    let (n, pen) = if dist > NORM_EPS {
        (v_scale(delta, 1.0 / dist), eff_r - dist)
    } else {
        ([0.0, 0.0, 1.0], eff_r)
    };
    make_contact(pen, n, friction)
}

fn resolve_capsule(
    pos: [f64; 3],
    margin: f64,
    a: [f64; 3],
    b: [f64; 3],
    radius: f64,
    friction: f64,
) -> Option<ContactPoint> {
    if !v_is_finite(a) || !v_is_finite(b) || !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let ab = v_sub(b, a);
    let ab_len_sq = v_norm_sq(ab);
    let closest = if ab_len_sq > SEG_EPS_SQ {
        let t = (v_dot(v_sub(pos, a), ab) / ab_len_sq).clamp(0.0, 1.0);
        v_add(a, v_scale(ab, t))
    } else {
        a
    };
    let eff_r = radius + margin;
    let delta = v_sub(pos, closest);
    let dist_sq = v_norm_sq(delta);
    if dist_sq >= eff_r * eff_r {
        return None;
    }
    let dist = dist_sq.sqrt();
    let (n, pen) = if dist > NORM_EPS {
        (v_scale(delta, 1.0 / dist), eff_r - dist)
    } else if ab_len_sq > SEG_EPS_SQ {
        (perpendicular_unit(v_scale(ab, 1.0 / ab_len_sq.sqrt())), eff_r)
    } else {
        ([0.0, 0.0, 1.0], eff_r)
    };
    make_contact(pen, n, friction)
}

fn resolve_aabb(
    pos: [f64; 3],
    margin: f64,
    min: [f64; 3],
    max: [f64; 3],
    friction: f64,
) -> Option<ContactPoint> {
    if !v_is_finite(min) || !v_is_finite(max) {
        return None;
    }
    let [min_x, min_y, min_z] = min;
    let [max_x, max_y, max_z] = max;
    let (lo_x, hi_x) = (min_x.min(max_x), min_x.max(max_x));
    let (lo_y, hi_y) = (min_y.min(max_y), min_y.max(max_y));
    let (lo_z, hi_z) = (min_z.min(max_z), min_z.max(max_z));
    let [px, py, pz] = pos;
    let closest = [px.clamp(lo_x, hi_x), py.clamp(lo_y, hi_y), pz.clamp(lo_z, hi_z)];
    let delta = v_sub(pos, closest);
    let dist_sq = v_norm_sq(delta);
    if dist_sq > 0.0 {
        if dist_sq >= margin * margin {
            return None;
        }
        let dist = dist_sq.sqrt();
        return make_contact(margin - dist, v_scale(delta, 1.0 / dist), friction);
    }
    let mut min_face_d = px - lo_x;
    let mut normal = [-1.0, 0.0, 0.0];
    let faces = [
        (hi_x - px, [1.0, 0.0, 0.0]),
        (py - lo_y, [0.0, -1.0, 0.0]),
        (hi_y - py, [0.0, 1.0, 0.0]),
        (pz - lo_z, [0.0, 0.0, -1.0]),
        (hi_z - pz, [0.0, 0.0, 1.0]),
    ];
    for (d, n) in faces {
        if d < min_face_d {
            min_face_d = d;
            normal = n;
        }
    }
    make_contact(min_face_d + margin, normal, friction)
}

#[must_use]
pub fn resolve_point_collider(
    pos: [f64; 3],
    margin: f64,
    collider: &Collider,
) -> Option<ContactPoint> {
    if !v_is_finite(pos) || !margin.is_finite() {
        return None;
    }
    let m = margin.max(0.0);
    match *collider {
        Collider::Plane { origin, normal, friction } => resolve_plane(pos, m, origin, normal, friction),
        Collider::Sphere { center, radius, friction } => resolve_sphere(pos, m, center, radius, friction),
        Collider::Capsule { a, b, radius, friction } => resolve_capsule(pos, m, a, b, radius, friction),
        Collider::Aabb { min, max, friction } => resolve_aabb(pos, m, min, max, friction),
    }
}

fn floor_to_i64(v: f64) -> i64 {
    let floored = v.floor();
    if !floored.is_finite() {
        return 0;
    }
    let clamped = floored.clamp(-HASH_CLAMP, HASH_CLAMP);
    let mag = clamped.abs();
    if mag < 1.0 {
        return 0;
    }
    let bits = mag.to_bits();
    let exp_bits = (bits >> 52) & 0x7ff;
    if !(1023..=1075).contains(&exp_bits) {
        return 0;
    }
    let mant = (1_u64 << 52) | (bits & 0x000f_ffff_ffff_ffff);
    let shift = 1075 - exp_bits;
    let Ok(signed) = i64::try_from(mant >> shift) else {
        return 0;
    };
    if clamped < 0.0 { -signed } else { signed }
}

fn is_grid_excluded(a: usize, b: usize, grid_cols: usize, exclude_ring: usize) -> bool {
    if grid_cols == 0 || exclude_ring == 0 {
        return false;
    }
    (a / grid_cols).abs_diff(b / grid_cols) <= exclude_ring
        && (a % grid_cols).abs_diff(b % grid_cols) <= exclude_ring
}

pub fn resolve_self_collision(
    positions: &mut [[f64; 3]],
    inv_masses: &[f64],
    thickness: f64,
    grid_cols: usize,
    exclude_ring: usize,
) -> usize {
    if positions.len() < 2
        || inv_masses.len() != positions.len()
        || !thickness.is_finite()
        || thickness <= 0.0
    {
        return 0;
    }
    let inv_cell = 1.0 / thickness;
    let thick_sq = thickness * thickness;
    if !inv_cell.is_finite() || !thick_sq.is_finite() || thick_sq <= 0.0 {
        return 0;
    }
    let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (idx, &pos) in positions.iter().enumerate() {
        if !v_is_finite(pos) {
            continue;
        }
        let [x, y, z] = pos;
        let key = (floor_to_i64(x * inv_cell), floor_to_i64(y * inv_cell), floor_to_i64(z * inv_cell));
        grid.entry(key).or_default().push(idx);
    }

    let mut resolved = 0_usize;

    for (&(cx, cy, cz), bucket) in &grid {
        for dx in -1_i64..=1_i64 {
            for dy in -1_i64..=1_i64 {
                for dz in -1_i64..=1_i64 {
                    let key = (cx.saturating_add(dx), cy.saturating_add(dy), cz.saturating_add(dz));
                    let Some(neighbors) = grid.get(&key) else {
                        continue;
                    };
                    for &a in bucket {
                        for &b in neighbors {
                            if b <= a || is_grid_excluded(a, b, grid_cols, exclude_ring) {
                                continue;
                            }
                            let (Some(&wa), Some(&wb)) = (inv_masses.get(a), inv_masses.get(b)) else {
                                continue;
                            };
                            if !wa.is_finite() || !wb.is_finite() || wa < 0.0 || wb < 0.0 {
                                continue;
                            }
                            let w_sum = wa + wb;
                            if !w_sum.is_finite() || w_sum <= 0.0 {
                                continue;
                            }
                            let (Some(&pa), Some(&pb)) = (positions.get(a), positions.get(b)) else {
                                continue;
                            };
                            let delta = v_sub(pb, pa);
                            let dist_sq = v_norm_sq(delta);
                            if !dist_sq.is_finite() || dist_sq >= thick_sq {
                                continue;
                            }
                            let dist = dist_sq.sqrt();
                            let n = if dist > NORM_EPS { v_scale(delta, 1.0 / dist) } else { [0.0, 0.0, 1.0] };
                            let overlap = thickness - dist;
                            if let Some(slot_a) = positions.get_mut(a) {
                                *slot_a = v_add(pa, v_scale(n, -overlap * (wa / w_sum)));
                            }
                            if let Some(slot_b) = positions.get_mut(b) {
                                *slot_b = v_add(pb, v_scale(n, overlap * (wb / w_sum)));
                            }
                            resolved = resolved.saturating_add(1);
                        }
                    }
                }
            }
        }
    }

    resolved
}

#[cfg(test)]
mod tests {
    use super::{Collider, resolve_point_collider, resolve_self_collision, v_add, v_norm, v_sub};

    fn check(cond: bool, msg: &'static str) -> Result<(), String> {
        if cond { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn plane_contact_resolves_penetration_and_margin() -> Result<(), String> {
        let plane = Collider::Plane { origin: [0.0, 0.0, 1.0], normal: [0.0, 0.0, 2.0], friction: 0.4 };
        let Some(cp) = resolve_point_collider([0.5, -0.2, 0.8], 0.05, &plane) else {
            return Err("expected plane contact".to_owned());
        };
        check((cp.penetration - 0.25).abs() < 1e-12, "plane penetration")?;
        let [nx, ny, nz] = cp.normal;
        check(nx.abs() < 1e-12 && ny.abs() < 1e-12 && (nz - 1.0).abs() < 1e-12, "plane normal")?;
        let [_, _, pz] = v_add([0.5, -0.2, 0.8], cp.push);
        check((pz - 1.05).abs() < 1e-12, "plane pushed z")?;
        check(resolve_point_collider([0.0, 0.0, 1.2], 0.05, &plane).is_none(), "above plane")?;
        Ok(())
    }

    #[test]
    fn sphere_contact_pushes_to_radius_plus_margin() -> Result<(), String> {
        let sphere = Collider::Sphere { center: [1.0, 2.0, 3.0], radius: 0.5, friction: 0.2 };
        let pos = [1.3, 2.0, 3.0];
        let Some(cp) = resolve_point_collider(pos, 0.02, &sphere) else {
            return Err("expected sphere contact".to_owned());
        };
        check((cp.penetration - 0.22).abs() < 1e-12, "sphere penetration")?;
        let dist = v_norm(v_sub(v_add(pos, cp.push), [1.0, 2.0, 3.0]));
        check((dist - 0.52).abs() < 1e-12, "sphere pushed dist")?;
        check(resolve_point_collider([1.0, 2.0, 3.0], 0.0, &sphere).is_some(), "sphere center")?;
        check(resolve_point_collider([2.0, 2.0, 3.0], 0.02, &sphere).is_none(), "sphere outside")?;
        Ok(())
    }

    #[test]
    fn capsule_contact_resolves_cylinder_and_endcap() -> Result<(), String> {
        let cap = Collider::Capsule { a: [0.0, 0.0, 0.0], b: [0.0, 0.0, 2.0], radius: 0.25, friction: 0.3 };
        let Some(side) = resolve_point_collider([0.1, 0.0, 1.0], 0.0, &cap) else {
            return Err("expected capsule side contact".to_owned());
        };
        let [snx, _, _] = side.normal;
        check((side.penetration - 0.15).abs() < 1e-12 && (snx - 1.0).abs() < 1e-12, "capsule side")?;

        let Some(end) = resolve_point_collider([0.0, 0.0, 2.1], 0.0, &cap) else {
            return Err("expected capsule endcap contact".to_owned());
        };
        let [_, _, cnz] = end.normal;
        check((end.penetration - 0.15).abs() < 1e-12 && (cnz - 1.0).abs() < 1e-12, "capsule endcap")?;
        check(resolve_point_collider([0.5, 0.0, 1.0], 0.0, &cap).is_none(), "capsule outside")?;
        Ok(())
    }

    #[test]
    fn aabb_contact_resolves_inside_and_margin_shell() -> Result<(), String> {
        let box_col = Collider::Aabb { min: [-1.0, -1.0, -1.0], max: [1.0, 1.0, 1.0], friction: 0.5 };
        let Some(in_cp) = resolve_point_collider([0.85, 0.1, 0.2], 0.05, &box_col) else {
            return Err("expected inside aabb contact".to_owned());
        };
        let [inx, _, _] = in_cp.normal;
        check((in_cp.penetration - 0.20).abs() < 1e-12 && (inx - 1.0).abs() < 1e-12, "aabb inside")?;

        let Some(sh_cp) = resolve_point_collider([1.02, 0.0, 0.0], 0.05, &box_col) else {
            return Err("expected shell aabb contact".to_owned());
        };
        check((sh_cp.penetration - 0.03).abs() < 1e-12, "aabb shell")?;
        check(resolve_point_collider([1.2, 0.0, 0.0], 0.05, &box_col).is_none(), "aabb outside")?;
        Ok(())
    }

    #[test]
    fn self_collision_separates_non_adjacent_pairs_by_inv_mass() -> Result<(), String> {
        let mut pts = vec![[0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.0, 0.0, 0.01]];
        let inv = [0.0, 1.0, 1.0];
        check(resolve_self_collision(&mut pts, &inv, 0.05, 0, 0) > 0, "expected separations")?;
        let Some(&p0) = pts.first() else {
            return Err("missing p0".to_owned());
        };
        let [x0, y0, z0] = p0;
        check(x0.abs() < 1e-12 && y0.abs() < 1e-12 && z0.abs() < 1e-12, "pinned fixed")?;

        let mut grid_pts = vec![[0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.005, 0.0, 0.0]];
        check(resolve_self_collision(&mut grid_pts, &[1.0, 1.0, 1.0], 0.05, 3, 2) == 0, "exclude ring")?;

        let mut pair = vec![[0.0, 0.0, 0.0], [0.02, 0.0, 0.0]];
        check(resolve_self_collision(&mut pair, &[1.0, 3.0], 0.06, 0, 0) == 1, "one pair")?;
        let (Some(&pa), Some(&pb)) = (pair.first(), pair.get(1)) else {
            return Err("missing pair".to_owned());
        };
        let [ax, _, _] = pa;
        let [bx, _, _] = pb;
        check((v_norm(v_sub(pb, pa)) - 0.06).abs() < 1e-12, "separated to thickness")?;
        check((ax + 0.01).abs() < 1e-12 && (bx - 0.05).abs() < 1e-12, "mass weighting")?;
        Ok(())
    }
}
