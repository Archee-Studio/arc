mod phase;

use std::f64::consts::{PI, TAU};

use arc_kernel::geom::{TopoId, Vec3};
use arc_cad::mcad::involute_tooth::{InvoluteGearSpec, generate_involute_3d_mesh};
use arc_cad::mcad::skin_to_trimesh;
use arc_kernel::mesh::TriMesh;
use arc_paper::{GearToothHint, SolidPart};

use crate::error::PlaygroundError;
pub(crate) use phase::compute_mesh_phases;

const FLANK_SAMPLES: usize = 4;
const PRESSURE_ANGLE_DEG: f64 = 20.0;
pub(super) const EPS: f64 = 1e-6;

#[derive(Debug, Clone, Copy)]
pub(super) struct LocalFrame {
    pub(super) origin: Vec3,
    pub(super) x: Vec3,
    pub(super) y: Vec3,
    pub(super) z: Vec3,
}

impl LocalFrame {
    pub(super) fn from_hint(hint: &GearToothHint) -> Option<Self> {
        let [ox, oy, oz] = hint.axis_origin;
        let [dx, dy, dz] = hint.axis_dir;
        let [xx, xy, xz] = hint.axis_x;
        let origin = Vec3::new(ox, oy, oz);
        if !origin.is_finite() {
            return None;
        }
        let z = Vec3::new(dx, dy, dz).try_normalize().ok()?;
        let raw_x = Vec3::new(xx, xy, xz);
        let proj = raw_x.dot(z);
        let orth = Vec3::new(
            raw_x.x - z.x * proj,
            raw_x.y - z.y * proj,
            raw_x.z - z.z * proj,
        );
        let x = orth.try_normalize().ok().or_else(|| {
            let fallback = if z.x.abs() < 0.8 {
                Vec3::UNIT_X
            } else {
                Vec3::UNIT_Y
            };
            fallback.cross(z).try_normalize().ok()
        })?;
        let y = z.cross(x).try_normalize().ok()?;
        Some(Self { origin, x, y, z })
    }

    fn to_world_m(self, lx: f64, ly: f64, lz: f64, scale_m: f64) -> Vec3 {
        let wx = self.origin.x + self.x.x * lx + self.y.x * ly + self.z.x * lz;
        let wy = self.origin.y + self.x.y * lx + self.y.y * ly + self.z.y * lz;
        let wz = self.origin.z + self.x.z * lx + self.y.z * ly + self.z.z * lz;
        Vec3::new(wx * scale_m, wy * scale_m, wz * scale_m)
    }

    fn local_rz_mm(self, world_m: Vec3, scale_m: f64) -> (f64, f64) {
        let inv = 1.0 / scale_m;
        let dx = world_m.x * inv - self.origin.x;
        let dy = world_m.y * inv - self.origin.y;
        let dz = world_m.z * inv - self.origin.z;
        let lx = dx * self.x.x + dy * self.x.y + dz * self.x.z;
        let ly = dx * self.y.x + dy * self.y.y + dz * self.y.z;
        let lz = dx * self.z.x + dy * self.z.y + dz * self.z.z;
        (lx.hypot(ly), lz)
    }
}

fn clamped_count(value: f64, lo: usize, hi: usize) -> usize {
    let mut n = lo;
    while n < hi {
        let Ok(n_u32) = u32::try_from(n) else {
            return hi;
        };
        if f64::from(n_u32) >= value {
            return n;
        }
        n += 1;
    }
    hi
}

fn transform_mesh_in_place(
    mesh: &mut TriMesh,
    frame: LocalFrame,
    phase_rad: f64,
    scale_m: f64,
) -> bool {
    let len = mesh.xs.len();
    if len != mesh.ys.len() || len != mesh.zs.len() || len == 0 || !phase_rad.is_finite() {
        return false;
    }
    let (sin_p, cos_p) = phase_rad.sin_cos();
    let mut new_xs = Vec::with_capacity(len);
    let mut new_ys = Vec::with_capacity(len);
    let mut new_zs = Vec::with_capacity(len);
    for ((&lx, &ly), &lz) in mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs) {
        let rx = lx * cos_p - ly * sin_p;
        let ry = lx * sin_p + ly * cos_p;
        let p = frame.to_world_m(rx, ry, lz, scale_m);
        if !p.is_finite() {
            return false;
        }
        new_xs.push(p.x);
        new_ys.push(p.y);
        new_zs.push(p.z);
    }
    mesh.xs = new_xs;
    mesh.ys = new_ys;
    mesh.zs = new_zs;
    true
}

