use std::collections::HashMap;

use super::{
    BoundaryFace, DirichletBc, DofAxis, FaceTraction, HexSplitMode, MeshQuality, TetError, TetMesh,
};

#[inline]
#[must_use]
pub(crate) fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
#[must_use]
pub(crate) fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
#[must_use]
pub(crate) fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
#[must_use]
pub(crate) fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

#[inline]
#[must_use]
pub fn signed_volume(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]) -> f64 {
    dot3(sub3(p1, p0), cross3(sub3(p2, p0), sub3(p3, p0))) / 6.0
}

#[inline]
fn orient_tet(nodes: &[[f64; 3]], mut elem: [usize; 4]) -> [usize; 4] {
    if let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) = (
        nodes.get(elem[0]),
        nodes.get(elem[1]),
        nodes.get(elem[2]),
        nodes.get(elem[3]),
    ) && signed_volume(p0, p1, p2, p3) < 0.0
    {
        elem.swap(2, 3);
    }
    elem
}

fn grid_index(nx: usize, ny: usize, i: usize, j: usize, k: usize) -> usize {
    (k * (ny + 1) + j) * (nx + 1) + i
}

fn check_dims(dims: [usize; 3]) -> Result<(usize, usize, usize), TetError> {
    let [nx, ny, nz] = dims;
    if nx == 0 || ny == 0 || nz == 0 {
        return Err(TetError::ZeroDimension);
    }
    Ok((nx, ny, nz))
}

fn check_size(size: [f64; 3]) -> Result<(), TetError> {
    if size.iter().any(|&v| !v.is_finite() || v <= 0.0) {
        return Err(TetError::InvalidDomain(
            "dimensions must be finite and positive",
        ));
    }
    Ok(())
}

fn emit_hex_tets(
    nodes: &[[f64; 3]],
    c: [usize; 8],
    parity: usize,
    mode: HexSplitMode,
    out: &mut Vec<[usize; 4]>,
) {
    let [c000, c100, c110, c010, c001, c101, c111, c011] = c;
    match mode {
        HexSplitMode::FiveTet => {
            let raw = if parity == 0 {
                [
                    [c000, c110, c011, c101],
                    [c100, c110, c000, c101],
                    [c010, c000, c110, c011],
                    [c001, c101, c000, c011],
                    [c111, c011, c110, c101],
                ]
            } else {
                [
                    [c100, c010, c001, c111],
                    [c000, c100, c010, c001],
                    [c110, c010, c100, c111],
                    [c101, c001, c100, c111],
                    [c011, c010, c001, c111],
                ]
            };
            for tet in raw {
                out.push(orient_tet(nodes, tet));
            }
        }
        HexSplitMode::SixTet => {
            let raw = [
                [c000, c100, c110, c111],
                [c000, c100, c101, c111],
                [c000, c010, c110, c111],
                [c000, c010, c011, c111],
                [c000, c001, c101, c111],
                [c000, c001, c011, c111],
            ];
            for tet in raw {
                out.push(orient_tet(nodes, tet));
            }
        }
    }
}

fn compact_mesh(all_nodes: &[[f64; 3]], raw_elems: &[[usize; 4]]) -> Result<TetMesh, TetError> {
    if raw_elems.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    let mut remap = vec![usize::MAX; all_nodes.len()];
    let mut nodes = Vec::new();
    let mut elements = Vec::with_capacity(raw_elems.len());
    for &elem in raw_elems {
        let mut mapped = [0usize; 4];
        for (dst, src) in mapped.iter_mut().zip(elem) {
            let slot = remap.get_mut(src).ok_or(TetError::InvalidNodeIndex {
                element: elements.len(),
                node: src,
                node_count: all_nodes.len(),
            })?;
            if *slot == usize::MAX {
                let pt = *all_nodes.get(src).ok_or(TetError::InvalidNodeIndex {
                    element: elements.len(),
                    node: src,
                    node_count: all_nodes.len(),
                })?;
                *slot = nodes.len();
                nodes.push(pt);
            }
            *dst = *slot;
        }
        elements.push(mapped);
    }
    Ok(TetMesh { nodes, elements })
}

