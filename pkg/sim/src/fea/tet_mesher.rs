use arc_geom::Vec3;
use arc_mesh::TriMesh;

use crate::calculix::{ElasticMaterial, TetMesh3D};
use crate::error::SimError;

const MAX_TOTAL_CELLS: usize = 1024;
const RAY_JITTER_X: f64 = 1.13e-9;
const RAY_JITTER_Y: f64 = 1.79e-9;
const BARY_DENOM_EPS: f64 = 1e-18;

#[derive(Debug, Clone, PartialEq)]
pub struct ConformingTetResult {
    pub mesh: TetMesh3D,
    pub tet_count: usize,
    pub node_count: usize,
    pub min_tet_volume: f64,
    pub max_tet_aspect_ratio: f64,
    pub inverted_tets: usize,
    pub grid_dims: [usize; 3],
}

pub(crate) struct VoxelGridMap {
    pub(crate) bmin: Vec3,
    pub(crate) step: [f64; 3],
    pub(crate) dims: [usize; 3],
    pub(crate) occupied: Vec<bool>,
    pub(crate) corner_to_node: Vec<Option<usize>>,
}

impl VoxelGridMap {
    pub(crate) fn cell_idx(&self, ix: usize, iy: usize, iz: usize) -> usize {
        let [nx, ny, _] = self.dims;
        ix + iy * nx + iz * nx * ny
    }

    pub(crate) fn corner_idx(&self, gx: usize, gy: usize, gz: usize) -> usize {
        let [nx, ny, _] = self.dims;
        gx + gy * (nx + 1) + gz * (nx + 1) * (ny + 1)
    }
}

pub(crate) fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

pub(crate) fn usize_to_f64(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::from(u32::MAX), f64::from)
}

pub(crate) fn f64_to_usize_clamped(v: f64, max_val: usize) -> usize {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    let max_u32 = u32::try_from(max_val).unwrap_or(u32::MAX);
    if v >= f64::from(max_u32) {
        return max_val;
    }
    let (mut lo, mut hi) = (0_u32, max_u32);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if f64::from(mid) <= v {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    usize::try_from(lo).unwrap_or(max_val)
}

pub(crate) fn sub3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ax - bx, ay - by, az - bz]
}

pub(crate) fn cross3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

pub(crate) fn dot3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ax * bx + ay * by + az * bz
}

fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

fn tet_signed_vol(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]) -> f64 {
    dot3(cross3(sub3(p1, p0), sub3(p2, p0)), sub3(p3, p0)) / 6.0
}

fn tet_aspect_ratio(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], vol: f64) -> f64 {
    let (e01, e02, e03) = (sub3(p1, p0), sub3(p2, p0), sub3(p3, p0));
    let (e12, e13, e23) = (sub3(p2, p1), sub3(p3, p1), sub3(p3, p2));
    let max_edge = [e01, e02, e03, e12, e13, e23].into_iter().map(norm3).fold(0.0_f64, f64::max);
    let area_sum = 0.5
        * (norm3(cross3(e01, e02))
            + norm3(cross3(e01, e03))
            + norm3(cross3(e02, e03))
            + norm3(cross3(e12, e13)));
    if area_sum <= 1e-30 || vol <= 1e-30 {
        return 1e6;
    }
    (max_edge / (2.0 * 6.0_f64.sqrt() * (3.0 * vol / area_sum))).max(1.0)
}

fn choose_grid_dims(ext: Vec3, max_axis_cells: usize) -> [usize; 3] {
    let cap = max_axis_cells.clamp(2, 16);
    let max_ext = ext.x.max(ext.y).max(ext.z).max(1e-12);
    let cap_f = usize_to_f64(cap);
    let [mut nx, mut ny, mut nz] = [
        f64_to_usize_clamped(((ext.x / max_ext) * cap_f).round(), cap).max(1),
        f64_to_usize_clamped(((ext.y / max_ext) * cap_f).round(), cap).max(1),
        f64_to_usize_clamped(((ext.z / max_ext) * cap_f).round(), cap).max(1),
    ];
    while nx.saturating_mul(ny).saturating_mul(nz) > MAX_TOTAL_CELLS {
        if nx >= ny && nx >= nz && nx > 1 {
            nx -= 1;
        } else if ny >= nz && ny > 1 {
            ny -= 1;
        } else if nz > 1 {
            nz -= 1;
        } else {
            break;
        }
    }
    [nx, ny, nz]
}

