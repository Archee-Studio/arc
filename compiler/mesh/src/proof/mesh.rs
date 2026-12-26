use arc_solid::V3;

use crate::skin::Skin;

pub const MESH_WELD_EPS_MM: f64 = 1e-6;
pub const MESH_AREA_EPS_MM2: f64 = 1e-12;

const FX_K: u64 = 0x517c_c1b7_2722_0a95;
const EMPTY_U32: u32 = u32::MAX;
const SLAB_LIMIT: usize = 64;
const GRID_BIAS_F64: f64 = 6_755_399_441_055_744.0;
const GRID_LIMIT_F64: f64 = 2_251_799_813_685_248.0;
const GRID_MANTISSA_MASK: u64 = 0x000f_ffff_ffff_ffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeshIssue {
    EmptyMesh,
    NonFiniteVertex,
    OutOfBoundsIndex,
    DegenerateTriangle,
    BoundaryEdge,
    NonManifoldEdge,
    FlippedWindingEdge,
    NonPositiveVolume,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshProof {
    pub passed: bool,
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub non_finite_vertices: usize,
    pub out_of_bounds_indices: usize,
    pub degenerate_triangles: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub flipped_winding_edges: usize,
    pub signed_volume: f64,
    pub surface_area: f64,
    pub euler_characteristic: i64,
    pub connected_components: usize,
    pub issues: Vec<MeshIssue>,
}

type Cell = [u64; 3];

fn slot_of(hash: u64, mask: usize) -> usize {
    usize::try_from(hash & u64::try_from(mask).unwrap_or(0)).unwrap_or(0)
}

fn fx_u64(key: u64) -> u64 {
    let mut h = key.wrapping_mul(FX_K);
    h = h.rotate_left(5) ^ (h >> 32);
    h.wrapping_mul(FX_K)
}

fn fx_cell([x, y, z]: Cell) -> u64 {
    let h = x.wrapping_mul(FX_K);
    let h = (h ^ y).wrapping_mul(FX_K);
    let h = (h ^ z).wrapping_mul(FX_K);
    h ^ (h >> 32)
}

fn grid_axis(value: f64) -> Option<u64> {
    let g = (value / MESH_WELD_EPS_MM).round();
    if g.is_finite() && g.abs() < GRID_LIMIT_F64 {
        Some((g + GRID_BIAS_F64).to_bits() & GRID_MANTISSA_MASK)
    } else {
        None
    }
}

fn grid_cell(p: V3) -> Option<Cell> {
    Some([grid_axis(p.x)?, grid_axis(p.y)?, grid_axis(p.z)?])
}

fn u32_of(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn idx_of(v: u32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

struct UnionFind {
    parent: Vec<u32>,
    size: Vec<u32>,
    components: usize,
}

impl UnionFind {
    fn with_capacity(cap: usize) -> Self {
        Self {
            parent: Vec::with_capacity(cap),
            size: Vec::with_capacity(cap),
            components: 0,
        }
    }

    fn push_new(&mut self) -> u32 {
        let id = u32_of(self.parent.len());
        self.parent.push(id);
        self.size.push(1);
        self.components += 1;
        id
    }

    fn find(&mut self, mut node: usize) -> usize {
        while let Some(next_u32) = self.parent.get(node).copied() {
            let next = idx_of(next_u32);
            if next == node {
                return node;
            }
            let grand = self.parent.get(next).copied().unwrap_or(next_u32);
            if let Some(slot) = self.parent.get_mut(node) {
                *slot = grand;
            }
            node = next;
        }
        node
    }

    fn union(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(idx_of(a)), self.find(idx_of(b)));
        if ra == rb {
            return;
        }
        let sa = self.size.get(ra).copied().unwrap_or(1);
        let sb = self.size.get(rb).copied().unwrap_or(1);
        let (keep, drop) = if sa >= sb { (ra, rb) } else { (rb, ra) };
        if let Some(slot) = self.parent.get_mut(drop) {
            *slot = u32_of(keep);
        }
        if let Some(slot) = self.size.get_mut(keep) {
            *slot = sa.saturating_add(sb);
        }
        self.components = self.components.saturating_sub(1);
    }
}

#[derive(Clone, Copy)]
struct EdgeSlot {
    key: u64,
    first_face: u32,
    counts: u32,
}

const EMPTY_EDGE: EdgeSlot = EdgeSlot {
    key: 0,
    first_face: EMPTY_U32,
    counts: 0,
};

struct EdgeTable {
    slots: Vec<EdgeSlot>,
    mask: usize,
    edge_count: usize,
    boundary: usize,
    non_manifold: usize,
    flipped: usize,
}

impl EdgeTable {
    fn with_faces(face_count: usize) -> Self {
        let cap = face_count.saturating_mul(3).max(16).next_power_of_two();
        Self {
            slots: vec![EMPTY_EDGE; cap],
            mask: cap - 1,
            edge_count: 0,
            boundary: 0,
            non_manifold: 0,
            flipped: 0,
        }
    }

    fn grow(&mut self) {
        let new_cap = self.slots.len().saturating_mul(2).max(16);
        let mask = new_cap - 1;
        let mut next = vec![EMPTY_EDGE; new_cap];
        for entry in &self.slots {
            if entry.first_face == EMPTY_U32 {
                continue;
            }
            let mut slot = slot_of(fx_u64(entry.key), mask);
            while next.get(slot).is_some_and(|e| e.first_face != EMPTY_U32) {
                slot = slot.wrapping_add(1) & mask;
            }
            if let Some(dst) = next.get_mut(slot) {
                *dst = *entry;
            }
        }
        self.slots = next;
        self.mask = mask;
    }

    fn record(&mut self, uf: &mut UnionFind, face_id: u32, u: u32, v: u32) {
        if self.edge_count.saturating_add(1).saturating_mul(10)
            >= self.slots.len().saturating_mul(7)
        {
            self.grow();
        }
        let (lo, hi, inc_fwd) = if u < v { (u, v, true) } else { (v, u, false) };
        let key = (u64::from(lo) << 32) | u64::from(hi);
        let mask = self.mask;
        let mut slot = slot_of(fx_u64(key), mask);
        loop {
            let Some(entry) = self.slots.get_mut(slot) else {
                return;
            };
            if entry.first_face == EMPTY_U32 {
                *entry = EdgeSlot {
                    key,
                    first_face: face_id,
                    counts: if inc_fwd { 1 } else { 0x0001_0000 },
                };
                self.edge_count += 1;
                self.boundary += 1;
                return;
            }
            if entry.key == key {
                let (pf, pb) = (entry.counts & 0xffff, entry.counts >> 16);
                let old_total = pf.saturating_add(pb);
                let (nf, nb) = if inc_fwd {
                    (pf.saturating_add(1).min(0xffff), pb)
                } else {
                    (pf, pb.saturating_add(1).min(0xffff))
                };
                entry.counts = nf | (nb << 16);
                let first_face = entry.first_face;
                if old_total == 1 {
                    self.boundary = self.boundary.saturating_sub(1);
                    if nf != 1 || nb != 1 {
                        self.flipped += 1;
                    }
                } else if old_total == 2 {
                    if pf != 1 || pb != 1 {
                        self.flipped = self.flipped.saturating_sub(1);
                    }
                    self.non_manifold += 1;
                }
                uf.union(face_id, first_face);
                return;
            }
            slot = slot.wrapping_add(1) & mask;
        }
    }
}

struct HashWelder {
    buckets: Vec<u32>,
    mask: usize,
    cells: Vec<Cell>,
    positions: Vec<V3>,
    next_in_cell: Vec<u32>,
    overflow: Vec<(u32, V3)>,
}

impl HashWelder {
    fn with_capacity(hint: usize) -> Self {
        let cap = hint.saturating_mul(2).max(16).next_power_of_two();
        Self {
            buckets: vec![EMPTY_U32; cap],
            mask: cap.saturating_sub(1),
            cells: Vec::with_capacity(hint),
            positions: Vec::with_capacity(hint),
            next_in_cell: Vec::with_capacity(hint),
            overflow: Vec::new(),
        }
    }

    fn find_in_cell(&self, key: Cell, p: V3) -> Option<u32> {
        let mut slot = slot_of(fx_cell(key), self.mask);
        loop {
            let mut cur = self.buckets.get(slot).copied().unwrap_or(EMPTY_U32);
            if cur == EMPTY_U32 {
                return None;
            }
            if self.cells.get(idx_of(cur)).copied() == Some(key) {
                while cur != EMPTY_U32 {
                    let ci = idx_of(cur);
                    if self
                        .positions
                        .get(ci)
                        .is_some_and(|s| (*s - p).size() <= MESH_WELD_EPS_MM)
                    {
                        return Some(cur);
                    }
                    cur = self.next_in_cell.get(ci).copied().unwrap_or(EMPTY_U32);
                }
                return None;
            }
            slot = slot.wrapping_add(1) & self.mask;
        }
    }

    fn find_near(&self, [ex, ey, ez]: Cell, p: V3) -> Option<u32> {
        for dx in [u64::MAX, 0, 1] {
            for dy in [u64::MAX, 0, 1] {
                for dz in [u64::MAX, 0, 1] {
                    let key = [
                        ex.wrapping_add(dx),
                        ey.wrapping_add(dy),
                        ez.wrapping_add(dz),
                    ];
                    if let Some(found) = self.find_in_cell(key, p) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    fn insert_cell(&mut self, exact: Cell, id: u32) {
        let mask = self.mask;
        let mut slot = slot_of(fx_cell(exact), mask);
        loop {
            let entry = self.buckets.get(slot).copied().unwrap_or(EMPTY_U32);
            if entry == EMPTY_U32 {
                if let Some(dst) = self.buckets.get_mut(slot) {
                    *dst = id;
                }
                self.next_in_cell.push(EMPTY_U32);
                return;
            }
            let head = usize::try_from(entry).unwrap_or(0);
            if self.cells.get(head).copied() == Some(exact) {
                self.next_in_cell.push(entry);
                if let Some(dst) = self.buckets.get_mut(slot) {
                    *dst = id;
                }
                return;
            }
            slot = slot.wrapping_add(1) & mask;
        }
    }

    fn intern(&mut self, p: V3) -> u32 {
        let Some(exact) = grid_cell(p) else {
            for &(oid, op) in &self.overflow {
                if (op - p).size() <= MESH_WELD_EPS_MM {
                    return oid;
                }
            }
            let id = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
            self.positions.push(p);
            self.cells.push([0; 3]);
            self.next_in_cell.push(EMPTY_U32);
            self.overflow.push((id, p));
            return id;
        };
        if let Some(found) = self.find_near(exact, p) {
            return found;
        }
        let id = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        self.positions.push(p);
        self.cells.push(exact);
        self.insert_cell(exact, id);
        id
    }
}

fn weld_hash_fallback(points: &[V3], used: &[u32]) -> (Vec<u32>, usize) {
    let mut welder = HashWelder::with_capacity(used.len());
    let mut mapped = vec![EMPTY_U32; points.len()];
    for &idx_u32 in used {
        let idx = idx_of(idx_u32);
        if let Some(&p) = points.get(idx)
            && let Some(dst) = mapped.get_mut(idx)
        {
            *dst = welder.intern(p);
        }
    }
    (mapped, welder.positions.len())
}

fn weld_used_vertices(points: &[V3], used: &[u32]) -> (Vec<u32>, usize) {
    let mut order: Vec<(f64, u32)> = Vec::with_capacity(used.len());
    for &idx_u32 in used {
        if let Some(&p) = points.get(idx_of(idx_u32)) {
            order.push((p.x, idx_u32));
        }
    }
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut mapped = vec![EMPTY_U32; points.len()];
    let mut canon_pts: Vec<V3> = Vec::with_capacity(used.len());
    for (i, &(px, pi_u32)) in order.iter().enumerate() {
        let pi = idx_of(pi_u32);
        let Some(&p) = points.get(pi) else {
            continue;
        };
        let mut found = EMPTY_U32;
        let (mut j, mut checks) = (i, 0_usize);
        while j > 0 {
            j -= 1;
            let Some(&(qx, qi_u32)) = order.get(j) else {
                break;
            };
            if px - qx > MESH_WELD_EPS_MM {
                break;
            }
            checks += 1;
            if checks > SLAB_LIMIT {
                return weld_hash_fallback(points, used);
            }
            let cid = mapped.get(idx_of(qi_u32)).copied().unwrap_or(EMPTY_U32);
            if cid == EMPTY_U32 {
                continue;
            }
            if let Some(&cp) = canon_pts.get(idx_of(cid))
                && (cp - p).size() <= MESH_WELD_EPS_MM
            {
                found = cid;
                break;
            }
        }
        let id = if found != EMPTY_U32 {
            found
        } else {
            let next_id = u32_of(canon_pts.len());
            canon_pts.push(p);
            next_id
        };
        if let Some(dst) = mapped.get_mut(pi) {
            *dst = id;
        }
    }
    (mapped, canon_pts.len())
}

fn is_finite_v3(p: V3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn push_unique(issues: &mut Vec<MeshIssue>, issue: MeshIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn euler(vertices: usize, edges: usize, faces: usize) -> i64 {
    let v = i64::try_from(vertices).unwrap_or(i64::MAX);
    let e = i64::try_from(edges).unwrap_or(i64::MAX);
    let f = i64::try_from(faces).unwrap_or(i64::MAX);
    v.saturating_sub(e).saturating_add(f)
}

fn empty_proof(face_count: usize, non_finite_vertices: usize, issues: Vec<MeshIssue>) -> MeshProof {
    MeshProof {
        passed: false,
        vertex_count: 0,
        edge_count: 0,
        face_count,
        non_finite_vertices,
        out_of_bounds_indices: 0,
        degenerate_triangles: 0,
        boundary_edges: 0,
        non_manifold_edges: 0,
        flipped_winding_edges: 0,
        signed_volume: 0.0,
        surface_area: 0.0,
        euler_characteristic: 0,
        connected_components: 0,
        issues,
    }
}

struct RawScan {
    out_of_bounds: usize,
    degenerate: usize,
    used: Vec<u32>,
    faces: Vec<([u32; 3], f64)>,
}

fn scan_raw_faces(skin: &Skin) -> RawScan {
    let mut seen = vec![0_u8; skin.points.len()];
    let mut used: Vec<u32> = Vec::with_capacity(skin.points.len());
    let mut faces: Vec<([u32; 3], f64)> = Vec::with_capacity(skin.faces.len());
    let mut out_of_bounds = 0_usize;
    let mut degenerate = 0_usize;
    for &[ia, ib, ic] in &skin.faces {
        let (Some(p0), Some(p1), Some(p2)) = (
            skin.points.get(ia).copied(),
            skin.points.get(ib).copied(),
            skin.points.get(ic).copied(),
        ) else {
            out_of_bounds = out_of_bounds.saturating_add(1);
            continue;
        };
        if !is_finite_v3(p0) || !is_finite_v3(p1) || !is_finite_v3(p2) {
            continue;
        }
        let area = 0.5 * (p1 - p0).cross(p2 - p0).size();
        if !area.is_finite() || area <= MESH_AREA_EPS_MM2 {
            degenerate = degenerate.saturating_add(1);
            continue;
        }
        let (Ok(ua), Ok(ub), Ok(uc)) = (u32::try_from(ia), u32::try_from(ib), u32::try_from(ic))
        else {
            out_of_bounds = out_of_bounds.saturating_add(1);
            continue;
        };
        for (idx, uid) in [(ia, ua), (ib, ub), (ic, uc)] {
            if let Some(flag) = seen.get_mut(idx)
                && *flag == 0
            {
                *flag = 1;
                used.push(uid);
            }
        }
        faces.push(([ua, ub, uc], area));
    }
    RawScan {
        out_of_bounds,
        degenerate,
        used,
        faces,
    }
}

fn collect_mesh_issues(
    issues: &mut Vec<MeshIssue>,
    out_of_bounds: usize,
    degenerate: usize,
    edges: &EdgeTable,
    signed_volume: f64,
) {
    if out_of_bounds > 0 {
        push_unique(issues, MeshIssue::OutOfBoundsIndex);
    }
    if degenerate > 0 {
        push_unique(issues, MeshIssue::DegenerateTriangle);
    }
    if edges.boundary > 0 {
        push_unique(issues, MeshIssue::BoundaryEdge);
    }
    if edges.non_manifold > 0 {
        push_unique(issues, MeshIssue::NonManifoldEdge);
    }
    if edges.flipped > 0 {
        push_unique(issues, MeshIssue::FlippedWindingEdge);
    }
    if !signed_volume.is_finite() || signed_volume <= 0.0 {
        push_unique(issues, MeshIssue::NonPositiveVolume);
    }
}

#[must_use]
pub fn prove_mesh_watertight(skin: &Skin) -> MeshProof {
    let mut issues = Vec::new();
    let mut origin = None;
    let mut non_finite_vertices = 0_usize;
    for &p in &skin.points {
        if is_finite_v3(p) {
            if origin.is_none() {
                origin = Some(p);
            }
        } else {
            non_finite_vertices = non_finite_vertices.saturating_add(1);
        }
    }
    if non_finite_vertices > 0 {
        push_unique(&mut issues, MeshIssue::NonFiniteVertex);
    }
    if skin.faces.is_empty() {
        push_unique(&mut issues, MeshIssue::EmptyMesh);
        return empty_proof(0, non_finite_vertices, issues);
    }

    let raw = scan_raw_faces(skin);
    let mut degenerate = raw.degenerate;
    let (mapped, vertex_count) = weld_used_vertices(&skin.points, &raw.used);
    let mut edges = EdgeTable::with_faces(raw.faces.len());
    let mut uf = UnionFind::with_capacity(raw.faces.len());
    let mut surface_area = 0.0;
    let mut signed_volume_6 = 0.0;
    let mut valid_faces = 0_usize;

    for &([ua, ub, uc], area) in &raw.faces {
        let ia = usize::try_from(ua).unwrap_or(0);
        let ib = usize::try_from(ub).unwrap_or(0);
        let ic = usize::try_from(uc).unwrap_or(0);
        let w0 = mapped.get(ia).copied().unwrap_or(EMPTY_U32);
        let w1 = mapped.get(ib).copied().unwrap_or(EMPTY_U32);
        let w2 = mapped.get(ic).copied().unwrap_or(EMPTY_U32);
        if w0 == w1 || w1 == w2 || w2 == w0 {
            degenerate = degenerate.saturating_add(1);
            continue;
        }
        let (Some(p0), Some(p1), Some(p2)) = (
            skin.points.get(ia).copied(),
            skin.points.get(ib).copied(),
            skin.points.get(ic).copied(),
        ) else {
            continue;
        };
        let base = origin.unwrap_or(p0);
        let (q0, q1, q2) = (p0 - base, p1 - base, p2 - base);
        surface_area += area;
        signed_volume_6 += q0.dot(q1.cross(q2));
        let fi = uf.push_new();
        edges.record(&mut uf, fi, w0, w1);
        edges.record(&mut uf, fi, w1, w2);
        edges.record(&mut uf, fi, w2, w0);
        valid_faces = valid_faces.saturating_add(1);
    }

    let signed_volume = signed_volume_6 / 6.0;
    collect_mesh_issues(
        &mut issues,
        raw.out_of_bounds,
        degenerate,
        &edges,
        signed_volume,
    );

    MeshProof {
        passed: issues.is_empty(),
        vertex_count,
        edge_count: edges.edge_count,
        face_count: skin.faces.len(),
        non_finite_vertices,
        out_of_bounds_indices: raw.out_of_bounds,
        degenerate_triangles: degenerate,
        boundary_edges: edges.boundary,
        non_manifold_edges: edges.non_manifold,
        flipped_winding_edges: edges.flipped,
        signed_volume: if signed_volume.is_finite() {
            signed_volume
        } else {
            0.0
        },
        surface_area: if surface_area.is_finite() {
            surface_area
        } else {
            0.0
        },
        euler_characteristic: euler(vertex_count, edges.edge_count, valid_faces),
        connected_components: uf.components,
        issues,
    }
}