pub(super) fn build_involute_gear_world(
    hint: &GearToothHint,
    frame: LocalFrame,
    phase_rad: f64,
    scale_m: f64,
) -> Option<TriMesh> {
    if !hint.module_mm.is_finite()
        || hint.module_mm <= EPS
        || !hint.face_width_mm.is_finite()
        || hint.face_width_mm <= EPS
        || hint.teeth < 4
    {
        return None;
    }
    let abs_helix_deg = hint.helix_deg.abs();
    if !abs_helix_deg.is_finite() || abs_helix_deg >= 59.0 {
        return None;
    }
    let cos_beta = abs_helix_deg.to_radians().cos();
    let module_eff = if hint.is_worm_wheel {
        hint.module_mm * cos_beta
    } else {
        hint.module_mm
    };
    let signed_helix_deg = if hint.left_hand {
        -abs_helix_deg
    } else {
        abs_helix_deg
    };
    let m_t = module_eff / cos_beta;
    let r_pitch = 0.5 * m_t * f64::from(hint.teeth);
    let r_root = r_pitch - 1.25 * module_eff;
    let max_bore = (2.0 * r_root - 2.0).max(0.5);
    let bore_d_mm = if hint.bore_d_mm.is_finite() && hint.bore_d_mm > 0.0 {
        hint.bore_d_mm.min(max_bore)
    } else {
        (0.35 * 2.0 * r_root).clamp(0.5, max_bore)
    };
    let twist_rad = hint.face_width_mm * abs_helix_deg.to_radians().tan() / r_pitch.max(EPS);
    let axial_slices = if abs_helix_deg < 0.1 {
        1
    } else {
        clamped_count((twist_rad / 0.08).ceil(), 6, 16)
    };
    let spec = InvoluteGearSpec {
        module_mm: module_eff,
        teeth: hint.teeth,
        pressure_angle_deg: PRESSURE_ANGLE_DEG,
        helix_angle_deg: signed_helix_deg,
        profile_shift_x: 0.0,
        face_width_mm: hint.face_width_mm,
        bore_d_mm,
        flank_samples: FLANK_SAMPLES,
    };
    let mut mesh = generate_involute_3d_mesh(&spec, axial_slices).ok()?;
    if mesh.triangle_count() == 0 || !transform_mesh_in_place(&mut mesh, frame, phase_rad, scale_m) {
        return None;
    }
    Some(mesh)
}

fn worm_radius_mm(theta: f64, z_mm: f64, starts: u32, lead_mm: f64, hand: f64, root_r: f64, tip_r: f64) -> f64 {
    let phase = hand * f64::from(starts) * theta - TAU * z_mm / lead_mm;
    let trap = (phase.cos() * 2.1).clamp(-1.0, 1.0);
    let frac = 0.5 * (trap + 1.0);
    root_r + (tip_r - root_r) * frac
}