fn z_ray_tri_hit(px: f64, py: f64, [a, b, c]: [Vec3; 3]) -> Option<f64> {
    let (v0x, v0y, v1x, v1y) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let denom = v0x * v1y - v0y * v1x;
    if denom.abs() <= BARY_DENOM_EPS {
        return None;
    }
    let (dx, dy) = (px - a.x, py - a.y);
    let u = (dx * v1y - dy * v1x) / denom;
    let v = (v0x * dy - v0y * dx) / denom;
    if u >= 0.0 && v >= 0.0 && (u + v) <= 1.0 {
        Some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
    } else {
        None
    }
}

fn voxelize_surface(
    tris: &[[Vec3; 3]],
    bmin: Vec3,
    [dx, dy, dz]: [f64; 3],
    [nx, ny, nz]: [usize; 3],
) -> (Vec<bool>, usize) {
    let mut xy_buckets: Vec<Vec<usize>> = vec![Vec::new(); nx * ny];
    let (pad_x, pad_y) = (dx * 1e-6 + RAY_JITTER_X * 4.0, dy * 1e-6 + RAY_JITTER_Y * 4.0);
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        let ix0 = f64_to_usize_clamped((a.x.min(b.x).min(c.x) - pad_x - bmin.x) / dx, nx - 1);
        let ix1 = f64_to_usize_clamped((a.x.max(b.x).max(c.x) + pad_x - bmin.x) / dx, nx - 1);
        let iy0 = f64_to_usize_clamped((a.y.min(b.y).min(c.y) - pad_y - bmin.y) / dy, ny - 1);
        let iy1 = f64_to_usize_clamped((a.y.max(b.y).max(c.y) + pad_y - bmin.y) / dy, ny - 1);
        for iy in iy0..=iy1 {
            for ix in ix0..=ix1 {
                if let Some(bucket) = xy_buckets.get_mut(iy * nx + ix) {
                    bucket.push(ti);
                }
            }
        }
    }
    let mut occupied = vec![false; nx * ny * nz];
    let mut count = 0_usize;
    let mut z_hits = Vec::new();
    for iy in 0..ny {
        let py = bmin.y + (usize_to_f64(iy) + 0.5) * dy + RAY_JITTER_Y;
        for ix in 0..nx {
            let px = bmin.x + (usize_to_f64(ix) + 0.5) * dx + RAY_JITTER_X;
            z_hits.clear();
            if let Some(bucket) = xy_buckets.get(iy * nx + ix) {
                for &ti in bucket {
                    if let Some(&tri) = tris.get(ti)
                        && let Some(zh) = z_ray_tri_hit(px, py, tri)
                    {
                        z_hits.push(zh);
                    }
                }
            }
            if z_hits.is_empty() {
                continue;
            }
            for iz in 0..nz {
                let cz = bmin.z + (usize_to_f64(iz) + 0.5) * dz;
                if z_hits.iter().filter(|&&zh| zh > cz).count() % 2 == 1
                    && let Some(slot) = occupied.get_mut(ix + iy * nx + iz * nx * ny)
                {
                    *slot = true;
                    count += 1;
                }
            }
        }
    }
    if count == 0 {
        for &[a, b, c] in tris {
            let cent = (a + b + c).scale(1.0 / 3.0);
            let ix = f64_to_usize_clamped((cent.x - bmin.x) / dx, nx - 1);
            let iy = f64_to_usize_clamped((cent.y - bmin.y) / dy, ny - 1);
            let iz = f64_to_usize_clamped((cent.z - bmin.z) / dz, nz - 1);
            if let Some(slot) = occupied.get_mut(ix + iy * nx + iz * nx * ny)
                && !*slot
            {
                *slot = true;
                count += 1;
            }
        }
    }
    (occupied, count)
}

