mod raw;

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use self::raw::{build_extrude_raw, build_turn_raw, outline_to_profile};
use super::Shape;
use crate::geom::{
    LoftSection, SolidTriSurface, SweepOptions, TopoId, Vec3, loft_sections, shell_solid,
    sweep_profile_with_holes,
};
use crate::solid::curve::Curve;
use crate::solid::kind::{FeatureKind, TaggedCurve};
use crate::solid::outline::Outline;
use crate::solid::vector::{Box3, V3};

const SHARP_DOT: f64 = 0.906_307_787;
const RAY_EPS: f64 = 1e-11;
const HIT_MERGE: f64 = 1e-8;
static EMPTY_OUTLINE: Outline = Outline {
    vertices: Vec::new(),
};

pub(crate) fn empty_outline() -> &'static Outline {
    &EMPTY_OUTLINE
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapeMesh {
    pub(crate) points: Vec<V3>,
    pub(crate) faces: Vec<[usize; 3]>,
    pub(crate) on: Vec<usize>,
    pub(crate) normals: Vec<V3>,
    pub(crate) bounds: Box3,
}

fn to_v3(p: Vec3) -> V3 {
    V3::new(p.x, p.y, p.z)
}

fn to_vec3(p: V3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

fn from_solid_surface(solid: &SolidTriSurface, op: &str, hole_count: usize) -> Option<ShapeMesh> {
    let points: Vec<V3> = solid.positions.iter().copied().map(to_v3).collect();
    let mut faces = Vec::with_capacity(solid.triangles.len());
    let mut on = Vec::with_capacity(solid.triangles.len());
    let mut topo_map: BTreeMap<TopoId, usize> = BTreeMap::new();
    let mut next_id = 0_usize;
    let known = |op: &str, tag: &str, sub: &str| TopoId::derive(op, tag, sub).ok();
    let start_topo = match op {
        "loft" => known("shape.loft", "loft.cap.start", "s0"),
        "sweep" => known("shape.sweep", "sweep.cap.start", "s0"),
        _ => None,
    };
    let end_topo = match op {
        "loft" => known("shape.loft", "loft.cap.end", "s1"),
        "sweep" => known("shape.sweep", "sweep.cap.end", "s1"),
        _ => None,
    };
    for (tri, &topo) in solid.triangles.iter().zip(&solid.face_topos) {
        let mut f = [0_usize; 3];
        for (slot, &idx) in f.iter_mut().zip(tri) {
            *slot = usize::try_from(idx).ok()?;
        }
        let surf = if Some(topo) == start_topo {
            match op {
                "loft" => 1,
                "sweep" => hole_count + 1,
                _ => 0,
            }
        } else if Some(topo) == end_topo {
            match op {
                "loft" => 2,
                "sweep" => hole_count + 2,
                _ => 0,
            }
        } else if op == "loft" || op == "sweep" {
            0
        } else if let Some(&id) = topo_map.get(&topo) {
            id
        } else {
            let id = next_id;
            next_id += 1;
            let _ = topo_map.insert(topo, id);
            id
        };
        faces.push(f);
        on.push(surf);
    }
    ShapeMesh::from_parts(points, faces, on)
}

fn to_solid_surface(mesh: &ShapeMesh, op: &str) -> Option<(SolidTriSurface, BTreeMap<usize, TopoId>)> {
    let positions: Vec<Vec3> = mesh.points.iter().copied().map(to_vec3).collect();
    let mut triangles = Vec::with_capacity(mesh.faces.len());
    let mut face_topos = Vec::with_capacity(mesh.faces.len());
    let mut surf_to_topo: BTreeMap<usize, TopoId> = BTreeMap::new();
    for (face, &surf) in mesh.faces.iter().zip(&mesh.on) {
        let mut tri = [0_u32; 3];
        for (slot, &idx) in tri.iter_mut().zip(face) {
            *slot = u32::try_from(idx).ok()?;
        }
        let topo = if let Some(&known) = surf_to_topo.get(&surf) {
            known
        } else {
            let derived = TopoId::derive(op, "surface", &format!("{surf}")).ok()?;
            let _ = surf_to_topo.insert(surf, derived);
            derived
        };
        triangles.push(tri);
        face_topos.push(topo);
    }
    let solid = SolidTriSurface::build(positions, triangles, face_topos).ok()?;
    Some((solid, surf_to_topo))
}

fn face_normal(points: &[V3], f: [usize; 3]) -> V3 {
    let a = points.get(f[0]).copied().unwrap_or_default();
    let b = points.get(f[1]).copied().unwrap_or_default();
    let c = points.get(f[2]).copied().unwrap_or_default();
    let raw = (b - a).cross(c - a);
    let len = raw.size();
    if len > 1e-18 { raw * (1.0 / len) } else { V3::default() }
}

fn default_sag(shape: &Shape) -> f64 {
    let span = shape.rough_bounds().map_or(10.0, |b| b.size().size());
    (span * 1e-3).clamp(0.01, 0.5)
}

impl ShapeMesh {
    pub(super) fn from_parts(points: Vec<V3>, faces: Vec<[usize; 3]>, on: Vec<usize>) -> Option<Self> {
        let bounds = Box3::around(points.iter().copied())?;
        let normals: Vec<V3> = faces.iter().map(|&f| face_normal(&points, f)).collect();
        Some(Self {
            points,
            faces,
            on,
            normals,
            bounds,
        })
    }

    pub(crate) fn build(shape: &Shape, sag: Option<f64>) -> Option<Self> {
        let sag = sag.unwrap_or_else(|| default_sag(shape));
        match shape {
            Shape::Extrude { outline, length } => build_extrude_raw(outline, *length, sag),
            Shape::Turn { outline, sweep } => build_turn_raw(outline, *sweep, sag),
            Shape::Loft {
                sections,
                steps,
                smooth,
            } => {
                let secs: Vec<LoftSection> = sections
                    .iter()
                    .map(|ring| LoftSection::new(ring.iter().copied().map(to_vec3).collect()))
                    .collect();
                let solid =
                    loft_sections("shape.loft", &secs, (*steps).max(1), *smooth, true).ok()?;
                from_solid_surface(&solid, "loft", 0)
            }
            Shape::Sweep {
                outline,
                holes,
                path,
                twist,
                scale,
            } => {
                let outer = outline_to_profile(outline, sag)?;
                let mut hole_profiles = Vec::with_capacity(holes.len());
                for hole in holes {
                    hole_profiles.push(outline_to_profile(hole, sag)?);
                }
                let path_v3: Vec<Vec3> = path.iter().copied().map(to_vec3).collect();
                let opts = SweepOptions {
                    twist_rad: *twist,
                    scale_end: *scale,
                    arc_segs: 1,
                    closed_caps: true,
                };
                let solid = sweep_profile_with_holes(
                    "shape.sweep",
                    &outer,
                    &hole_profiles,
                    &path_v3,
                    opts,
                )
                .ok()?;
                from_solid_surface(&solid, "sweep", holes.len())
            }
            Shape::Shell {
                inner,
                thickness,
                open,
            } => {
                let base = Self::build(inner, Some(sag))?;
                let (solid, surf_to_topo) = to_solid_surface(&base, "shape.shell")?;
                let open_topos: Vec<TopoId> = open
                    .iter()
                    .filter_map(|idx| surf_to_topo.get(idx).copied())
                    .collect();
                let shelled =
                    shell_solid("shape.shell", &solid, *thickness, &open_topos).ok()?;
                let mut rev: BTreeMap<TopoId, usize> = BTreeMap::new();
                for (&id, &topo) in &surf_to_topo {
                    let _ = rev.insert(topo, id);
                }
                let mut next_id = surf_to_topo.keys().copied().max().map_or(0, |m| m + 1);
                let points: Vec<V3> = shelled.positions.iter().copied().map(to_v3).collect();
                let mut faces = Vec::with_capacity(shelled.triangles.len());
                let mut on = Vec::with_capacity(shelled.triangles.len());
                for (tri, &topo) in shelled.triangles.iter().zip(&shelled.face_topos) {
                    let mut f = [0_usize; 3];
                    for (slot, &idx) in f.iter_mut().zip(tri) {
                        *slot = usize::try_from(idx).ok()?;
                    }
                    let surf = if let Some(&id) = rev.get(&topo) {
                        id
                    } else {
                        let id = next_id;
                        next_id += 1;
                        let _ = rev.insert(topo, id);
                        id
                    };
                    faces.push(f);
                    on.push(surf);
                }
                Self::from_parts(points, faces, on)
            }
        }
    }

    pub(crate) fn spans_into(
        &self,
        from: V3,
        way: V3,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        hits.clear();
        out.clear();
        let mut events: Vec<(f64, i32)> = Vec::new();
        for (face, &normal) in self.faces.iter().zip(&self.normals) {
            let Some(t) = self.hit_tri(*face, from, way) else {
                continue;
            };
            let dot = normal.dot(way);
            if dot.abs() < 1e-12 {
                continue;
            }
            events.push((t, if dot < 0.0 { 1 } else { -1 }));
        }
        if events.is_empty() {
            return;
        }
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut depth = 0_i32;
        let mut start = 0.0_f64;
        for (t, delta) in events {
            let prev = depth;
            depth += delta;
            if prev <= 0 && depth > 0 {
                start = t;
            } else if prev > 0 && depth <= 0 && t - start > HIT_MERGE {
                match out.last_mut() {
                    Some(last) if start - last.1 < HIT_MERGE => last.1 = t,
                    _ => out.push((start, t)),
                }
            }
        }
    }

    fn hit_tri(&self, face: [usize; 3], from: V3, way: V3) -> Option<f64> {
        let a = self.points.get(face[0]).copied()?;
        let b = self.points.get(face[1]).copied()?;
        let c = self.points.get(face[2]).copied()?;
        let e1 = b - a;
        let e2 = c - a;
        let h = way.cross(e2);
        let det = e1.dot(h);
        if det.abs() < RAY_EPS {
            return None;
        }
        let inv = 1.0 / det;
        let s = from - a;
        let u = inv * s.dot(h);
        if !(-1e-9..=1.0 + 1e-9).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = inv * way.dot(q);
        if v < -1e-9 || u + v > 1.0 + 1e-9 {
            return None;
        }
        Some(inv * e2.dot(q))
    }

    pub(crate) fn contains(&self, p: V3) -> bool {
        if !self.bounds.holds(p, 1e-9) {
            return false;
        }
        static RAY: OnceLock<V3> = OnceLock::new();
        let way = *RAY.get_or_init(|| V3::new(0.816_496_58, 0.408_248_29, 0.408_248_29).unit());
        let mut nearest = f64::INFINITY;
        let mut hit_exit = false;
        for (face, &normal) in self.faces.iter().zip(&self.normals) {
            let Some(t) = self.hit_tri(*face, p, way) else {
                continue;
            };
            if t > 1e-9 && t < nearest {
                nearest = t;
                hit_exit = normal.dot(way) > 0.0;
            }
        }
        hit_exit
    }

    fn edge_map(&self) -> HashMap<(usize, usize), Vec<usize>> {
        let mut map: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (fi, &f) in self.faces.iter().enumerate() {
            for (u, v) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
                let key = if u <= v { (u, v) } else { (v, u) };
                map.entry(key).or_default().push(fi);
            }
        }
        map
    }

    pub(crate) fn edges_with_kinds(&self, base: FeatureKind) -> Vec<TaggedCurve> {
        let mut out = Vec::new();
        for ((u, v), adj) in self.edge_map() {
            let sharp = match adj.as_slice() {
                [_] => true,
                [f0, f1, ..] => {
                    let s0 = self.on.get(*f0).copied().unwrap_or(0);
                    let s1 = self.on.get(*f1).copied().unwrap_or(0);
                    let n0 = self.normals.get(*f0).copied().unwrap_or_default();
                    let n1 = self.normals.get(*f1).copied().unwrap_or_default();
                    s0 != s1 || n0.dot(n1) < SHARP_DOT
                }
                [] => false,
            };
            if sharp
                && let (Some(&a), Some(&b)) = (self.points.get(u), self.points.get(v))
            {
                out.push(TaggedCurve {
                    curve: Curve::Line { a, b },
                    kind: base,
                });
            }
        }
        out
    }

    pub(crate) fn silhouettes_with_kinds(&self, way: V3, base: FeatureKind) -> Vec<TaggedCurve> {
        let mut out = Vec::new();
        for ((u, v), adj) in self.edge_map() {
            if let [f0, f1] = adj.as_slice() {
                let s0 = self.on.get(*f0).copied().unwrap_or(0);
                let s1 = self.on.get(*f1).copied().unwrap_or(0);
                let n0 = self.normals.get(*f0).copied().unwrap_or_default();
                let n1 = self.normals.get(*f1).copied().unwrap_or_default();
                if s0 == s1
                    && n0.dot(n1) >= SHARP_DOT
                    && (n0.dot(way) > 0.0) != (n1.dot(way) > 0.0)
                    && let (Some(&a), Some(&b)) = (self.points.get(u), self.points.get(v))
                {
                    out.push(TaggedCurve {
                        curve: Curve::Line { a, b },
                        kind: base,
                    });
                }
            }
        }
        out
    }

    pub(crate) fn slice_plane(&self, at: V3, toward: V3) -> Vec<Curve> {
        let mut out = Vec::new();
        let off = toward.dot(at);
        for &f in &self.faces {
            let (Some(&a), Some(&b), Some(&c)) =
                (self.points.get(f[0]), self.points.get(f[1]), self.points.get(f[2]))
            else {
                continue;
            };
            let da = toward.dot(a) - off;
            let db = toward.dot(b) - off;
            let dc = toward.dot(c) - off;
            let mut hits: Vec<V3> = Vec::with_capacity(2);
            for (p0, d0, p1, d1) in [(a, da, b, db), (b, db, c, dc), (c, dc, a, da)] {
                if (d0 >= 0.0) != (d1 >= 0.0) {
                    let denom = d0 - d1;
                    if denom.abs() > 1e-12 {
                        let t = (d0 / denom).clamp(0.0, 1.0);
                        let p = p0 + (p1 - p0) * t;
                        if hits.iter().all(|q| (*q - p).size() > 1e-9) {
                            hits.push(p);
                        }
                    }
                }
            }
            if let [p0, p1] = hits.as_slice() {
                out.push(Curve::Line { a: *p0, b: *p1 });
            }
        }
        out
    }
}