fn build_worm_thread_world(
    path: &str,
    hint: &GearToothHint,
    frame: LocalFrame,
    scale_m: f64,
) -> Option<(TriMesh, f64, f64)> {
    let face_w = hint.face_width_mm;
    if !face_w.is_finite() || face_w <= EPS || !hint.module_mm.is_finite() || hint.module_mm <= EPS {
        return None;
    }
    let tip_r = 0.5 * hint.tip_d_mm?;
    let root_r = 0.5 * hint.root_d_mm.unwrap_or(2.0 * tip_r - 4.4 * hint.module_mm);
    if !tip_r.is_finite() || !root_r.is_finite() || root_r <= EPS || tip_r <= root_r + EPS {
        return None;
    }
    let pitch_r = 0.5 * hint.pitch_d_mm.unwrap_or(root_r + tip_r);
    let starts = hint.teeth.max(1);
    let lead_rad = hint.helix_deg.abs().to_radians();
    let lead_mm = if lead_rad > 1e-4 {
        TAU * pitch_r * lead_rad.tan()
    } else {
        f64::from(starts) * PI * hint.module_mm
    };
    if !lead_mm.is_finite() || lead_mm <= EPS {
        return None;
    }
    let hand = if hint.left_hand { -1.0 } else { 1.0 };
    let turns = (face_w / lead_mm).max(1.0);
    let starts_u = usize::try_from(starts).unwrap_or(2);
    let theta_segs = starts_u.saturating_mul(24).clamp(48, 72);
    let z_segs = clamped_count((turns * 16.0).ceil(), 24, 96);
    let topo = TopoId::derive(path, "worm_thread", "0").ok()?;

    let mut mesh = TriMesh::default();
    let mut rings: Vec<Vec<u32>> = Vec::with_capacity(z_segs + 1);
    let z_denom = f64::from(u32::try_from(z_segs).ok()?);
    let t_denom = f64::from(u32::try_from(theta_segs).ok()?);
    for s in 0..=z_segs {
        let s_f = f64::from(u32::try_from(s).ok()?);
        let lz = face_w * (s_f / z_denom);
        let mut ring = Vec::with_capacity(theta_segs);
        for i in 0..theta_segs {
            let i_f = f64::from(u32::try_from(i).ok()?);
            let theta = TAU * (i_f / t_denom);
            let r = worm_radius_mm(theta, lz, starts, lead_mm, hand, root_r, tip_r);
            let (sin_t, cos_t) = theta.sin_cos();
            let p = frame.to_world_m(r * cos_t, r * sin_t, lz, scale_m);
            ring.push(mesh.push_vertex(p).ok()?);
        }
        rings.push(ring);
    }

    for s in 0..z_segs {
        let (Some(r0), Some(r1)) = (rings.get(s), rings.get(s + 1)) else {
            return None;
        };
        for i in 0..theta_segs {
            let next = (i + 1) % theta_segs;
            let (Some(&a), Some(&b), Some(&c), Some(&d)) =
                (r0.get(i), r0.get(next), r1.get(i), r1.get(next))
            else {
                return None;
            };
            mesh.push_triangle([a, b, d], topo).ok()?;
            mesh.push_triangle([a, d, c], topo).ok()?;
        }
    }

    let c_bot = mesh.push_vertex(frame.to_world_m(0.0, 0.0, 0.0, scale_m)).ok()?;
    let c_top = mesh.push_vertex(frame.to_world_m(0.0, 0.0, face_w, scale_m)).ok()?;
    let (Some(r_bot), Some(r_top)) = (rings.first(), rings.last()) else {
        return None;
    };
    for i in 0..theta_segs {
        let next = (i + 1) % theta_segs;
        let (Some(&b0), Some(&b1), Some(&t0), Some(&t1)) =
            (r_bot.get(i), r_bot.get(next), r_top.get(i), r_top.get(next))
        else {
            return None;
        };
        mesh.push_triangle([c_bot, b1, b0], topo).ok()?;
        mesh.push_triangle([c_top, t0, t1], topo).ok()?;
    }

    Some((mesh, root_r, face_w))
}

fn fuse_worm_with_base(
    base: &TriMesh,
    thread: &TriMesh,
    frame: LocalFrame,
    root_r: f64,
    face_w: f64,
    scale_m: f64,
) -> Option<TriMesh> {
    let mut out = TriMesh::default();
    let mut remap: Vec<Option<u32>> = vec![None; base.vertex_count()];
    for (&tri, &tag) in base.indices.iter().zip(&base.topo_tags) {
        let mut inside_sleeve = true;
        let mut any_outer = false;
        let mut min_z = f64::INFINITY;
        let mut max_z = f64::NEG_INFINITY;
        for idx in tri {
            let p = base.vertex(idx).ok()?;
            let (r, lz) = frame.local_rz_mm(p, scale_m);
            min_z = min_z.min(lz);
            max_z = max_z.max(lz);
            if lz < -0.5 || lz > face_w + 0.5 {
                inside_sleeve = false;
            }
            if r > root_r + 0.5 {
                any_outer = true;
            }
        }
        if inside_sleeve && any_outer && max_z - min_z > 0.5 {
            continue;
        }
        let mut out_tri = [0_u32; 3];
        for (slot, idx) in out_tri.iter_mut().zip(tri) {
            let idx_usize = usize::try_from(idx).ok()?;
            let mapped = if let Some(Some(existing)) = remap.get(idx_usize) {
                *existing
            } else {
                let p = base.vertex(idx).ok()?;
                let new_id = out.push_vertex(p).ok()?;
                if let Some(entry) = remap.get_mut(idx_usize) {
                    *entry = Some(new_id);
                }
                new_id
            };
            *slot = mapped;
        }
        out.push_triangle(out_tri, tag).ok()?;
    }

    let offset = u32::try_from(out.vertex_count()).ok()?;
    for ((&x, &y), &z) in thread.xs.iter().zip(&thread.ys).zip(&thread.zs) {
        let _id = out.push_vertex(Vec3::new(x, y, z)).ok()?;
    }
    for (&tri, &tag) in thread.indices.iter().zip(&thread.topo_tags) {
        let [a, b, c] = tri;
        out.push_triangle(
            [a.checked_add(offset)?, b.checked_add(offset)?, c.checked_add(offset)?],
            tag,
        )
        .ok()?;
    }
    (out.triangle_count() > 0).then_some(out)
}