fn to_f64(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(u32::MAX))
}

pub fn voxelize_sdf(
    origin: [f64; 3],
    size: [f64; 3],
    dims: [usize; 3],
    mode: HexSplitMode,
    inside: impl Fn([f64; 3]) -> bool,
) -> Result<TetMesh, TetError> {
    let (nx, ny, nz) = check_dims(dims)?;
    check_size(size)?;
    if origin.iter().any(|v| !v.is_finite()) {
        return Err(TetError::InvalidDomain("origin must be finite"));
    }
    let dx = size[0] / to_f64(nx);
    let dy = size[1] / to_f64(ny);
    let dz = size[2] / to_f64(nz);
    let n_grid = (nx + 1)
        .checked_mul(ny + 1)
        .and_then(|v| v.checked_mul(nz + 1))
        .ok_or(TetError::InvalidDomain("voxel grid overflows usize"))?;
    let mut all_nodes = Vec::with_capacity(n_grid);
    for k in 0..=nz {
        let z = origin[2] + to_f64(k) * dz;
        for j in 0..=ny {
            let y = origin[1] + to_f64(j) * dy;
            for i in 0..=nx {
                all_nodes.push([origin[0] + to_f64(i) * dx, y, z]);
            }
        }
    }
    let mut raw_elems = Vec::new();
    for k in 0..nz {
        let cz = origin[2] + (to_f64(k) + 0.5) * dz;
        for j in 0..ny {
            let cy = origin[1] + (to_f64(j) + 0.5) * dy;
            for i in 0..nx {
                let cx = origin[0] + (to_f64(i) + 0.5) * dx;
                if inside([cx, cy, cz]) {
                    let corners = [
                        grid_index(nx, ny, i, j, k),
                        grid_index(nx, ny, i + 1, j, k),
                        grid_index(nx, ny, i + 1, j + 1, k),
                        grid_index(nx, ny, i, j + 1, k),
                        grid_index(nx, ny, i, j, k + 1),
                        grid_index(nx, ny, i + 1, j, k + 1),
                        grid_index(nx, ny, i + 1, j + 1, k + 1),
                        grid_index(nx, ny, i, j + 1, k + 1),
                    ];
                    emit_hex_tets(&all_nodes, corners, (i + j + k) & 1, mode, &mut raw_elems);
                }
            }
        }
    }
    compact_mesh(&all_nodes, &raw_elems)
}

pub fn generate_box(
    size: [f64; 3],
    dims: [usize; 3],
    mode: HexSplitMode,
) -> Result<TetMesh, TetError> {
    voxelize_sdf([0.0, 0.0, 0.0], size, dims, mode, |_| true)
}

pub fn generate_plate_with_hole(
    length: f64,
    width: f64,
    thickness: f64,
    hole_radius: f64,
    dims: [usize; 3],
    mode: HexSplitMode,
) -> Result<TetMesh, TetError> {
    check_size([length, width, thickness])?;
    if !hole_radius.is_finite() || hole_radius <= 0.0 || 2.0 * hole_radius >= length.min(width) {
        return Err(TetError::InvalidDomain(
            "hole radius must be positive and smaller than half plate width",
        ));
    }
    let r2 = hole_radius * hole_radius;
    voxelize_sdf(
        [-0.5 * length, -0.5 * width, -0.5 * thickness],
        [length, width, thickness],
        dims,
        mode,
        |[x, y, _z]| x * x + y * y > r2,
    )
}

