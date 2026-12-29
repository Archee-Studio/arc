use std::fmt::Display;

use crate::geom::{TopoId, Vec3};
use crate::math::NoiseField;
use crate::mesh::TriMesh;

use crate::physics::collision::{
    Collider, ContactPoint, resolve_point_collider, resolve_self_collision, v_add, v_cross, v_dot,
    v_is_finite, v_norm, v_scale, v_sub,
};
use crate::physics::error::PhysicsError;

const EPS: f64 = 1e-12;
const CURL_EPS: f64 = 0.05;
const C_STRUCT: f64 = 5e-4;
const C_SHEAR: f64 = 2e-3;
const C_BEND: f64 = 2e-2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UniformAccelField { pub accel: [f64; 3] }

impl UniformAccelField {
    #[must_use]
    pub const fn earth_gravity() -> Self { Self { accel: [0.0, 0.0, -9.80665] } }
}

impl Default for UniformAccelField { fn default() -> Self { Self::earth_gravity() } }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FluidDragField { pub base_vel: [f64; 3], pub turbulence: f64, pub spatial_scale: f64, pub seed: u64, pub density: f64, pub cd_normal: f64, pub cd_tangent: f64 }

impl Default for FluidDragField {
    fn default() -> Self { Self { base_vel: [0.0; 3], turbulence: 0.0, spatial_scale: 1.0, seed: 0, density: 1.225, cd_normal: 1.2, cd_tangent: 0.05 } }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceConstraint { pub a: usize, pub b: usize, pub rest_len: f64, pub compliance: f64 }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepConfig { pub dt_s: f64, pub substeps: usize, pub iterations: usize, pub damping: f64, pub self_thickness: f64, pub time_s: f64 }
#[derive(Debug, Clone, PartialEq)]
pub struct DeformableSheet { pos: Vec<[f64; 3]>, prev: Vec<[f64; 3]>, vel: Vec<[f64; 3]>, inv_m: Vec<f64>, constraints: Vec<DistanceConstraint>, tris: Vec<[u32; 3]>, cols: usize }

fn bad(name: &'static str, value: f64) -> PhysicsError { PhysicsError::InvalidParameter { name, value } }
fn chk(ok: bool, name: &'static str, v: f64) -> Result<(), PhysicsError> { if ok { Ok(()) } else { Err(bad(name, v)) } }
fn chk_pos(v: f64, n: &'static str) -> Result<(), PhysicsError> { chk(v.is_finite() && v > 0.0, n, v) }
fn chk_nn(v: f64, n: &'static str) -> Result<(), PhysicsError> { chk(v.is_finite() && v >= 0.0, n, v) }
fn to_u32(v: usize, name: &'static str) -> Result<u32, PhysicsError> { u32::try_from(v).ok().ok_or_else(|| bad(name, f64::INFINITY)) }
fn mesh_err(err: impl Display) -> PhysicsError { PhysicsError::MeshFailure { detail: err.to_string() } }
fn build_constraints(nx: usize, ny: usize, cols: usize, dx: f64, dz: f64) -> Vec<DistanceConstraint> {
    let (diag, mut out) = (dx.hypot(dz), Vec::new());
    let mut add = |a, b, rest_len, compliance| out.push(DistanceConstraint { a, b, rest_len, compliance });
    for j in 0..=ny {
        for i in 0..nx { add(j * cols + i, j * cols + i + 1, dx, C_STRUCT); }
        for i in 0..nx.saturating_sub(1) { add(j * cols + i, j * cols + i + 2, 2.0 * dx, C_BEND); }
    }
    for j in 0..ny {
        for i in 0..cols { add(j * cols + i, (j + 1) * cols + i, dz, C_STRUCT); }
        for i in 0..nx { let v = j * cols + i; add(v, v + cols + 1, diag, C_SHEAR); add(v + 1, v + cols, diag, C_SHEAR); }
    }
    for j in 0..ny.saturating_sub(1) { for i in 0..cols { add(j * cols + i, (j + 2) * cols + i, 2.0 * dz, C_BEND); } }
    out
}

impl DeformableSheet {
    pub fn new_pinned_grid(width_m: f64, height_m: f64, nx: usize, ny: usize, total_mass_kg: f64, pin_every: usize) -> Result<Self, PhysicsError> {
        chk_pos(width_m, "width_m")?;
        chk_pos(height_m, "height_m")?;
        chk_pos(total_mass_kg, "total_mass_kg")?;
        chk(nx > 0, "nx", 0.0)?;
        chk(ny > 0, "ny", 0.0)?;
        let (nx_u, ny_u) = (to_u32(nx, "nx")?, to_u32(ny, "ny")?);
        let cols = nx.checked_add(1).ok_or_else(|| bad("nx", f64::INFINITY))?;
        let rows = ny.checked_add(1).ok_or_else(|| bad("ny", f64::INFINITY))?;
        let n = cols.checked_mul(rows).ok_or_else(|| bad("nx", f64::INFINITY))?;
        let (dx, dz) = (width_m / f64::from(nx_u), height_m / f64::from(ny_u));
        let inv_free = f64::from(to_u32(n, "n_verts")?) / total_mass_kg;
        chk_pos(inv_free, "inv_free")?;
        let (mut pos, mut inv_m) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for j in 0..rows {
            let z = height_m - f64::from(to_u32(j, "ny")?) * dz;
            for i in 0..cols {
                pos.push([f64::from(to_u32(i, "nx")?) * dx - 0.5 * width_m, 0.0, z]);
                let pin = j == 0 && (i == 0 || i == nx || (pin_every > 0 && i % pin_every == 0));
                inv_m.push(if pin { 0.0 } else { inv_free });
            }
        }
        let mut tris = Vec::with_capacity(nx.saturating_mul(ny).saturating_mul(2));
        for j in 0..ny {
            for i in 0..nx {
                let (v00, v10) = (to_u32(j * cols + i, "v")?, to_u32(j * cols + i + 1, "v")?);
                let (v01, v11) = (to_u32((j + 1) * cols + i, "v")?, to_u32((j + 1) * cols + i + 1, "v")?);
                tris.extend_from_slice(&if (i + j) % 2 == 0 { [[v00, v10, v11], [v00, v11, v01]] } else { [[v00, v10, v01], [v10, v11, v01]] });
            }
        }
        let (constraints, prev) = (build_constraints(nx, ny, cols, dx, dz), pos.clone());
        Ok(Self { pos, prev, vel: vec![[0.0; 3]; n], inv_m, constraints, tris, cols })
    }

    pub fn step(&mut self, cfg: &StepConfig, gravity: Option<&UniformAccelField>, wind: Option<&FluidDragField>, colliders: &[Collider]) -> Result<usize, PhysicsError> {
        validate_step(cfg, gravity, wind)?;
        let h = cfg.dt_s / f64::from(to_u32(cfg.substeps, "substeps")?);
        let (inv_h, inv_h2, damp) = (1.0 / h, 1.0 / (h * h), (-cfg.damping * h).exp());
        chk(inv_h.is_finite() && inv_h2.is_finite() && damp.is_finite(), "dt_s", h)?;
        let (g, noise, margin, n) = (gravity.map_or([0.0; 3], |gf| gf.accel), wind.map(|w| NoiseField::new(w.seed)), 0.5 * cfg.self_thickness, self.pos.len());
        let (mut forces, mut lambdas, mut contacts, mut active) = (vec![[0.0; 3]; n], vec![0.0; self.constraints.len()], vec![None; n], 0);
        for sub in 0..cfg.substeps {
            let t_sub = cfg.time_s + f64::from(to_u32(sub, "substeps")?) * h;
            forces.fill([0.0; 3]);
            if let (Some(w), Some(nf)) = (wind, noise.as_ref()) { self.add_drag_forces(w, nf, t_sub, &mut forces); }
            self.predict(g, &forces, h, damp);
            lambdas.fill(0.0);
            for _ in 0..cfg.iterations {
                self.solve_constraints(&mut lambdas, inv_h2);
                if !colliders.is_empty() { let _ = self.solve_colliders(colliders, margin, None); }
            }
            if cfg.self_thickness > 0.0 { let _ = resolve_self_collision(&mut self.pos, &self.inv_m, cfg.self_thickness, self.cols, 1); }
            contacts.fill(None);
            active = if colliders.is_empty() { 0 } else { self.solve_colliders(colliders, margin, Some(&mut contacts)) };
            self.finish_velocities(&contacts, inv_h);
        }
        Ok(active)
    }

    #[must_use]
    pub fn peak_strain(&self) -> f64 { self.constraints.iter().map(|c| self.edge_strain(c)).fold(0.0, f64::max) }

    #[must_use]
    pub fn vertex_strains(&self) -> Vec<f64> {
        let mut out = vec![0.0; self.pos.len()];
        for c in &self.constraints {
            let s = self.edge_strain(c);
            if let Some(v) = out.get_mut(c.a) && s > *v { *v = s; }
            if let Some(v) = out.get_mut(c.b) && s > *v { *v = s; }
        }
        out
    }

    #[must_use]
    pub fn positions(&self) -> &[[f64; 3]] { &self.pos }

    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] { &self.tris }

    pub fn to_trimesh(&self, name: &str) -> Result<TriMesh, PhysicsError> {
        let tid = TopoId::derive("xpbd_sheet", if name.is_empty() { "sheet" } else { name }, "surface").map_err(mesh_err)?;
        let mut mesh = TriMesh::default();
        for &[x, y, z] in &self.pos {
            if !v_is_finite([x, y, z]) { return Err(PhysicsError::NonFiniteValue { context: "sheet vertex" }); }
            let _idx = mesh.push_vertex(Vec3::new(x, y, z)).map_err(mesh_err)?;
        }
        for &tri in &self.tris { mesh.push_triangle(tri, tid).map_err(mesh_err)?; }
        Ok(mesh)
    }

    fn edge_strain(&self, c: &DistanceConstraint) -> f64 {
        if c.rest_len <= EPS { return 0.0; }
        let (Some(&pa), Some(&pb)) = (self.pos.get(c.a), self.pos.get(c.b)) else { return 0.0; };
        (v_norm(v_sub(pb, pa)) - c.rest_len).abs() / c.rest_len
    }

    fn predict(&mut self, g: [f64; 3], forces: &[[f64; 3]], h: f64, damp: f64) {
        for (i, ((p, pr), (v, &im))) in self.pos.iter_mut().zip(&mut self.prev).zip(self.vel.iter_mut().zip(&self.inv_m)).enumerate() {
            *pr = *p;
            if im <= 0.0 { *v = [0.0; 3]; continue; }
            *v = v_scale(v_add(*v, v_scale(v_add(g, v_scale(forces.get(i).copied().unwrap_or([0.0; 3]), im)), h)), damp);
            *p = v_add(*p, v_scale(*v, h));
        }
    }

    fn finish_velocities(&mut self, contacts: &[Option<ContactPoint>], inv_h: f64) {
        for (i, ((&p, &pr), (v, &im))) in self.pos.iter().zip(&self.prev).zip(self.vel.iter_mut().zip(&self.inv_m)).enumerate() {
            if im <= 0.0 { *v = [0.0; 3]; continue; }
            let mut vel = v_scale(v_sub(p, pr), inv_h);
            if let Some(Some(cp)) = contacts.get(i).copied() { vel = apply_friction(vel, cp, inv_h); }
            *v = vel;
        }
    }

    fn add_drag_forces(&self, w: &FluidDragField, nf: &NoiseField, t: f64, forces: &mut [[f64; 3]]) {
        let adv = v_add(v_scale(w.base_vel, -t), [0.0, 0.0, 0.1 * t]);
        for &[au, bu, cu] in &self.tris {
            let (Ok(a), Ok(b), Ok(c)) = (usize::try_from(au), usize::try_from(bu), usize::try_from(cu)) else { continue; };
            let (Some(&pa), Some(&pb), Some(&pc)) = (self.pos.get(a), self.pos.get(b), self.pos.get(c)) else { continue; };
            let (Some(&va), Some(&vb), Some(&vc)) = (self.vel.get(a), self.vel.get(b), self.vel.get(c)) else { continue; };
            let cr = v_cross(v_sub(pb, pa), v_sub(pc, pa));
            let a2 = v_norm(cr);
            if !a2.is_finite() || a2 <= EPS { continue; }
            let (area, n) = (0.5 * a2, v_scale(cr, 1.0 / a2));
            let [sx, sy, sz] = v_scale(v_add(v_scale(v_add(v_add(pa, pb), pc), 1.0 / 3.0), adv), w.spatial_scale);
            let turb = if w.turbulence > 0.0 { v_scale(nf.curl_3d(sx, sy, sz, CURL_EPS), w.turbulence) } else { [0.0; 3] };
            let v_rel = v_sub(v_add(w.base_vel, turb), v_scale(v_add(v_add(va, vb), vc), 1.0 / 3.0));
            let vn = v_dot(v_rel, n);
            let q = 0.5 * w.density * area;
            let share = v_scale(v_add(v_scale(n, q * w.cd_normal * vn.abs() * vn), v_scale(v_sub(v_rel, v_scale(n, vn)), q * w.cd_tangent * v_norm(v_rel))), 1.0 / 3.0);
            for idx in [a, b, c] { if let Some(s) = forces.get_mut(idx) { *s = v_add(*s, share); } }
        }
    }

    fn solve_constraints(&mut self, lambdas: &mut [f64], inv_h2: f64) {
        for (ci, c) in self.constraints.iter().enumerate() {
            let (Some(&wa), Some(&wb), Some(&pa), Some(&pb)) = (self.inv_m.get(c.a), self.inv_m.get(c.b), self.pos.get(c.a), self.pos.get(c.b)) else { continue; };
            let (delta, w_sum) = (v_sub(pb, pa), wa + wb);
            let (dist, alpha) = (v_norm(delta), c.compliance * inv_h2);
            let denom = w_sum + alpha;
            if !w_sum.is_finite() || w_sum <= 0.0 || !dist.is_finite() || dist <= EPS || !denom.is_finite() || denom <= 0.0 { continue; }
            let lp = lambdas.get(ci).copied().unwrap_or(0.0);
            let dl = (-(dist - c.rest_len) - alpha * lp) / denom;
            if let Some(slot) = lambdas.get_mut(ci) { *slot = lp + dl; }
            let grad = v_scale(delta, 1.0 / dist);
            if wa > 0.0 && let Some(s) = self.pos.get_mut(c.a) { *s = v_add(pa, v_scale(grad, -wa * dl)); }
            if wb > 0.0 && let Some(s) = self.pos.get_mut(c.b) { *s = v_add(pb, v_scale(grad, wb * dl)); }
        }
    }

    fn solve_colliders(&mut self, colliders: &[Collider], margin: f64, mut contacts: Option<&mut [Option<ContactPoint>]>) -> usize {
        let mut active = 0_usize;
        for (i, (pos_slot, &im)) in self.pos.iter_mut().zip(&self.inv_m).enumerate() {
            if im <= 0.0 { continue; }
            let mut p = *pos_slot;
            for col in colliders {
                if let Some(cp) = resolve_point_collider(p, margin, col) {
                    p = v_add(p, cp.push);
                    active = active.saturating_add(1);
                    if let Some(st) = contacts.as_deref_mut() && let Some(slot) = st.get_mut(i) && slot.is_none_or(|prev| cp.penetration > prev.penetration) { *slot = Some(cp); }
                }
            }
            *pos_slot = p;
        }
        active
    }
}

fn validate_step(cfg: &StepConfig, g: Option<&UniformAccelField>, w: Option<&FluidDragField>) -> Result<(), PhysicsError> {
    chk_pos(cfg.dt_s, "dt_s")?;
    chk(cfg.substeps > 0, "substeps", 0.0)?;
    chk(cfg.iterations > 0, "iterations", 0.0)?;
    chk_nn(cfg.damping, "damping")?;
    chk_nn(cfg.self_thickness, "self_thickness")?;
    if !cfg.time_s.is_finite() { return Err(PhysicsError::NonFiniteValue { context: "time_s" }); }
    if let Some(gf) = g && !v_is_finite(gf.accel) { return Err(PhysicsError::NonFiniteValue { context: "gravity" }); }
    if let Some(wf) = w {
        if !v_is_finite(wf.base_vel) { return Err(PhysicsError::NonFiniteValue { context: "wind" }); }
        chk_nn(wf.turbulence, "turbulence")?;
        chk_pos(wf.spatial_scale, "spatial_scale")?;
        chk_nn(wf.density, "density")?;
        chk_nn(wf.cd_normal, "cd_normal")?;
        chk_nn(wf.cd_tangent, "cd_tangent")?;
    }
    Ok(())
}

fn apply_friction(vel: [f64; 3], cp: ContactPoint, inv_h: f64) -> [f64; 3] {
    let vn = v_dot(vel, cp.normal);
    let vt = v_sub(vel, v_scale(cp.normal, vn));
    let vt_mag = v_norm(vt);
    let vt_out = if vt_mag > EPS { v_scale(vt, (vt_mag - cp.friction * cp.penetration * inv_h).max(0.0) / vt_mag) } else { [0.0; 3] };
    v_add(v_scale(cp.normal, vn.max(0.0)), vt_out)
}

#[cfg(test)]
mod tests {
    use std::fmt::Display;
    use crate::physics::collision::{Collider, v_norm, v_sub};
    use super::{DeformableSheet, FluidDragField, StepConfig, UniformAccelField};

    fn e_s(e: impl Display) -> String { e.to_string() }
    fn ok(c: bool, msg: &'static str) -> Result<(), String> { if c { Ok(()) } else { Err(msg.to_owned()) } }
    fn cfg(iterations: usize, damping: f64, self_thickness: f64) -> StepConfig { StepConfig { dt_s: 1.0 / 60.0, substeps: 4, iterations, damping, self_thickness, time_s: 0.0 } }
    fn avg_z(pts: &[[f64; 3]]) -> Result<f64, String> { let n = u32::try_from(pts.len()).map_err(e_s)?; ok(n > 0, "e")?; Ok(pts.iter().map(|&[_, _, z]| z).sum::<f64>() / f64::from(n)) }
    fn run(c: &mut DeformableSheet, steps: u32, sc: StepConfig, g: Option<&UniformAccelField>, w: Option<&FluidDragField>) -> Result<usize, String> {
        let mut mx = 0;
        for s in 0..steps { mx = mx.max(c.step(&StepConfig { time_s: f64::from(s) * sc.dt_s, ..sc }, g, w, &[]).map_err(e_s)?); }
        Ok(mx)
    }
    #[test]
    fn zero_g_suspended() -> Result<(), String> {
        let mut c = DeformableSheet::new_pinned_grid(2.0, 1.5, 6, 6, 1.0, 2).map_err(e_s)?;
        let z0 = avg_z(c.positions())?;
        ok(run(&mut c, 20, cfg(6, 0.5, 0.0), None, None)? == 0, "c")?;
        ok((avg_z(c.positions())? - z0).abs() < 1e-12 && c.peak_strain() < 1e-12, "z0")
    }
    #[test]
    fn earth_g_sag_and_pin_strain() -> Result<(), String> {
        let mut c = DeformableSheet::new_pinned_grid(2.0, 1.5, 8, 8, 2.0, 4).map_err(e_s)?;
        let (z0, g) = (avg_z(c.positions())?, UniformAccelField::default());
        let _n = run(&mut c, 30, cfg(8, 1.0, 0.005), Some(&g), None)?;
        let st = c.vertex_strains();
        ok(avg_z(c.positions())? < z0 && c.peak_strain() > 0.0, "sag")?;
        ok(st.first().copied().unwrap_or(0.0) > 0.0 && st.get(4).copied().unwrap_or(0.0) > 0.0, "pin")?;
        let m = c.to_trimesh("grid").map_err(e_s)?;
        ok(m.vertex_count() == c.positions().len() && m.triangle_count() == c.triangles().len(), "m")
    }
    #[test]
    fn sphere_blocks_penetration() -> Result<(), String> {
        let mut c = DeformableSheet::new_pinned_grid(1.6, 1.6, 8, 8, 1.5, 4).map_err(e_s)?;
        let (ctr, rad) = ([0.0, 0.22, 0.8], 0.30);
        let cols = [Collider::Sphere { center: ctr, radius: rad, friction: 0.3 }];
        let (g, sc, w) = (UniformAccelField::default(), cfg(8, 0.5, 0.01), FluidDragField { base_vel: [0.0, 8.0, 0.0], turbulence: 0.5, seed: 7, ..FluidDragField::default() });
        let mut mx = 0;
        for s in 0..35_u32 {
            mx = mx.max(c.step(&StepConfig { time_s: f64::from(s) * sc.dt_s, ..sc }, Some(&g), Some(&w), &cols).map_err(e_s)?);
            for &p in c.positions() { ok(v_norm(v_sub(p, ctr)) >= rad, "pen")?; }
        }
        ok(mx > 0, "hit")
    }
    #[test]
    fn wind_replay_bit_identical() -> Result<(), String> {
        let mut ca = DeformableSheet::new_pinned_grid(1.8, 1.4, 6, 6, 1.2, 3).map_err(e_s)?;
        let mut cb = DeformableSheet::new_pinned_grid(1.8, 1.4, 6, 6, 1.2, 3).map_err(e_s)?;
        let (g, sc, w) = (UniformAccelField::default(), cfg(6, 0.4, 0.005), FluidDragField { base_vel: [1.5, 4.0, 0.2], turbulence: 2.5, spatial_scale: 1.2, seed: 42, ..FluidDragField::default() });
        let (_a, _b) = (run(&mut ca, 15, sc, Some(&g), Some(&w))?, run(&mut cb, 15, sc, Some(&g), Some(&w))?);
        ok(ca.positions().len() == cb.positions().len(), "len")?;
        let mut my = 0.0_f64;
        for (&[ax, ay, az], &[bx, by, bz]) in ca.positions().iter().zip(cb.positions().iter()) {
            ok(ax.to_bits() == bx.to_bits() && ay.to_bits() == by.to_bits() && az.to_bits() == bz.to_bits(), "bit")?;
            my = my.max(ay.abs());
        }
        ok(my > 1e-4, "y")
    }
}