pub(crate) fn build_conforming_tet_mesh_with_grid(
    surface: &TriMesh,
    max_axis_cells: usize,
) -> Result<(ConformingTetResult, VoxelGridMap), SimError> {
    let aabb = surface
        .aabb()
        .map_err(|e| invalid("surface", format!("invalid surface mesh: {e}")))?;
    let ext_raw = aabb.extents();
    let max_ext = ext_raw.x.max(ext_raw.y).max(ext_raw.z);
    if !max_ext.is_finite() || max_ext <= 1e-12 {
        return Err(invalid("surface", "degenerate zero-size surface mesh".to_owned()));
    }
    let min_axis = (max_ext * 1e-3).max(1e-6);
    let pad = |lo: f64, hi: f64| -> (f64, f64) {
        if hi - lo < min_axis {
            let mid = 0.5 * (lo + hi);
            (mid - 0.5 * min_axis, mid + 0.5 * min_axis)
        } else {
            (lo, hi)
        }
    };
    let ((min_x, max_x), (min_y, max_y), (min_z, max_z)) = (
        pad(aabb.min.x, aabb.max.x),
        pad(aabb.min.y, aabb.max.y),
        pad(aabb.min.z, aabb.max.z),
    );
    let bmin = Vec3::new(min_x, min_y, min_z);
    let ext = Vec3::new(max_x - min_x, max_y - min_y, max_z - min_z);
    let dims = choose_grid_dims(ext, max_axis_cells);
    let [nx, ny, nz] = dims;
    let step = [
        ext.x / usize_to_f64(nx),
        ext.y / usize_to_f64(ny),
        ext.z / usize_to_f64(nz),
    ];
    let [dx, dy, dz] = step;

    let mut tris = Vec::with_capacity(surface.triangle_count());
    for ti in 0..surface.triangle_count() {
        if let Ok((pts, _tag)) = surface.triangle(ti) {
            tris.push(pts);
        }
    }
    if tris.is_empty() {
        return Err(invalid("surface", "surface mesh has no valid triangles".to_owned()));
    }

    let (occupied, occupied_count) = voxelize_surface(&tris, bmin, step, dims);
    if occupied_count == 0 {
        return Err(invalid("surface", "failed to occupy any tetrahedron cells".to_owned()));
    }

    let (sx, sy) = (nx + 1, ny + 1);
    let mut corner_to_node: Vec<Option<usize>> = vec![None; sx * sy * (nz + 1)];
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut tets: Vec<[usize; 4]> = Vec::with_capacity(occupied_count * 5);

    {
        let mut get_node = |gx: usize, gy: usize, gz: usize| -> Result<usize, SimError> {
            let slot = corner_to_node
                .get_mut(gx + gy * sx + gz * sx * sy)
                .ok_or_else(|| invalid("grid", "corner index out of bounds".to_owned()))?;
            if let Some(existing) = *slot {
                return Ok(existing);
            }
            let id = nodes.len();
            nodes.push([
                bmin.x + usize_to_f64(gx) * dx,
                bmin.y + usize_to_f64(gy) * dy,
                bmin.z + usize_to_f64(gz) * dz,
            ]);
            *slot = Some(id);
            Ok(id)
        };

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    if !occupied.get(ix + iy * nx + iz * nx * ny).copied().unwrap_or(false) {
                        continue;
                    }
                    let (v000, v100) = (get_node(ix, iy, iz)?, get_node(ix + 1, iy, iz)?);
                    let (v110, v010) = (get_node(ix + 1, iy + 1, iz)?, get_node(ix, iy + 1, iz)?);
                    let (v001, v101) = (get_node(ix, iy, iz + 1)?, get_node(ix + 1, iy, iz + 1)?);
                    let (v111, v011) =
                        (get_node(ix + 1, iy + 1, iz + 1)?, get_node(ix, iy + 1, iz + 1)?);
                    let cell = if (ix + iy + iz) % 2 == 0 {
                        [
                            [v000, v100, v010, v001],
                            [v100, v110, v010, v111],
                            [v100, v111, v001, v101],
                            [v010, v011, v001, v111],
                            [v100, v111, v010, v001],
                        ]
                    } else {
                        [
                            [v100, v110, v000, v101],
                            [v010, v000, v110, v011],
                            [v001, v011, v101, v000],
                            [v111, v101, v011, v110],
                            [v000, v110, v011, v101],
                        ]
                    };
                    tets.extend_from_slice(&cell);
                }
            }
        }
    }

    for tet in &mut tets {
        let [i0, i1, i2, i3] = *tet;
        let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) =
            (nodes.get(i0), nodes.get(i1), nodes.get(i2), nodes.get(i3))
        else {
            return Err(invalid("mesh.tets", "tet corner missing".to_owned()));
        };
        if tet_signed_vol(p0, p1, p2, p3) < 0.0 {
            tet.swap(1, 2);
        }
    }

    let (mut min_tet_volume, mut max_tet_aspect_ratio, mut inverted_tets) =
        (f64::INFINITY, 0.0_f64, 0_usize);
    for &[i0, i1, i2, i3] in &tets {
        let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) =
            (nodes.get(i0), nodes.get(i1), nodes.get(i2), nodes.get(i3))
        else {
            return Err(invalid("mesh.tets", "tet node out of bounds".to_owned()));
        };
        let vol = tet_signed_vol(p0, p1, p2, p3);
        if vol <= 0.0 {
            inverted_tets += 1;
        } else {
            min_tet_volume = min_tet_volume.min(vol);
            max_tet_aspect_ratio = max_tet_aspect_ratio.max(tet_aspect_ratio(p0, p1, p2, p3, vol));
        }
    }
    if !min_tet_volume.is_finite() {
        min_tet_volume = 0.0;
    }

    let (node_count, tet_count) = (nodes.len(), tets.len());
    let mesh = TetMesh3D { nodes, tets };
    mesh.validate()?;
    let result = ConformingTetResult {
        mesh,
        tet_count,
        node_count,
        min_tet_volume,
        max_tet_aspect_ratio,
        inverted_tets,
        grid_dims: dims,
    };
    let grid = VoxelGridMap { bmin, step, dims, occupied, corner_to_node };
    Ok((result, grid))
}

