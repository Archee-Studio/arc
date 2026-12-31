use std::collections::VecDeque;

use crate::physics::PhysicsError;

#[derive(Debug, Clone, PartialEq)]
pub struct CavityMesh {
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<[usize; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliceResult {
    pub level: f64,
    pub volume: f64,
    pub free_surface_area: f64,
    pub centroid: [f64; 3],
    pub hydrostatic_force: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct CavityPort {
    pub name: String,
    pub position: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct VoidConnectivityReport {
    pub components: usize,
    pub port_components: Vec<(String, Option<usize>)>,
    pub drain_dead_pool_volume: f64,
    pub trapped_air_volume: f64,
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm3(a: [f64; 3]) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2])]
}

fn usize_f64(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(0))
}

fn align_basis(gravity_dir: [f64; 3]) -> Result<[[f64; 3]; 3], PhysicsError> {
    for c in gravity_dir {
        if !c.is_finite() { return Err(PhysicsError::NonFiniteValue { context: "gravity_dir" }); }
    }
    let gn = norm3(gravity_dir);
    if gn <= 0.0 { return Err(PhysicsError::InvalidParameter { name: "gravity_dir", value: gn }); }
    let up = scale3(gravity_dir, -1.0 / gn);
    let seed = if up[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u_raw = cross3(seed, up);
    let un = norm3(u_raw);
    if un <= 0.0 { return Err(PhysicsError::InvalidParameter { name: "gravity_dir", value: un }); }
    let u = scale3(u_raw, 1.0 / un);
    Ok([u, cross3(up, u), up])
}

fn to_local(p: [f64; 3], b: [[f64; 3]; 3]) -> [f64; 3] {
    [dot3(p, b[0]), dot3(p, b[1]), dot3(p, b[2])]
}

fn to_world(p: [f64; 3], b: [[f64; 3]; 3]) -> [f64; 3] {
    [
        p[0] * b[0][0] + p[1] * b[1][0] + p[2] * b[2][0],
        p[0] * b[0][1] + p[1] * b[1][1] + p[2] * b[2][1],
        p[0] * b[0][2] + p[1] * b[1][2] + p[2] * b[2][2],
    ]
}

#[derive(Default)]
struct SliceAccum {
    vol: f64,
    cap_area: f64,
    mx: f64,
    my: f64,
    mz: f64,
    force_local: [f64; 3],
}

impl SliceAccum {
    fn add_tri(&mut self, a: [f64; 3], b: [f64; 3], c: [f64; 3], rho_g: f64) {
        let twice_n = cross3(sub3(b, a), sub3(c, a));
        let two_az = twice_n[2];
        let (wa, wb, wc) = (a[2], b[2], c[2]);
        let w_sum = wa + wb + wc;
        self.vol += (w_sum / 6.0) * two_az;
        let mxc = 2.0 * (a[0] * wa + b[0] * wb + c[0] * wc)
            + a[0] * (wb + wc) + b[0] * (wa + wc) + c[0] * (wa + wb);
        let myc = 2.0 * (a[1] * wa + b[1] * wb + c[1] * wc)
            + a[1] * (wb + wc) + b[1] * (wa + wc) + c[1] * (wa + wb);
        let mzc = wa * wa + wb * wb + wc * wc + wa * wb + wb * wc + wc * wa;
        self.mx += (mxc / 24.0) * two_az;
        self.my += (myc / 24.0) * two_az;
        self.mz += (mzc / 24.0) * two_az;
        let depth = -w_sum / 3.0;
        if depth > 0.0 {
            let s = 0.5 * rho_g * depth;
            self.force_local = add3(self.force_local, scale3(twice_n, s));
        }
    }

    fn add_cap(&mut self, p0: [f64; 3], p1: [f64; 3]) {
        self.cap_area += 0.5 * (p1[0] * p0[1] - p0[0] * p1[1]);
    }
}

fn eval_slice_local(local: &[[f64; 3]], faces: &[[usize; 3]], z0: f64, eps: f64, rho_g: f64) -> Result<SliceAccum, PhysicsError> {
    let mut acc = SliceAccum::default();
    let get_v = |idx: usize| -> Result<[f64; 3], PhysicsError> {
        let p = local.get(idx).copied().ok_or(PhysicsError::IndexOutOfBounds { index: idx, size: local.len() })?;
        let mut w = p[2] - z0;
        if w.abs() <= eps { w = if w >= 0.0 { eps } else { -eps }; }
        Ok([p[0], p[1], w])
    };
    for &f in faces {
        let (p0, p1, p2) = (get_v(f[0])?, get_v(f[1])?, get_v(f[2])?);
        let b0 = p0[2] < 0.0;
        let b1 = p1[2] < 0.0;
        let b2 = p2[2] < 0.0;
        let cnt = usize::from(b0) + usize::from(b1) + usize::from(b2);
        let pts = [p0, p1, p2];
        if cnt == 3 {
            acc.add_tri(p0, p1, p2, rho_g);
        } else if cnt == 1 {
            let i = if b0 { 0 } else if b1 { 1 } else { 2 };
            let (pi, pj, pk) = (
                pts.get(i).copied().unwrap_or(p0),
                pts.get((i + 1) % 3).copied().unwrap_or(p1),
                pts.get((i + 2) % 3).copied().unwrap_or(p2),
            );
            let q1 = lerp3(pi, pj, -pi[2] / (pj[2] - pi[2]));
            let q2 = lerp3(pk, pi, -pk[2] / (pi[2] - pk[2]));
            acc.add_tri(pi, q1, q2, rho_g);
            acc.add_cap(q1, q2);
        } else if cnt == 2 {
            let i = if !b0 { 0 } else if !b1 { 1 } else { 2 };
            let (pi, pj, pk) = (
                pts.get(i).copied().unwrap_or(p0),
                pts.get((i + 1) % 3).copied().unwrap_or(p1),
                pts.get((i + 2) % 3).copied().unwrap_or(p2),
            );
            let q1 = lerp3(pi, pj, -pi[2] / (pj[2] - pi[2]));
            let q2 = lerp3(pk, pi, -pk[2] / (pi[2] - pk[2]));
            acc.add_tri(pj, pk, q2, rho_g);
            acc.add_tri(pj, q2, q1, rho_g);
            acc.add_cap(q2, q1);
        }
    }
    Ok(acc)
}

fn closest_on_tri(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (sub3(b, a), sub3(c, a), sub3(p, a));
    let (d1, d2) = (dot3(ab, ap), dot3(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 { return a; }
    let bp = sub3(p, b);
    let (d3, d4) = (dot3(ab, bp), dot3(ac, bp));
    if d3 >= 0.0 && d4 <= d3 { return b; }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { return add3(a, scale3(ab, d1 / (d1 - d3))); }
    let cp = sub3(p, c);
    let (d5, d6) = (dot3(ab, cp), dot3(ac, cp));
    if d6 >= 0.0 && d5 <= d6 { return c; }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { return add3(a, scale3(ac, d2 / (d2 - d6))); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add3(b, scale3(sub3(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add3(a, add3(scale3(ab, vb * den), scale3(ac, vc * den)))
}

fn tri_solid_angle(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let (ra, rb, rc) = (sub3(a, p), sub3(b, p), sub3(c, p));
    let (la, lb, lc) = (norm3(ra), norm3(rb), norm3(rc));
    let num = dot3(ra, cross3(rb, rc));
    let den = la * lb * lc + dot3(ra, rb) * lc + dot3(rb, rc) * la + dot3(rc, ra) * lb;
    2.0 * num.atan2(den)
}

impl CavityMesh {
    fn vert(&self, i: usize) -> Result<[f64; 3], PhysicsError> {
        self.vertices.get(i).copied().ok_or(PhysicsError::IndexOutOfBounds { index: i, size: self.vertices.len() })
    }

    pub fn validate(&self) -> Result<(), PhysicsError> {
        if self.vertices.len() < 4 || self.faces.len() < 4 {
            return Err(PhysicsError::EmptyModel { context: "cavity requires >= 4 verts and faces" });
        }
        for &v in &self.vertices {
            for c in v {
                if !c.is_finite() { return Err(PhysicsError::NonFiniteValue { context: "cavity.vertices" }); }
            }
        }
        let vol = self.signed_volume()?;
        if vol <= 0.0 { return Err(PhysicsError::InvalidParameter { name: "cavity.signed_volume", value: vol }); }
        Ok(())
    }

    pub fn signed_volume(&self) -> Result<f64, PhysicsError> {
        let mut sum = 0.0_f64;
        for &f in &self.faces {
            sum += dot3(self.vert(f[0])?, cross3(self.vert(f[1])?, self.vert(f[2])?)) / 6.0;
        }
        if !sum.is_finite() { return Err(PhysicsError::NonFiniteValue { context: "cavity.signed_volume" }); }
        Ok(sum)
    }

    fn local_coords(&self, basis: [[f64; 3]; 3]) -> (Vec<[f64; 3]>, f64, f64) {
        let (mut z_min, mut z_max) = (f64::INFINITY, f64::NEG_INFINITY);
        let local = self.vertices.iter().map(|&v| {
            let lv = to_local(v, basis);
            z_min = z_min.min(lv[2]);
            z_max = z_max.max(lv[2]);
            lv
        }).collect();
        (local, z_min, z_max)
    }

    pub fn slice_below_level(
        &self, gravity_dir: [f64; 3], z0: f64, fluid_density: f64, gravity_mag: f64,
    ) -> Result<SliceResult, PhysicsError> {
        if !z0.is_finite() || !fluid_density.is_finite() || !gravity_mag.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "slice_below_level" });
        }
        if fluid_density < 0.0 || gravity_mag < 0.0 {
            return Err(PhysicsError::InvalidParameter { name: "fluid_or_g", value: fluid_density.min(gravity_mag) });
        }
        self.validate()?;
        let basis = align_basis(gravity_dir)?;
        let (local, z_min, z_max) = self.local_coords(basis);
        let eps = 1e-12 * (z_max - z_min).max(1e-12);
        let acc = eval_slice_local(&local, &self.faces, z0, eps, fluid_density * gravity_mag)?;
        let vol = acc.vol.max(0.0);
        let c_loc = if vol > 1e-30 { [acc.mx / acc.vol, acc.my / acc.vol, z0 + acc.mz / acc.vol] } else { [0.0, 0.0, z0] };
        Ok(SliceResult {
            level: z0,
            volume: vol,
            free_surface_area: acc.cap_area.max(0.0),
            centroid: to_world(c_loc, basis),
            hydrostatic_force: to_world(acc.force_local, basis),
        })
    }

    pub fn solve_level_for_volume(
        &self, gravity_dir: [f64; 3], target_volume: f64, fluid_density: f64, gravity_mag: f64,
    ) -> Result<SliceResult, PhysicsError> {
        if !target_volume.is_finite() || target_volume < 0.0 {
            return Err(PhysicsError::InvalidParameter { name: "target_volume", value: target_volume });
        }
        let total_vol = self.signed_volume()?;
        if target_volume > total_vol * (1.0 + 1e-9) {
            return Err(PhysicsError::InvalidParameter { name: "target_volume", value: target_volume });
        }
        let basis = align_basis(gravity_dir)?;
        let (local, mut lo, mut hi) = self.local_coords(basis);
        let span = (hi - lo).max(1e-12);
        let eps = 1e-12 * span;
        let rho_g = fluid_density * gravity_mag;
        let target = target_volume.min(total_vol);
        let mut z = 0.5 * (lo + hi);
        let v_tol = 1e-12 * total_vol.max(1e-18);
        let z_tol = 1e-12 * span;
        for _ in 0..80 {
            let acc = eval_slice_local(&local, &self.faces, z, eps, rho_g)?;
            let err = acc.vol - target;
            if err.abs() <= v_tol || (hi - lo) <= z_tol {
                return self.slice_below_level(gravity_dir, z, fluid_density, gravity_mag);
            }
            if err < 0.0 { lo = z; } else { hi = z; }
            let cand = if acc.cap_area > 1e-30 { z - err / acc.cap_area } else { 0.5 * (lo + hi) };
            z = if cand > lo && cand < hi { cand } else { 0.5 * (lo + hi) };
        }
        self.slice_below_level(gravity_dir, z, fluid_density, gravity_mag)
    }

    pub fn signed_distance_inside(&self, p: [f64; 3]) -> Result<f64, PhysicsError> {
        let (mut omega, mut min_d2) = (0.0_f64, f64::INFINITY);
        for &f in &self.faces {
            let (a, b, c) = (self.vert(f[0])?, self.vert(f[1])?, self.vert(f[2])?);
            omega += tri_solid_angle(p, a, b, c);
            let d = sub3(p, closest_on_tri(p, a, b, c));
            min_d2 = min_d2.min(dot3(d, d));
        }
        let dist = min_d2.sqrt();
        Ok(if omega.abs() > 2.0 * std::f64::consts::PI { dist } else { -dist })
    }

    pub fn analyze_void_connectivity(
        &self, gravity_dir: [f64; 3], grid_res: [usize; 3], min_clearance: f64,
        drain_level: f64, vent_level: f64, ports: &[CavityPort],
    ) -> Result<VoidConnectivityReport, PhysicsError> {
        self.validate()?;
        let [nx, ny, nz] = grid_res;
        if nx == 0 || ny == 0 || nz == 0 {
            return Err(PhysicsError::InvalidParameter { name: "grid_res", value: 0.0 });
        }
        let basis = align_basis(gravity_dir)?;
        let (mut mn, mut mx) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &v in &self.vertices {
            mn = [mn[0].min(v[0]), mn[1].min(v[1]), mn[2].min(v[2])];
            mx = [mx[0].max(v[0]), mx[1].max(v[1]), mx[2].max(v[2])];
        }
        let (dx, dy, dz) = ((mx[0] - mn[0]) / usize_f64(nx), (mx[1] - mn[1]) / usize_f64(ny), (mx[2] - mn[2]) / usize_f64(nz));
        let total = nx.saturating_mul(ny).saturating_mul(nz);
        let mut void_mask = vec![false; total];
        let mut heights = vec![0.0_f64; total];
        let cell_pos = |ix: usize, iy: usize, iz: usize| {
            [mn[0] + (usize_f64(ix) + 0.5) * dx, mn[1] + (usize_f64(iy) + 0.5) * dy, mn[2] + (usize_f64(iz) + 0.5) * dz]
        };
        let idx = |ix: usize, iy: usize, iz: usize| ix + iy * nx + iz * nx * ny;
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let p = cell_pos(ix, iy, iz);
                    let k = idx(ix, iy, iz);
                    if let Some(m) = void_mask.get_mut(k) { *m = self.signed_distance_inside(p)? > min_clearance; }
                    if let Some(h) = heights.get_mut(k) { *h = dot3(p, basis[2]); }
                }
            }
        }
        let mut comp = vec![None::<usize>; total];
        let mut n_comp = 0_usize;
        let mut q = VecDeque::new();
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let start = idx(ix, iy, iz);
                    if !void_mask.get(start).copied().unwrap_or(false) || comp.get(start).copied().flatten().is_some() { continue; }
                    if let Some(c) = comp.get_mut(start) { *c = Some(n_comp); }
                    q.push_back((ix, iy, iz));
                    while let Some((cx, cy, cz)) = q.pop_front() {
                        let nbrs = [
                            (cx.checked_sub(1), Some(cy), Some(cz)),
                            ((cx + 1 < nx).then_some(cx + 1), Some(cy), Some(cz)),
                            (Some(cx), cy.checked_sub(1), Some(cz)),
                            (Some(cx), (cy + 1 < ny).then_some(cy + 1), Some(cz)),
                            (Some(cx), Some(cy), cz.checked_sub(1)),
                            (Some(cx), Some(cy), (cz + 1 < nz).then_some(cz + 1)),
                        ];
                        for (ox, oy, oz) in nbrs {
                            if let (Some(ax), Some(ay), Some(az)) = (ox, oy, oz) {
                                let nk = idx(ax, ay, az);
                                if void_mask.get(nk).copied().unwrap_or(false) && comp.get(nk).copied().flatten().is_none() {
                                    if let Some(c) = comp.get_mut(nk) { *c = Some(n_comp); }
                                    q.push_back((ax, ay, az));
                                }
                            }
                        }
                    }
                    n_comp += 1;
                }
            }
        }
        let port_components: Vec<(String, Option<usize>)> = ports.iter().map(|port| {
            let mut best: Option<(f64, usize)> = None;
            for iz in 0..nz {
                for iy in 0..ny {
                    for ix in 0..nx {
                        if let Some(cid) = comp.get(idx(ix, iy, iz)).copied().flatten() {
                            let d = norm3(sub3(cell_pos(ix, iy, iz), port.position));
                            if best.is_none_or(|(bd, _)| d < bd) { best = Some((d, cid)); }
                        }
                    }
                }
            }
            (port.name.clone(), best.map(|(_, cid)| cid))
        }).collect();
        let drain_dead_pool_volume = self.slice_below_level(gravity_dir, drain_level, 0.0, 0.0)?.volume;
        let vent_comps: Vec<usize> = port_components.iter().filter(|(n, _)| {
            let l = n.to_ascii_lowercase();
            l.contains("vent") || l.contains("breather")
        }).filter_map(|(_, c)| *c).collect();
        let voxel_vol = dx * dy * dz;
        let mut trapped_air_volume = 0.0_f64;
        for (k, &v) in void_mask.iter().enumerate() {
            if v && heights.get(k).copied().unwrap_or(0.0) > vent_level {
                let vented = comp.get(k).copied().flatten().is_some_and(|c| vent_comps.contains(&c));
                if !vented { trapped_air_volume += voxel_vol; }
            }
        }
        if vent_comps.is_empty() {
            trapped_air_volume = (self.signed_volume()? - self.slice_below_level(gravity_dir, vent_level, 0.0, 0.0)?.volume).max(0.0);
        }
        Ok(VoidConnectivityReport { components: n_comp, port_components, drain_dead_pool_volume, trapped_air_volume })
    }
}