pub(crate) fn build_part_mesh(
    part: &SolidPart,
    phase_rad: f64,
    scale_m: f64,
) -> Result<TriMesh, PlaygroundError> {
    let base = skin_to_trimesh(&part.path, &part.skin, scale_m)?;
    let Some(hint) = part.gear_teeth.as_ref() else {
        return Ok(base);
    };
    let Some(frame) = LocalFrame::from_hint(hint) else {
        return Ok(base);
    };
    if hint.is_worm {
        let Some((thread, root_r, face_w)) = build_worm_thread_world(&part.path, hint, frame, scale_m)
        else {
            return Ok(base);
        };
        return Ok(fuse_worm_with_base(&base, &thread, frame, root_r, face_w, scale_m).unwrap_or(base));
    }
    Ok(build_involute_gear_world(hint, frame, phase_rad, scale_m).unwrap_or(base))
}

#[cfg(test)]
mod tests {
    use super::{LocalFrame, build_involute_gear_world, build_worm_thread_world};
    use arc_paper::GearToothHint;

    #[test]
    fn involute_gear_mesh_transforms_to_exact_origin() -> Result<(), String> {
        let hint = GearToothHint {
            module_mm: 5.0,
            teeth: 29,
            helix_deg: 16.2,
            left_hand: false,
            is_worm: false,
            is_worm_wheel: false,
            pitch_d_mm: Some(151.0),
            tip_d_mm: Some(161.0),
            root_d_mm: Some(138.5),
            bore_d_mm: 60.0,
            face_width_mm: 75.0,
            axis_origin: [120.0, -37.5, 45.0],
            axis_dir: [0.0, 1.0, 0.0],
            axis_x: [0.0, 0.0, 1.0],
        };
        let frame = LocalFrame::from_hint(&hint).ok_or_else(|| "invalid frame".to_owned())?;
        let mesh = build_involute_gear_world(&hint, frame, 0.0, 1e-3)
            .ok_or_else(|| "gear mesh returned None".to_owned())?;
        if mesh.triangle_count() < 100 || mesh.vertex_count() < 100 {
            return Err("gear mesh unexpectedly small".to_owned());
        }
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for ((&x, &y), &z) in mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs) {
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err("non-finite vertex in gear mesh".to_owned());
            }
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
        if (min_y - (-0.0375)).abs() > 1e-4 || (max_y - 0.0375).abs() > 1e-4 {
            return Err(format!("unexpected y span: {min_y}..{max_y}"));
        }
        let center_x = 0.5 * (min_x + max_x);
        if (center_x - 0.12).abs() > 2e-3 {
            return Err(format!("unexpected x center: {center_x}"));
        }
        Ok(())
    }

    #[test]
    fn worm_thread_mesh_is_finite_and_positioned() -> Result<(), String> {
        let hint = GearToothHint {
            module_mm: 10.0,
            teeth: 2,
            helix_deg: 14.036,
            left_hand: false,
            is_worm: true,
            is_worm_wheel: false,
            pitch_d_mm: Some(80.0),
            tip_d_mm: Some(100.0),
            root_d_mm: Some(56.0),
            bore_d_mm: 0.0,
            face_width_mm: 134.0,
            axis_origin: [-67.0, 0.0, 240.0],
            axis_dir: [1.0, 0.0, 0.0],
            axis_x: [0.0, 1.0, 0.0],
        };
        let frame = LocalFrame::from_hint(&hint).ok_or_else(|| "invalid frame".to_owned())?;
        let (mesh, _, _) = build_worm_thread_world("gb.worm.shaft", &hint, frame, 1e-3)
            .ok_or_else(|| "worm mesh returned None".to_owned())?;
        if mesh.triangle_count() < 1000 {
            return Err("worm mesh unexpectedly small".to_owned());
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for ((&x, &y), &z) in mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs) {
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err("non-finite vertex in worm mesh".to_owned());
            }
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
        if (min_x - (-0.067)).abs() > 1e-4 || (max_x - 0.067).abs() > 1e-4 {
            return Err(format!("unexpected x span: {min_x}..{max_x}"));
        }
        Ok(())
    }
}