pub fn build_conforming_tet_mesh(
    surface: &TriMesh,
    max_axis_cells: usize,
) -> Result<ConformingTetResult, SimError> {
    let (res, _grid) = build_conforming_tet_mesh_with_grid(surface, max_axis_cells)?;
    Ok(res)
}

fn mat(name: &str, e: f64, nu: f64, yield_pa: f64, rho: f64) -> ElasticMaterial {
    ElasticMaterial {
        name: name.to_owned(),
        youngs_modulus_pa: e,
        poisson_ratio: nu,
        yield_strength_pa: yield_pa,
        density_kg_m3: rho,
    }
}

#[must_use]
pub fn engineering_elastic_material(raw: &str) -> ElasticMaterial {
    let s = raw.trim().to_ascii_lowercase();
    let is_ti = s.contains("titanium")
        || s == "ti"
        || s.starts_with("ti-")
        || s.starts_with("ti_")
        || s.starts_with("ti ")
        || s.contains(" ti");
    if s.contains("gx15") || s.contains("cast iron") || s.contains("cast_iron") || s.contains("cast-iron") {
        mat("GX15_Cast_Iron", 110e9, 0.26, 150e6, 7200.0)
    } else if s.contains("cusn") || s.contains("bronze") || s.contains("brass") {
        mat("CuSn_Bronze", 110e9, 0.34, 140e6, 8800.0)
    } else if s.contains("ct3") {
        mat("CT3_Steel", 205e9, 0.29, 235e6, 7850.0)
    } else if s.contains("rubber") || s.contains("nbr") {
        mat("NBR_Rubber", 50e6, 0.45, 15e6, 1150.0)
    } else if s.contains("alum") || s.contains("6061") || s.contains("7075") {
        mat("Al_6061", 69e9, 0.33, 276e6, 2700.0)
    } else if is_ti {
        mat("Ti_6Al_4V", 114e9, 0.34, 880e6, 4430.0)
    } else {
        mat("C45_Steel", 205e9, 0.29, 360e6, 7850.0)
    }
}