pub fn generate_clevis(
    length: f64,
    width: f64,
    thickness: f64,
    pin_radius: f64,
    dims: [usize; 3],
    mode: HexSplitMode,
) -> Result<TetMesh, TetError> {
    check_size([length, width, thickness])?;
    let outer_r = 0.5 * width;
    if !pin_radius.is_finite() || pin_radius <= 0.0 || pin_radius >= outer_r {
        return Err(TetError::InvalidDomain(
            "pin radius must be in (0, width/2)",
        ));
    }
    if length <= width {
        return Err(TetError::InvalidDomain("clevis length must exceed width"));
    }
    let eye_x = length - outer_r;
    let r_in2 = pin_radius * pin_radius;
    let r_out2 = outer_r * outer_r;
    voxelize_sdf(
        [0.0, -outer_r, -0.5 * thickness],
        [length, width, thickness],
        dims,
        mode,
        |[x, y, _z]| {
            if x <= eye_x {
                y.abs() <= outer_r
            } else {
                let dx = x - eye_x;
                let d2 = dx * dx + y * y;
                d2 <= r_out2 && d2 > r_in2
            }
        },
    )
}

pub fn generate_annular_ring(
    inner_radius: f64,
    outer_radius: f64,
    height: f64,
    dims: [usize; 3],
    mode: HexSplitMode,
) -> Result<TetMesh, TetError> {
    if !inner_radius.is_finite()
        || !outer_radius.is_finite()
        || !height.is_finite()
        || inner_radius < 0.0
        || outer_radius <= inner_radius
        || height <= 0.0
    {
        return Err(TetError::InvalidDomain(
            "invalid annular ring radii or height",
        ));
    }
    let r_in2 = inner_radius * inner_radius;
    let r_out2 = outer_radius * outer_radius;
    let d = 2.0 * outer_radius;
    voxelize_sdf(
        [-outer_radius, -outer_radius, 0.0],
        [d, d, height],
        dims,
        mode,
        |[x, y, _z]| {
            let r2 = x * x + y * y;
            r2 >= r_in2 && r2 <= r_out2
        },
    )
}

