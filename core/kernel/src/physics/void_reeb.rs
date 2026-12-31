use std::collections::VecDeque;
use serde::{Deserialize, Serialize};
use crate::geom::{TopoId, Vec3};
use crate::mesh::{Lbvh, MeshError, TriMesh, is_point_inside_mesh};
use crate::physics::error::PhysicsError;
type Res<T> = Result<T, PhysicsError>;
const MAX_DIM: usize = 256;
const MAX_CELLS: usize = 2_000_000;
const EPS: f64 = 1e-12;
const BEPS: f64 = 1e-7;
const SHIFT: f64 = 1.37e-4;
const RPAD: f64 = 1e-9;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortKind { Drain, Vent }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidBoundaryPort { pub name: String, pub position: [f64; 3], pub kind: PortKind }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImmersionProbe { pub name: String, pub triangles: Vec<[[f64; 3]; 3]> }
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VoidConfig { pub gravity_dir: [f64; 3], pub cell_size: f64, pub persistence_mm: f64, pub fill_height: Option<f64> }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pocket {
    pub id: usize, pub volume_mm3: f64, pub volume_ml: f64, pub centroid: [f64; 3],
    pub extremum_height: f64, pub saddle_height: f64, pub persistence_mm: f64, pub voxel_count: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeImmersion {
    pub name: String, pub total_volume_mm3: f64, pub immersed_volume_mm3: f64, pub immersed_fraction: f64,
    pub immersed_depth_mm: f64, pub wetted_area_fraction: f64, pub min_height: f64, pub max_height: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidReport {
    pub schema: String, pub gravity_dir: [f64; 3], pub cell_size: f64, pub persistence_mm: f64,
    pub grid_dims: [usize; 3], pub void_voxel_count: usize, pub total_void_volume_mm3: f64, pub total_void_volume_ml: f64,
    pub fill_curve: Vec<(f64, f64)>, pub trapped_drain_pockets: Vec<Pocket>, pub trapped_air_pockets: Vec<Pocket>,
    pub probe_immersions: Vec<ProbeImmersion>, pub drainable: bool, pub ventable: bool,
}
impl VoidReport {
    pub fn volume_at_height(&self, h: f64) -> f64 { lerp(&self.fill_curve, h, false).unwrap_or(0.0) }
    pub fn height_for_volume(&self, v: f64) -> Option<f64> {
        if !v.is_finite() || v < 0.0 || v > self.fill_curve.last()?.1 { return None; }
        lerp(&self.fill_curve, v, true)
    }
    pub fn to_json(&self) -> String {
        let [nx, ny, nz] = self.grid_dims;
        let cv = join(&self.fill_curve, |&(h, v)| format!("[{},{}]", ff(h), ff(v)));
        let pr = join(&self.probe_immersions, jpr);
        let (dp, ap) = (join(&self.trapped_drain_pockets, jp), join(&self.trapped_air_pockets, jp));
        format!(
            r#"{{"schema":{},"gravity_dir":[{}],"cell_size":{},"persistence_mm":{},"grid_dims":[{nx},{ny},{nz}],"void_voxel_count":{},"total_void_volume_mm3":{},"total_void_volume_ml":{},"drainable":{},"ventable":{},"fill_curve":[{cv}],"trapped_drain_pockets":[{dp}],"trapped_air_pockets":[{ap}],"probe_immersions":[{pr}]}}"#,
            js(&self.schema), f3(self.gravity_dir), ff(self.cell_size), ff(self.persistence_mm), self.void_voxel_count,
            ff(self.total_void_volume_mm3), ff(self.total_void_volume_ml), self.drainable, self.ventable,
        )
    }
}
fn jpr(p: &ProbeImmersion) -> String {
    format!(r#"{{"name":{},"total_volume_mm3":{},"immersed_volume_mm3":{},"immersed_fraction":{},"immersed_depth_mm":{},"wetted_area_fraction":{},"min_height":{},"max_height":{}}}"#,
        js(&p.name), ff(p.total_volume_mm3), ff(p.immersed_volume_mm3), ff(p.immersed_fraction), ff(p.immersed_depth_mm), ff(p.wetted_area_fraction), ff(p.min_height), ff(p.max_height))
}
fn join<T>(xs: &[T], f: impl Fn(&T) -> String) -> String { xs.iter().map(f).collect::<Vec<_>>().join(",") }
fn jp(p: &Pocket) -> String {
    format!(r#"{{"id":{},"volume_mm3":{},"volume_ml":{},"centroid":[{}],"extremum_height":{},"saddle_height":{},"persistence_mm":{},"voxel_count":{}}}"#,
        p.id, ff(p.volume_mm3), ff(p.volume_ml), f3(p.centroid), ff(p.extremum_height), ff(p.saddle_height), ff(p.persistence_mm), p.voxel_count)
}

fn lerp(pts: &[(f64, f64)], q: f64, inv_xy: bool) -> Option<f64> {
    let pk = |p: &(f64, f64)| if inv_xy { (p.1, p.0) } else { *p };
    let (x0, y0) = pk(pts.first()?);
    if q <= x0 { return Some(y0); }
    for w in pts.windows(2) {
        if let [pa, pb] = w {
            let ((ax, ay), (bx, by)) = (pk(pa), pk(pb));
            if q <= bx { let d = bx - ax; return Some(if d <= EPS { if inv_xy { ay } else { by } } else { ay + (q - ax) / d * (by - ay) }); }
        }
    }
    Some(pk(pts.last()?).1)
}
fn ff(v: f64) -> String { if v.abs() < EPS { "0".into() } else { format!("{v:.6}") } }
fn f3(v: [f64; 3]) -> String { format!("{},{},{}", ff(v[0]), ff(v[1]), ff(v[2])) }
fn set<T>(s: &mut [T], i: usize, v: T) { if let Some(x) = s.get_mut(i) { *x = v; } }
fn inv(name: &'static str, value: f64) -> PhysicsError { PhysicsError::InvalidParameter { name, value } }
fn me<T>(r: Result<T, MeshError>) -> Res<T> { r.map_err(|e| PhysicsError::MeshFailure { detail: e.to_string() }) }
fn fnum(n: usize) -> Res<f64> { match u32::try_from(n) { Ok(u) => Ok(f64::from(u)), Err(_e) => Err(inv("grid_count", f64::INFINITY)) } }
fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"), c if c.is_control() => o.push_str(&format!("\\u{:04x}", u32::from(c))), c => o.push(c) } }
    o.push('"'); o
}
fn v3(p: [f64; 3], context: &'static str) -> Res<Vec3> {
    if p.iter().all(|x| x.is_finite()) { Ok(Vec3::new(p[0], p[1], p[2])) } else { Err(PhysicsError::NonFiniteValue { context }) }
}
fn cells_for(span: f64, cell: f64) -> Res<usize> {
    if !span.is_finite() || span < 0.0 { return Err(inv("grid_span", span)); }
    let (mut n, mut a) = (0_usize, 0.0);
    while a < span { if n >= MAX_DIM { return Err(inv("cell_size_too_small", cell)); } a += cell; n += 1; }
    Ok(n.max(3))
}
fn build_mesh(tris: &[[[f64; 3]; 3]]) -> Res<(TriMesh, Lbvh)> {
    if tris.is_empty() { return Err(PhysicsError::EmptyModel { context: "shell" }); }
    let tp = TopoId::derive("void", "shell", "").map_err(|e| PhysicsError::MeshFailure { detail: e.to_string() })?;
    let mut m = TriMesh::default();
    for &[a, b, c] in tris {
        let i = [me(m.push_vertex(v3(a, "tri")?))?, me(m.push_vertex(v3(b, "tri")?))?, me(m.push_vertex(v3(c, "tri")?))?];
        me(m.push_triangle(i, tp))?;
    }
    let bvh = me(Lbvh::from_mesh(&m))?;
    Ok((m, bvh))
}
#[derive(Clone, Copy)] struct Grid { o: Vec3, d: [usize; 3], c: f64 }
impl Grid {
    fn total(self) -> usize { self.d[0] * self.d[1] * self.d[2] }
    fn idx(self, p: [usize; 3]) -> usize { (p[2] * self.d[1] + p[1]) * self.d[0] + p[0] }
    fn edge(self, [x, y, z]: [usize; 3]) -> bool { x == 0 || y == 0 || z == 0 || x + 1 == self.d[0] || y + 1 == self.d[1] || z + 1 == self.d[2] }
    fn ctr(self, p: [usize; 3]) -> Res<Vec3> { Ok(Vec3::new(self.o.x + (fnum(p[0])? + 0.5) * self.c, self.o.y + (fnum(p[1])? + 0.5) * self.c, self.o.z + (fnum(p[2])? + 0.5) * self.c)) }
    fn xyz(self, i: usize) -> [usize; 3] { [i % self.d[0], (i / self.d[0]) % self.d[1], (i / self.d[0]) / self.d[1]] }
}
fn open_edges(g: Grid, m: &TriMesh, bvh: &Lbvh) -> Res<Vec<u8>> {
    let ([nx, ny, nz], mut mk) = (g.d, vec![0_u8; g.total()]);
    let axes = [([1, 0, 0], Vec3::new(1.0, 0.0, 0.0), 1_u8, 2_u8), ([0, 1, 0], Vec3::new(0.0, 1.0, 0.0), 4, 8), ([0, 0, 1], Vec3::new(0.0, 0.0, 1.0), 16, 32)];
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let (id, p) = (g.idx([x, y, z]), g.ctr([x, y, z])?);
        for &(dp, dir, bf, bb) in &axes {
            let t = [x + dp[0], y + dp[1], z + dp[2]];
            if t[0] < nx && t[1] < ny && t[2] < nz && me(bvh.raycast(m, p, dir, g.c + RPAD))?.is_none() && me(bvh.raycast(m, g.ctr(t)?, dir.scale(-1.0), g.c + RPAD))?.is_none() {
                if let Some(s) = mk.get_mut(id) { *s |= bf; }
                if let Some(s) = mk.get_mut(g.idx(t)) { *s |= bb; }
            }
        }
    }}}
    Ok(mk)
}
fn push_nbs(g: Grid, mk: u8, [x, y, z]: [usize; 3], out: &mut Vec<usize>) {
    let [nx, ny, nz] = g.d; out.clear();
    for (b, ok, t) in [(1, x + 1 < nx, [x + 1, y, z]), (2, x > 0, [x.wrapping_sub(1), y, z]), (4, y + 1 < ny, [x, y + 1, z]), (8, y > 0, [x, y.wrapping_sub(1), z]), (16, z + 1 < nz, [x, y, z + 1]), (32, z > 0, [x, y, z.wrapping_sub(1)])] {
        if mk & b != 0 && ok { out.push(g.idx(t)); }
    }
}
fn extract_void(g: Grid, open: &[u8], m: &TriMesh, bvh: &Lbvh) -> Res<Vec<usize>> {
    let (mut seen, mut q, mut comp, mut nbs, mut out) = (vec![false; g.total()], VecDeque::new(), Vec::new(), Vec::with_capacity(6), Vec::new());
    for s in 0..g.total() {
        if seen.get(s).copied().unwrap_or(true) { continue; }
        set(&mut seen, s, true); q.clear(); comp.clear(); q.push_back(s); let mut ext = false;
        while let Some(cur) = q.pop_front() {
            comp.push(cur); let p = g.xyz(cur); ext |= g.edge(p); push_nbs(g, open.get(cur).copied().unwrap_or(0), p, &mut nbs);
            for &nb in &nbs { if seen.get(nb) == Some(&false) { set(&mut seen, nb, true); q.push_back(nb); } }
        }
        if !ext && !me(is_point_inside_mesh(g.ctr(g.xyz(s))?, m, bvh))? { out.extend_from_slice(&comp); }
    }
    out.sort_unstable(); Ok(out)
}
#[derive(Clone, Copy)] struct VNode { pos: Vec3, h: f64 }
#[derive(Clone, Copy)] struct Comp { p: usize, rk: u8, min_h: f64, port: bool, cnt: usize, sum: Vec3, on: bool }
struct Sweep { cs: Vec<Comp>, cv: f64, pmin: f64, neg: bool }
impl Sweep {
    fn new(n: usize, cv: f64, pmin: f64, neg: bool) -> Self { Self { cs: (0..n).map(|p| Comp { p, rk: 0, min_h: f64::INFINITY, port: false, cnt: 0, sum: Vec3::ZERO, on: false }).collect(), cv, pmin, neg } }
    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&c) = self.cs.get(x) {
            if c.p == x { break; }
            let Some(&pc) = self.cs.get(c.p) else { break };
            if let Some(s) = self.cs.get_mut(x) { s.p = pc.p; }
            x = pc.p;
        }
        x
    }
    fn rec(&self, r: usize, sh: f64, out: &mut Vec<Pocket>) {
        let Some(&c) = self.cs.get(r) else { return };
        let pers = sh - c.min_h;
        if c.cnt == 0 || pers < self.pmin || pers <= EPS { return; }
        let Ok(fc) = fnum(c.cnt) else { return };
        let (cen, vol, sg) = (c.sum.scale(1.0 / fc), fc * self.cv, if self.neg { -1.0 } else { 1.0 });
        out.push(Pocket { id: out.len(), volume_mm3: vol, volume_ml: vol * 1e-3, centroid: [cen.x, cen.y, cen.z], extremum_height: sg * c.min_h, saddle_height: sg * sh, persistence_mm: pers, voxel_count: c.cnt });
    }
    fn merge(&mut self, a: usize, b: usize, sh: f64, out: &mut Vec<Pocket>) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb { return; }
        let (Some(&ca), Some(&cb)) = (self.cs.get(ra), self.cs.get(rb)) else { return };
        if ca.port != cb.port { self.rec(if ca.port { rb } else { ra }, sh, out); }
        let (k, d, ck, cd) = if ca.rk < cb.rk { (rb, ra, cb, ca) } else { (ra, rb, ca, cb) };
        if let Some(s) = self.cs.get_mut(d) { s.p = k; }
        if let Some(s) = self.cs.get_mut(k) { s.rk = s.rk.saturating_add(u8::from(ck.rk == cd.rk)); s.min_h = s.min_h.min(cd.min_h); s.port |= cd.port; s.cnt += cd.cnt; s.sum = s.sum + cd.sum; }
    }
}
fn map_ports(nodes: &[VNode], ports: &[VoidBoundaryPort], kind: PortKind, cell: f64) -> Res<Vec<bool>> {
    let mut fl = vec![false; nodes.len()];
    for p in ports.iter().filter(|p| p.kind == kind) {
        let t = v3(p.position, "port")?;
        let best = nodes.iter().map(|n| (n.pos - t).norm()).fold(f64::INFINITY, f64::min);
        for (i, n) in nodes.iter().enumerate() { if (n.pos - t).norm() <= best + 0.05 * cell { set(&mut fl, i, true); } }
    }
    Ok(fl)
}
fn find_trapped(nodes: &[VNode], adj: &[Vec<usize>], ports: &[bool], cell: f64, pmin: f64, neg: bool) -> Vec<Pocket> {
    let n = nodes.len();
    if n == 0 { return Vec::new(); }
    let ht = |i: usize| nodes.get(i).map_or(0.0, |v| if neg { -v.h } else { v.h });
    let mut ord: Vec<usize> = (0..n).collect();
    ord.sort_by(|&a, &b| ht(a).total_cmp(&ht(b)).then_with(|| a.cmp(&b)));
    let (mut sw, mut out, mut st, mut mx, beps) = (Sweep::new(n, cell * cell * cell, pmin, neg), Vec::new(), 0, f64::NEG_INFINITY, BEPS * cell.max(1.0));
    while let Some(&fid) = ord.get(st) {
        let (sh, mut en) = (ht(fid), st + 1); mx = mx.max(sh);
        while ord.get(en).is_some_and(|&id| (ht(id) - sh).abs() <= beps) { en += 1; }
        let sl = ord.get(st..en).unwrap_or(&[]);
        for &id in sl { if let Some(c) = sw.cs.get_mut(id) { c.on = true; c.min_h = sh; c.port = ports.get(id).copied().unwrap_or(false); } }
        for &id in sl { for &nb in adj.get(id).map(Vec::as_slice).unwrap_or(&[]) { if sw.cs.get(nb).is_some_and(|c| c.on) { sw.merge(id, nb, sh, &mut out); } } }
        for &id in sl { let r = sw.find(id); if let (Some(nd), Some(c)) = (nodes.get(id), sw.cs.get_mut(r)) { c.cnt += 1; c.sum = c.sum + nd.pos; } }
        st = en;
    }
    let mut seen = vec![false; n];
    for id in 0..n {
        let r = sw.find(id);
        if seen.get(r) == Some(&false) { set(&mut seen, r, true); if sw.cs.get(r).is_some_and(|c| !c.port) { sw.rec(r, mx + 0.5 * cell, &mut out); } }
    }
    out.sort_by(|a, b| b.volume_mm3.total_cmp(&a.volume_mm3).then_with(|| a.id.cmp(&b.id)));
    for (i, p) in out.iter_mut().enumerate() { p.id = i; }
    out
}
fn fill_curve(nodes: &[VNode], cell: f64) -> Res<Vec<(f64, f64)>> {
    if nodes.is_empty() { return Ok(Vec::new()); }
    let (cv, beps, mut hs) = (cell * cell * cell, BEPS * cell.max(1.0), nodes.iter().map(|v| v.h).collect::<Vec<_>>());
    hs.sort_by(f64::total_cmp);
    let (mut sl, mut i) = (Vec::new(), 0);
    while let Some(&h0) = hs.get(i) {
        let mut j = i + 1;
        while hs.get(j).is_some_and(|&h| (h - h0).abs() <= beps) { j += 1; }
        sl.push((h0, fnum(j - i)? * cv)); i = j;
    }
    let (fh, lh, last) = (sl.first().map_or(0.0, |s| s.0), sl.last().map_or(0.0, |s| s.0), sl.len());
    let hf = |a: f64, b: f64| (0.5 * (b - a)).min(0.5 * cell);
    let h0 = if last >= 2 { hf(fh, sl.get(1).map_or(fh + cell, |s| s.0)) } else { 0.5 * cell };
    let h1 = if last >= 2 { hf(sl.get(last - 2).map_or(lh - cell, |s| s.0), lh) } else { 0.5 * cell };
    let (mut out, mut cum) = (vec![(fh - h0, 0.0)], 0.0);
    for (k, &(h, dv)) in sl.iter().enumerate() {
        cum += dv;
        out.push((if k + 1 == last { h + h1 } else { 0.5 * (h + sl.get(k + 1).map_or(h + cell, |s| s.0)) }, cum));
    }
    Ok(out)
}
fn tri_area(a: Vec3, b: Vec3, c: Vec3) -> f64 { 0.5 * (b - a).cross(c - a).norm() }
fn tet_vol(o: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f64 { (a - o).dot((b - o).cross(c - o)) / 6.0 }
fn eval_probe(p: &ImmersionProbe, g: Vec3, fh: f64) -> Res<ProbeImmersion> {
    if p.triangles.is_empty() { return Err(PhysicsError::EmptyModel { context: "probe" }); }
    let (o, mut lo, mut hi, mut ta, mut wa, mut st, mut ss) = (g.scale(-fh), f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0, 0.0, 0.0);
    for &[r0, r1, r2] in &p.triangles {
        let t = [v3(r0, "probe")?, v3(r1, "probe")?, v3(r2, "probe")?];
        for v in t { let h = -g.dot(v); lo = lo.min(h); hi = hi.max(h); }
        ta += tri_area(t[0], t[1], t[2]); st += tet_vol(o, t[0], t[1], t[2]);
        let (d, mut pl) = ([-g.dot(t[0]) - fh, -g.dot(t[1]) - fh, -g.dot(t[2]) - fh], Vec::with_capacity(4));
        for k in 0..3 {
            let (Some(&a), Some(&b), Some(&da), Some(&db)) = (t.get(k), t.get((k + 1) % 3), d.get(k), d.get((k + 1) % 3)) else { continue };
            if da <= 0.0 { pl.push(a); }
            if (da <= 0.0) != (db <= 0.0) && (da - db).abs() > EPS { pl.push(a + (b - a).scale((da / (da - db)).clamp(0.0, 1.0))); }
        }
        let subs: &[[Vec3; 3]] = match pl.as_slice() { [a, b, c] => &[[*a, *b, *c]], [a, b, c, e] => &[[*a, *b, *c], [*a, *c, *e]], _ => &[] };
        for &[a, b, c] in subs { wa += tri_area(a, b, c); ss += tet_vol(o, a, b, c); }
    }
    let sg = if st < 0.0 { -1.0 } else { 1.0 };
    let (tv, iv) = ((st * sg).max(0.0), (ss * sg).clamp(0.0, (st * sg).max(0.0)));
    Ok(ProbeImmersion {
        name: p.name.clone(), total_volume_mm3: tv, immersed_volume_mm3: iv,
        immersed_fraction: if tv > EPS { (iv / tv).clamp(0.0, 1.0) } else { 0.0 },
        immersed_depth_mm: (fh - lo).clamp(0.0, (hi - lo).max(0.0)),
        wetted_area_fraction: if ta > EPS { (wa / ta).clamp(0.0, 1.0) } else { 0.0 },
        min_height: lo, max_height: hi,
    })
}
pub fn analyze_void_topology(shell_tris: &[[[f64; 3]; 3]], ports: &[VoidBoundaryPort], probes: &[ImmersionProbe], cfg: &VoidConfig) -> Res<VoidReport> {
    if !cfg.cell_size.is_finite() || cfg.cell_size <= 0.0 { return Err(inv("cell_size", cfg.cell_size)); }
    if !cfg.persistence_mm.is_finite() || cfg.persistence_mm < 0.0 { return Err(inv("persistence_mm", cfg.persistence_mm)); }
    if let Some(h) = cfg.fill_height && !h.is_finite() { return Err(PhysicsError::NonFiniteValue { context: "fill_height" }); }
    let gv = v3(cfg.gravity_dir, "gravity_dir")?;
    let gn = gv.norm();
    if gn <= EPS { return Err(inv("gravity_dir_norm", gn)); }
    let (gu, (mesh, bvh)) = (gv.scale(1.0 / gn), build_mesh(shell_tris)?);
    let (bb, c, pad) = (me(mesh.aabb())?, cfg.cell_size, (1.0 + SHIFT) * cfg.cell_size);
    let d = [cells_for(bb.max.x - bb.min.x + 2.0 * pad, c)?, cells_for(bb.max.y - bb.min.y + 2.0 * pad, c)?, cells_for(bb.max.z - bb.min.z + 2.0 * pad, c)?];
    let g = Grid { o: Vec3::new(bb.min.x - pad, bb.min.y - pad, bb.min.z - pad), d, c };
    if g.total() > MAX_CELLS { return Err(inv("grid_cell_limit", fnum(g.total())?)); }
    let open = open_edges(g, &mesh, &bvh)?;
    let vids = extract_void(g, &open, &mesh, &bvh)?;
    if vids.is_empty() { return Err(PhysicsError::EmptyModel { context: "void" }); }
    let (mut imap, mut nodes) = (vec![usize::MAX; g.total()], Vec::with_capacity(vids.len()));
    for (loc, &gid) in vids.iter().enumerate() {
        if let Some(s) = imap.get_mut(gid) { *s = loc; }
        let pos = g.ctr(g.xyz(gid))?;
        nodes.push(VNode { pos, h: -gu.dot(pos) });
    }
    let (mut adj, mut nbs) = (Vec::with_capacity(vids.len()), Vec::with_capacity(6));
    for &gid in &vids {
        push_nbs(g, open.get(gid).copied().unwrap_or(0), g.xyz(gid), &mut nbs);
        adj.push(nbs.iter().filter_map(|&nb| imap.get(nb).copied().filter(|&l| l != usize::MAX)).collect());
    }
    let dp = find_trapped(&nodes, &adj, &map_ports(&nodes, ports, PortKind::Drain, c)?, c, cfg.persistence_mm, false);
    let ap = find_trapped(&nodes, &adj, &map_ports(&nodes, ports, PortKind::Vent, c)?, c, cfg.persistence_mm, true);
    let (curve, vol) = (fill_curve(&nodes, c)?, fnum(nodes.len())? * c * c * c);
    let fh = cfg.fill_height.unwrap_or_else(|| 0.5 * (curve.first().map_or(0.0, |p| p.0) + curve.last().map_or(0.0, |p| p.0)));
    let pr = probes.iter().map(|p| eval_probe(p, gu, fh)).collect::<Res<Vec<_>>>()?;
    let (drainable, ventable) = (dp.is_empty(), ap.is_empty());
    Ok(VoidReport {
        schema: "arc.void_reeb.0.1.0".into(), gravity_dir: [gu.x, gu.y, gu.z], cell_size: c, persistence_mm: cfg.persistence_mm,
        grid_dims: d, void_voxel_count: nodes.len(), total_void_volume_mm3: vol, total_void_volume_ml: vol * 1e-3,
        fill_curve: curve, trapped_drain_pockets: dp, trapped_air_pockets: ap, probe_immersions: pr, drainable, ventable,
    })
}