#[cfg(test)]
mod tests {
    use arc_geom::{TopoId, Vec3};
    use arc_mesh::TriMesh;

    use super::{build_conforming_tet_mesh, engineering_elastic_material};

    fn make_hollow_box_mesh() -> TriMesh {
        let mut mesh = TriMesh::default();
        let tag = TopoId::from_bytes([0_u8; 32]);
        for (x, y, z) in [
            (0.0, 0.0, 0.0), (0.10, 0.0, 0.0), (0.10, 0.10, 0.0), (0.0, 0.10, 0.0),
            (0.0, 0.0, 0.04), (0.10, 0.0, 0.04), (0.10, 0.10, 0.04), (0.0, 0.10, 0.04),
            (0.03, 0.03, 0.0), (0.07, 0.03, 0.0), (0.07, 0.07, 0.0), (0.03, 0.07, 0.0),
            (0.03, 0.03, 0.04), (0.07, 0.03, 0.04), (0.07, 0.07, 0.04), (0.03, 0.07, 0.04),
        ] {
            let _ok = mesh.push_vertex(Vec3::new(x, y, z));
        }
        for tri in [
            [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5],
            [3, 7, 6], [3, 6, 2], [0, 4, 7], [0, 7, 3],
            [8, 12, 13], [8, 13, 9], [9, 13, 14], [9, 14, 10],
            [10, 14, 15], [10, 15, 11], [11, 15, 12], [11, 12, 8],
            [4, 5, 13], [4, 13, 12], [5, 6, 14], [5, 14, 13],
            [6, 7, 15], [6, 15, 14], [7, 4, 12], [7, 12, 15],
            [0, 9, 1], [0, 8, 9], [1, 10, 2], [1, 9, 10],
            [2, 11, 3], [2, 10, 11], [3, 8, 0], [3, 11, 8],
        ] {
            let _ok = mesh.push_triangle(tri, tag);
        }
        mesh
    }

    #[test]
    fn hollow_box_excludes_interior_bore_and_zero_inversions() {
        let mesh = make_hollow_box_mesh();
        let res = build_conforming_tet_mesh(&mesh, 10);
        assert!(res.is_ok(), "unexpected error: {res:?}");
        let Ok(out) = res else { return };
        assert_eq!(out.inverted_tets, 0);
        assert!(out.min_tet_volume > 0.0 && out.tet_count > 0);
        let [nx, ny, nz] = out.grid_dims;
        assert!(out.tet_count < nx * ny * nz * 5);
        for tet in &out.mesh.tets {
            let (mut cx, mut cy) = (0.0_f64, 0.0_f64);
            for &ni in tet {
                if let Some(&[px, py, _]) = out.mesh.nodes.get(ni) {
                    cx += 0.25 * px;
                    cy += 0.25 * py;
                }
            }
            let in_bore = (0.032..=0.068).contains(&cx) && (0.032..=0.068).contains(&cy);
            assert!(!in_bore, "tet centroid ({cx}, {cy}) fell inside bore");
        }
    }

    #[test]
    fn engineering_materials_lookup_covers_catalog() {
        assert!((engineering_elastic_material("GX15 cast iron").yield_strength_pa - 150e6).abs() < 1.0);
        assert!((engineering_elastic_material("CuSn10 bronze").poisson_ratio - 0.34).abs() < 1e-9);
        assert!((engineering_elastic_material("CT3").yield_strength_pa - 235e6).abs() < 1.0);
        assert!((engineering_elastic_material("NBR rubber").youngs_modulus_pa - 50e6).abs() < 1.0);
        assert!((engineering_elastic_material("Al 6061-T6").density_kg_m3 - 2700.0).abs() < 1.0);
        assert!((engineering_elastic_material("Ti-6Al-4V").yield_strength_pa - 880e6).abs() < 1.0);
    }
}