fn ray_hit_plus_x(origin: [f64; 3], tri: [[f64; 3]; 3]) -> bool {
    let [v0, v1, v2] = tri;
    let dir = [1.0, 1.37e-6, 2.71e-6];
    let e1 = sub3(v1, v0);
    let e2 = sub3(v2, v0);
    let h = cross3(dir, e2);
    let det = dot3(e1, h);
    if det.abs() < 1.0e-14 {
        return false;
    }
    let inv_det = 1.0 / det;
    let s = sub3(origin, v0);
    let u = inv_det * dot3(s, h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross3(s, e1);
    let v = inv_det * dot3(dir, q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    inv_det * dot3(e2, q) > 1.0e-12
}

pub fn voxelize_surface_skin(
    triangles: &[[[f64; 3]; 3]],
    dims: [usize; 3],
    mode: HexSplitMode,
) -> Result<TetMesh, TetError> {
    let first_tri = triangles.first().ok_or(TetError::EmptyMesh)?;
    let mut lo = first_tri[0];
    let mut hi = first_tri[0];
    for tri in triangles {
        for &[x, y, z] in tri {
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err(TetError::InvalidDomain("surface vertex is not finite"));
            }
            lo = [lo[0].min(x), lo[1].min(y), lo[2].min(z)];
            hi = [hi[0].max(x), hi[1].max(y), hi[2].max(z)];
        }
    }
    let size = sub3(hi, lo);
    check_size(size)?;
    voxelize_sdf(lo, size, dims, mode, |pt| {
        let hits = triangles
            .iter()
            .filter(|&&tri| ray_hit_plus_x(pt, tri))
            .count();
        hits & 1 == 1
    })
}

fn sorted_face_key(a: usize, b: usize, c: usize) -> [usize; 3] {
    let mut k = [a, b, c];
    k.sort_unstable();
    k
}

#[must_use]
pub fn extract_boundary_faces(mesh: &TetMesh) -> Vec<BoundaryFace> {
    let mut map: HashMap<[usize; 3], (usize, usize, [usize; 3], usize)> = HashMap::new();
    for (ei, &elem) in mesh.elements.iter().enumerate() {
        let faces = [
            ([elem[1], elem[2], elem[3]], elem[0]),
            ([elem[0], elem[3], elem[2]], elem[1]),
            ([elem[0], elem[1], elem[3]], elem[2]),
            ([elem[0], elem[2], elem[1]], elem[3]),
        ];
        for (tri, opp) in faces {
            let key = sorted_face_key(tri[0], tri[1], tri[2]);
            let entry = map.entry(key).or_insert((0, ei, tri, opp));
            entry.0 += 1;
        }
    }
    let mut out = Vec::new();
    for (count, element, mut tri, opp) in map.into_values() {
        if count != 1 {
            continue;
        }
        if let (Some(&p0), Some(&p1), Some(&p2), Some(&po)) = (
            mesh.nodes.get(tri[0]),
            mesh.nodes.get(tri[1]),
            mesh.nodes.get(tri[2]),
            mesh.nodes.get(opp),
        ) {
            let mut n = cross3(sub3(p1, p0), sub3(p2, p0));
            if dot3(n, sub3(po, p0)) > 0.0 {
                n = [-n[0], -n[1], -n[2]];
                tri.swap(1, 2);
            }
            let len = norm3(n);
            if len > 0.0 {
                let outward_normal = [n[0] / len, n[1] / len, n[2] / len];
                out.push(BoundaryFace {
                    nodes: tri,
                    element,
                    outward_normal,
                    area: 0.5 * len,
                });
            }
        }
    }
    out
}

#[must_use]
pub fn select_nodes_on_plane(mesh: &TetMesh, axis: DofAxis, coord: f64, tol: f64) -> Vec<usize> {
    mesh.nodes
        .iter()
        .enumerate()
        .filter_map(|(ni, &[x, y, z])| {
            let v = match axis {
                DofAxis::X => x,
                DofAxis::Y => y,
                DofAxis::Z => z,
            };
            ((v - coord).abs() <= tol).then_some(ni)
        })
        .collect()
}

#[must_use]
pub fn fix_nodes(nodes: &[usize]) -> Vec<DirichletBc> {
    let mut bcs = Vec::with_capacity(nodes.len().saturating_mul(3));
    for &node in nodes {
        for dof in [DofAxis::X, DofAxis::Y, DofAxis::Z] {
            bcs.push(DirichletBc {
                node,
                dof,
                value: 0.0,
            });
        }
    }
    bcs
}

#[must_use]
pub fn fix_plane(mesh: &TetMesh, axis: DofAxis, coord: f64, tol: f64) -> Vec<DirichletBc> {
    fix_nodes(&select_nodes_on_plane(mesh, axis, coord, tol))
}

#[must_use]
pub fn apply_face_traction_on_plane(
    mesh: &TetMesh,
    axis: DofAxis,
    coord: f64,
    tol: f64,
    traction_pa: [f64; 3],
) -> Vec<FaceTraction> {
    extract_boundary_faces(mesh)
        .into_iter()
        .filter(|face| {
            face.nodes.iter().all(|&ni| {
                mesh.nodes.get(ni).is_some_and(|&[x, y, z]| {
                    let v = match axis {
                        DofAxis::X => x,
                        DofAxis::Y => y,
                        DofAxis::Z => z,
                    };
                    (v - coord).abs() <= tol
                })
            })
        })
        .map(|face| FaceTraction {
            face_nodes: face.nodes,
            traction_pa,
        })
        .collect()
}

fn check_elem_distinct(
    element: usize,
    elem: [usize; 4],
    node_count: usize,
) -> Result<(), TetError> {
    for (i, &n) in elem.iter().enumerate() {
        if n >= node_count {
            return Err(TetError::InvalidNodeIndex {
                element,
                node: n,
                node_count,
            });
        }
        if elem.get(..i).is_some_and(|prev| prev.contains(&n)) {
            return Err(TetError::DuplicateNode { element });
        }
    }
    Ok(())
}

fn tet_quality_metrics(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    p3: [f64; 3],
    vol: f64,
) -> (f64, f64) {
    let l_max = norm3(sub3(p1, p0))
        .max(norm3(sub3(p2, p0)))
        .max(norm3(sub3(p3, p0)))
        .max(norm3(sub3(p2, p1)))
        .max(norm3(sub3(p3, p1)))
        .max(norm3(sub3(p3, p2)));
    let area = 0.5
        * (norm3(cross3(sub3(p1, p0), sub3(p2, p0)))
            + norm3(cross3(sub3(p1, p0), sub3(p3, p0)))
            + norm3(cross3(sub3(p2, p0), sub3(p3, p0)))
            + norm3(cross3(sub3(p2, p1), sub3(p3, p1))));
    if area <= 0.0 || l_max <= 0.0 {
        return (0.0, f64::INFINITY);
    }
    let r_in = 3.0 * vol / area;
    let u = sub3(p1, p0);
    let v = sub3(p2, p0);
    let w = sub3(p3, p0);
    let u2 = dot3(u, u);
    let v2 = dot3(v, v);
    let w2 = dot3(w, w);
    let cvw = cross3(v, w);
    let cwu = cross3(w, u);
    let cuv = cross3(u, v);
    let num = [
        w2 * cuv[0] + v2 * cwu[0] + u2 * cvw[0],
        w2 * cuv[1] + v2 * cwu[1] + u2 * cvw[1],
        w2 * cuv[2] + v2 * cwu[2] + u2 * cvw[2],
    ];
    let r_circ = norm3(num) / (12.0 * vol);
    let radius_ratio = if r_circ > 0.0 {
        3.0 * r_in / r_circ
    } else {
        0.0
    };
    let aspect_ratio = l_max / (2.0 * 6.0_f64.sqrt() * r_in);
    (radius_ratio, aspect_ratio)
}

pub fn validate_mesh(mesh: &TetMesh) -> Result<MeshQuality, TetError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(TetError::EmptyMesh);
    }
    for &p in &mesh.nodes {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            return Err(TetError::InvalidDomain("node coordinate is not finite"));
        }
    }
    let nc = mesh.nodes.len();
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    let mut total_v = 0.0_f64;
    let mut min_rr = f64::INFINITY;
    let mut max_ar = 0.0_f64;
    let inverted_count = 0usize;
    for (ei, &elem) in mesh.elements.iter().enumerate() {
        check_elem_distinct(ei, elem, nc)?;
        let (p0, p1, p2, p3) = match (
            mesh.nodes.get(elem[0]),
            mesh.nodes.get(elem[1]),
            mesh.nodes.get(elem[2]),
            mesh.nodes.get(elem[3]),
        ) {
            (Some(&a), Some(&b), Some(&c), Some(&d)) => (a, b, c, d),
            _ => return Err(TetError::EmptyMesh),
        };
        let vol = signed_volume(p0, p1, p2, p3);
        if !vol.is_finite() || vol <= 0.0 {
            return Err(TetError::DegenerateElement {
                element: ei,
                signed_volume: vol,
            });
        }
        min_v = min_v.min(vol);
        max_v = max_v.max(vol);
        total_v += vol;
        let (rr, ar) = tet_quality_metrics(p0, p1, p2, p3, vol);
        min_rr = min_rr.min(rr);
        max_ar = max_ar.max(ar);
    }
    Ok(MeshQuality {
        element_count: mesh.elements.len(),
        min_signed_volume: min_v,
        max_signed_volume: max_v,
        total_volume: total_v,
        min_radius_ratio: min_rr,
        max_aspect_ratio: max_ar,
        inverted_count,
    })
}
