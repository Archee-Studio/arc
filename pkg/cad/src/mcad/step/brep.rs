use std::collections::HashMap;

use arc_kernel::mesh::{Brep, Edge, Face, Line, Shell, Surface};
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
mod hairpin;
use crate::mcad::step::heal::heal_brep;
use self::hairpin::collapse_cap_hairpins;
use crate::mcad::step::seam::{collapsible_dots, max_vertex_surface_error, outer_bound_index};
use crate::mcad::step::instance::{
    BrepTopoKey, RigidFrame, canonical_frame, format_coords_list, format_triangulated_face,
    match_rigid, pt_key, real, real_angle, topo_key,
};
use crate::mcad::step::tess::{TessSolid, should_tessellate, tessellate_brep};
use crate::mcad::{GENERATOR, STEP_SCHEMA_AP242};

type Triple = (String, String, String);

#[derive(Debug, Default)]
struct Book {
    lines: Vec<String>,
    points_q: HashMap<(i64, i64, i64), usize>,
    points: HashMap<Triple, usize>,
    dirs_q: HashMap<(i64, i64, i64), usize>,
    dirs: HashMap<Triple, usize>,
    vectors: HashMap<usize, usize>,
    frames: HashMap<(usize, usize, usize), usize>,
    lines_map: HashMap<(usize, usize), usize>,
    circles: HashMap<(usize, String), usize>,
    vertices: HashMap<usize, usize>,
    planes: HashMap<usize, usize>,
    cylinders: HashMap<(usize, String), usize>,
    cones: HashMap<(usize, String, String), usize>,
    spheres: HashMap<(usize, String), usize>,
    tori: HashMap<(usize, String, String), usize>,
}

const QUANT_LIMIT: f64 = 9.0e8;
const QUANT_SCALE: f64 = 1.0e10;

fn quant_f64(value: f64) -> Option<i64> {
    if !value.is_finite() || value.abs() > QUANT_LIMIT {
        return None;
    }
    let clean = if value.abs() < 1e-12 { 0.0 } else { value };
    let scaled = (clean * QUANT_SCALE).round();
    if scaled == 0.0 {
        return Some(0);
    }
    let text = format!("{scaled:.0}");
    text.parse::<i64>().ok()
}

fn quant_triple(p: V3) -> Option<(i64, i64, i64)> {
    Some((quant_f64(p.x)?, quant_f64(p.y)?, quant_f64(p.z)?))
}

fn words(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            '\'' => "''".to_owned(),
            '\\' => "\\\\".to_owned(),
            ' '..='~' => letter.to_string(),
            _ => format!("\\X4\\{:08X}\\X0\\", u32::from(letter)),
        })
        .collect()
}

fn list(items: &[usize]) -> String {
    let mut out = String::with_capacity(items.len().saturating_mul(9).saturating_add(2));
    out.push('(');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('#');
        out.push_str(&item.to_string());
    }
    out.push(')');
    out
}

macro_rules! sign {
    ($flag:expr) => {
        if $flag { ".T." } else { ".F." }
    };
}

const TINY: f64 = 1e-12;
const DOT: f64 = 1e-9;

fn dedup_points(points: &[V3]) -> Vec<V3> {
    let mut clean: Vec<V3> = Vec::with_capacity(points.len());
    for &p in points {
        if clean.last().is_none_or(|prev| (p - *prev).size() >= TINY) {
            clean.push(p);
        }
    }
    clean
}

fn grips(points: &[V3]) -> (Vec<V3>, Vec<f64>) {
    let points = dedup_points(points);
    if points.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let closed = match (points.first(), points.last()) {
        (Some(first), Some(last)) => points.len() >= 3 && (*first - *last).size() < 1e-9,
        _ => false,
    };
    let count = points.len();
    let at = |index: usize| points.get(index).copied().unwrap_or_default();
    let slope = |index: usize| {
        let (before, after) = match (index, closed) {
            (0, true) => (at(count - 2), at(1)),
            (0, false) => return None,
            (index, true) if index + 1 == count => (at(count - 2), at(1)),
            (index, false) if index + 1 == count => return None,
            (index, _) => (at(index - 1), at(index + 1)),
        };
        let here = at(index);
        let (a, b) = ((here - before).size(), (after - here).size());
        if !a.is_finite() || !b.is_finite() || a < TINY || b < TINY || a + b < TINY {
            return None;
        }
        let mixed = (here - before) * (b / a) + (after - here) * (a / b);
        Some(mixed * (1.0 / (a + b)))
    };
    let mut out = vec![at(0)];
    let (mut knots, mut reach) = (vec![0.0], 0.0);
    for i in 1..count {
        let (a, b) = (at(i - 1), at(i));
        let sz = (b - a).size();
        if !sz.is_finite() || sz < TINY { continue; }
        let ch = (b - a) * (1.0 / sz);
        let (fr, to) = (slope(i - 1), slope(i));
        let mr = |o: Option<V3>| o.map_or(ch, |w| ch * (2.0 * ch.dot(w)) - w);
        out.extend([a + fr.unwrap_or_else(|| mr(to)) * (sz / 3.0), b - to.unwrap_or_else(|| mr(fr)) * (sz / 3.0), b]);
        reach += sz;
        knots.push(reach);
    }
    (out, knots)
}

macro_rules! intern {
    ($map:expr, $key:expr, $self:expr, $body:expr) => {{
        let key = $key;
        if let Some(&id) = $map.get(&key) {
            id
        } else {
            let body = $body;
            let id = $self.add(&body);
            $map.insert(key, id);
            id
        }
    }};
}

impl Book {
    fn add(&mut self, body: &str) -> usize {
        let next = self.lines.len() + 1;
        self.lines.push(format!("#{next}={body};\n"));
        next
    }

    fn point(&mut self, p: V3) -> usize {
        if let Some(qk) = quant_triple(p) {
            if let Some(&id) = self.points_q.get(&qk) {
                return id;
            }
            let key = pt_key(p);
            let id = self.add(&format!("CARTESIAN_POINT('',({},{},{}))", key.0, key.1, key.2));
            self.points_q.insert(qk, id);
            return id;
        }
        let key = pt_key(p);
        let body = format!("CARTESIAN_POINT('',({},{},{}))", key.0, key.1, key.2);
        intern!(self.points, key, self, body)
    }

    fn way(&mut self, v: V3) -> usize {
        if let Some(qk) = quant_triple(v) {
            if let Some(&id) = self.dirs_q.get(&qk) {
                return id;
            }
            let key = pt_key(v);
            let id = self.add(&format!("DIRECTION('',({},{},{}))", key.0, key.1, key.2));
            self.dirs_q.insert(qk, id);
            return id;
        }
        let key = pt_key(v);
        let body = format!("DIRECTION('',({},{},{}))", key.0, key.1, key.2);
        intern!(self.dirs, key, self, body)
    }

    fn vector(&mut self, v: V3) -> usize {
        let dir = self.way(v);
        intern!(self.vectors, dir, self, format!("VECTOR('',#{dir},1.)"))
    }

    fn vertex(&mut self, p: V3) -> usize {
        let pt = self.point(p);
        intern!(self.vertices, pt, self, format!("VERTEX_POINT('',#{pt})"))
    }

    fn frame(&mut self, at: V3, axis: V3, side: V3) -> usize {
        let key = (self.point(at), self.way(axis), self.way(side));
        let body = format!("AXIS2_PLACEMENT_3D('',#{},#{},#{})", key.0, key.1, key.2);
        intern!(self.frames, key, self, body)
    }

    fn line(&mut self, at: V3, dir: V3) -> usize {
        let key = (self.point(at), self.vector(dir));
        let body = format!("LINE('',#{},#{})", key.0, key.1);
        intern!(self.lines_map, key, self, body)
    }

    fn circle(&mut self, at: V3, normal: V3, side: V3, radius: f64) -> usize {
        let key = (self.frame(at, normal, side), real(radius));
        let body = format!("CIRCLE('',#{},{})", key.0, key.1);
        intern!(self.circles, key, self, body)
    }

    fn surface(&mut self, surface: &Surface) -> usize {
        match *surface {
            Surface::Plane { at, normal } => {
                let frame = self.frame(at, normal, normal.normal());
                intern!(self.planes, frame, self, format!("PLANE('',#{frame})"))
            }
            Surface::Cylinder { at, axis, radius } => {
                let key = (self.frame(at, axis, axis.normal()), real(radius));
                let body = format!("CYLINDRICAL_SURFACE('',#{},{})", key.0, key.1);
                intern!(self.cylinders, key, self, body)
            }
            Surface::Cone { at, axis, radius, slope } => {
                let axis = axis * slope.signum();
                let key = (
                    self.frame(at, axis, axis.normal()),
                    real(radius),
                    real_angle(slope.abs().atan()),
                );
                let body = format!("CONICAL_SURFACE('',#{},{},{})", key.0, key.1, key.2);
                intern!(self.cones, key, self, body)
            }
            Surface::Sphere { at, radius } => {
                let key = (self.frame(at, V3::Z, V3::X), real(radius));
                let body = format!("SPHERICAL_SURFACE('',#{},{})", key.0, key.1);
                intern!(self.spheres, key, self, body)
            }
            Surface::Torus { at, axis, major, minor } => {
                let key = (self.frame(at, axis, axis.normal()), real(major), real(minor));
                let body = format!("TOROIDAL_SURFACE('',#{},{},{})", key.0, key.1, key.2);
                intern!(self.tori, key, self, body)
            }
        }
    }

    fn edge(&mut self, edge: &Edge, corners: &[usize]) -> Result<usize, &'static str> {
        let first = *edge.points.first().ok_or("edge has no points")?;
        let last = *edge.points.last().ok_or("edge has no points")?;
        let curve = match &edge.line {
            Line::Straight => self.line(first, (last - first).unit()),
            Line::Circle { at, normal, radius } => {
                let n = normal.unit();
                let rad = first - *at;
                let proj = rad - n * rad.dot(n);
                let side = if proj.size() > TINY { proj.unit() } else { n.normal() };
                self.circle(*at, n, side, *radius)
            }
            Line::Free => {
                let (grips, knots) = grips(&edge.points);
                if grips.len() < 4 || knots.len() < 2 {
                    return Err("degenerate freeform edge");
                }
                let grips: Vec<usize> = grips.into_iter().map(|p| self.point(p)).collect();
                let last = knots.len() - 1;
                let many: Vec<&str> = (0..knots.len())
                    .map(|i| if i == 0 || i == last { "4" } else { "3" })
                    .collect();
                let knots: Vec<String> = knots.into_iter().map(real).collect();
                self.add(&format!(
                    "B_SPLINE_CURVE_WITH_KNOTS('',3,{},.UNSPECIFIED.,{},.F.,({}),({}),.UNSPECIFIED.)",
                    list(&grips),
                    sign!(edge.ends.0 == edge.ends.1),
                    many.join(","),
                    knots.join(",")
                ))
            }
        };
        let a = corners.get(edge.ends.0).ok_or("edge start vertex out of range")?;
        let b = corners.get(edge.ends.1).ok_or("edge end vertex out of range")?;
        Ok(self.add(&format!("EDGE_CURVE('',#{a},#{b},#{curve},.T.)")))
    }

    fn face(&mut self, part: &str, f: &Face, es: &[Option<usize>], re: &[Edge], rc: &[V3]) -> Result<usize, StepError> {
        let outer = outer_bound_index(f, re, rc);
        let mut bounds = Vec::new();
        for (li, ring) in f.loops.iter().enumerate() {
            let mut sides = Vec::with_capacity(ring.len());
            for (ei, along) in ring {
                let Some(e) = es.get(*ei).ok_or_else(|| StepError::MissingEdge { part: part.to_owned(), index: *ei })? else { continue };
                sides.push(self.add(&format!("ORIENTED_EDGE('',*,*,#{e},{})", sign!(*along))));
            }
            if sides.is_empty() && !ring.is_empty() { continue; }
            let lp = self.add(&format!("EDGE_LOOP('',{})", list(&sides)));
            let k = if outer == Some(li) { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(self.add(&format!("{k}('',#{lp},.T.)")));
        }
        if bounds.is_empty() {
            let at = match f.surface {
                Surface::Torus { at, axis, major, minor } => at + axis.normal() * (major + minor),
                Surface::Sphere { at, radius } => at + V3::Z * radius,
                Surface::Plane { at, .. } | Surface::Cylinder { at, .. } | Surface::Cone { at, .. } => at,
            };
            let v = self.vertex(at);
            let lp = self.add(&format!("VERTEX_LOOP('',#{v})"));
            bounds.push(self.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)")));
        }
        let s = self.surface(&f.surface);
        Ok(self.add(&format!("ADVANCED_FACE('',{},#{s},{})", list(&bounds), sign!(f.outward))))
    }

    fn solids(&mut self, name: &str, healed: &Brep) -> Result<Vec<usize>, StepError> {
        let brep_cow = collapse_cap_hairpins(healed);
        let brep = brep_cow.as_ref();
        let can_drop = collapsible_dots(brep, DOT);
        let mut corners: Vec<usize> = brep.corners.iter().map(|p| self.vertex(*p)).collect();
        let mut edges = Vec::with_capacity(brep.edges.len());
        for (idx, edge) in brep.edges.iter().enumerate() {
            if can_drop.get(idx).copied().unwrap_or(false)
                && let (Some(&kept), Some(&gone)) = (corners.get(edge.ends.0), corners.get(edge.ends.1))
            {
                for corner in corners.iter_mut().filter(|c| **c == gone) {
                    *corner = kept;
                }
            }
        }
        for (index, edge) in brep.edges.iter().enumerate() {
            if can_drop.get(index).copied().unwrap_or(false) {
                edges.push(None);
                continue;
            }
            let id = self.edge(edge, &corners).map_err(|reason| StepError::Edge {
                part: name.to_owned(),
                index,
                reason,
            })?;
            edges.push(Some(id));
        }
        let mut shells = Vec::new();
        for shell in &brep.shells {
            let mut faces = Vec::with_capacity(shell.faces.len());
            for face in &shell.faces {
                faces.push(self.face(name, face, &edges, &brep.edges, &brep.corners)?);
            }
            shells.push(self.add(&format!("CLOSED_SHELL('',{})", list(&faces))));
        }
        let holds = |outer: &Shell, inner: &Shell| {
            let (a, b) = (inner.low - outer.low, outer.high - inner.high);
            [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|gap| *gap > 0.0)
        };
        let name_esc = words(name);
        let mut out = Vec::new();
        for (shell, id) in brep.shells.iter().zip(&shells) {
            if shell.volume <= 0.0 {
                continue;
            }
            let voids: Vec<usize> = brep
                .shells
                .iter()
                .zip(&shells)
                .filter(|(inner, _)| inner.volume < 0.0 && holds(shell, inner))
                .map(|(_, inner)| self.add(&format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.T.)")))
                .collect();
            out.push(if voids.is_empty() {
                self.add(&format!("MANIFOLD_SOLID_BREP('{name_esc}',#{id})"))
            } else {
                self.add(&format!("BREP_WITH_VOIDS('{name_esc}',#{id},{})", list(&voids)))
            });
        }
        if out.is_empty() {
            return Err(StepError::EmptySolid { part: name.to_owned() });
        }
        Ok(out)
    }

    fn tessellated(&mut self, name: &str, tess: &TessSolid) -> Result<usize, StepError> {
        let coords = self.add(&format_coords_list(&tess.points)?);
        let esc = words(name);
        let face = self.add(&format_triangulated_face(&esc, coords, tess.points.len(), &tess.triangles)?);
        Ok(self.add(&format!("TESSELLATED_SOLID('{esc}',(#{face}),$)")))
    }

    fn product(&mut self, name: &str, context: (usize, usize)) -> usize {
        let name = words(name);
        let (application, part) = context;
        let product = self.add(&format!("PRODUCT('{name}','{name}','',(#{application}))"));
        self.add(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part','',(#{product}))"));
        let formation = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        self.add(&format!("PRODUCT_DEFINITION('design','',#{formation},#{part})"))
    }
}

struct Proto {
    brep_idx: usize,
    frame: RigidFrame,
}

fn is_pure_faceted(brep: &Brep) -> bool {
    if !should_tessellate(brep) {
        return false;
    }
    let mut has_analytic = false;
    let mut max_loop_edges = 0_usize;
    for shell in &brep.shells {
        for face in &shell.faces {
            if !matches!(face.surface, Surface::Plane { .. }) {
                has_analytic = true;
            }
            for ring in &face.loops {
                max_loop_edges = max_loop_edges.max(ring.len());
            }
        }
    }
    !has_analytic && max_loop_edges <= 4
}

pub(crate) fn step(name: &str, parts: &[(String, Brep)]) -> Result<Vec<u8>, StepError> {
    let mut book = Book::default();
    let app = book.add("APPLICATION_CONTEXT('managed model-based 3D engineering')");
    book.add(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','ap242_managed_model_based_3d_engineering',2020,#{app})"
    ));
    let product = book.add(&format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let part = book.add(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
    let len = book.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let ang = book.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sol = book.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let mut protos: HashMap<BrepTopoKey, Vec<Proto>> = HashMap::new();
    let mut plan: Vec<(usize, Option<(usize, RigidFrame)>)> = Vec::with_capacity(parts.len());
    let mut unique_indices: Vec<usize> = Vec::new();
    let mut proto_frames: Vec<RigidFrame> = Vec::with_capacity(parts.len());
    for (idx, (_, brep)) in parts.iter().enumerate() {
        let key = topo_key(brep);
        let cand_frame = canonical_frame(brep);
        proto_frames.push(cand_frame);
        let found = protos.get(&key).and_then(|group| {
            group.iter().find_map(|proto| {
                let canon_brep = parts.get(proto.brep_idx).map(|(_, b)| b)?;
                let inst_frame = match_rigid(canon_brep, proto.frame, brep, cand_frame)?;
                Some((proto.brep_idx, inst_frame))
            })
        });
        if let Some((canon_idx, inst_frame)) = found {
            plan.push((idx, Some((canon_idx, inst_frame))));
        } else {
            unique_indices.push(idx);
            protos.entry(key).or_default().push(Proto {
                brep_idx: idx,
                frame: cand_frame,
            });
            plan.push((idx, None));
        }
    }
    let healed_unique: Vec<(usize, Brep)> = if unique_indices.len() >= 4 {
        let workers = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1)
            .min(unique_indices.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results: Vec<std::sync::Mutex<Option<Brep>>> =
            (0..unique_indices.len()).map(|_| std::sync::Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let slot = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&part_idx) = unique_indices.get(slot) else { break };
                        let Some((_, brep)) = parts.get(part_idx) else { break };
                        let hb = heal_brep(brep);
                        if let Some(cell) = results.get(slot)
                            && let Ok(mut guard) = cell.lock()
                        {
                            *guard = Some(hb);
                        }
                    }
                });
            }
        });
        unique_indices
            .iter()
            .copied()
            .zip(results)
            .filter_map(|(part_idx, cell)| Some((part_idx, cell.into_inner().ok()??)))
            .collect()
    } else {
        unique_indices
            .iter()
            .copied()
            .filter_map(|part_idx| parts.get(part_idx).map(|(_, b)| (part_idx, heal_brep(b))))
            .collect()
    };
    let mut healed_map: HashMap<usize, Brep> = healed_unique.into_iter().collect();
    let max_err = healed_map
        .values()
        .fold(0.0_f64, |acc, b| acc.max(max_vertex_surface_error(b)));
    let unc = (2.0 * max_err).max(1e-5);
    let near = book.add(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{len},'distance_accuracy_value','')",
        real(unc)
    ));
    let space = book.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{near}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol}))REPRESENTATION_CONTEXT('',''))"
    ));
    let origin = book.frame(V3::default(), V3::Z, V3::X);
    let mut canon_info: HashMap<usize, (usize, usize, Option<usize>, RigidFrame)> = HashMap::new();
    let mut shown: Vec<(&str, usize, usize, usize, usize)> = Vec::with_capacity(parts.len());

    for (idx, match_opt) in plan {
        let Some((path, brep)) = parts.get(idx) else { continue };
        if let Some((canon_idx, inst_frame)) = match_opt
            && let Some((definition, shape, cf_opt, canon_frame)) = canon_info.get_mut(&canon_idx)
        {
            let cf_id = *cf_opt.get_or_insert_with(|| {
                book.frame(canon_frame.origin, canon_frame.axis, canon_frame.side)
            });
            let inst_id = book.frame(inst_frame.origin, inst_frame.axis, inst_frame.side);
            shown.push((path, *definition, *shape, cf_id, inst_id));
            continue;
        }
        let shape = if is_pure_faceted(brep)
            && let Some(tess) = tessellate_brep(brep)
        {
            let ts = book.tessellated(path, &tess)?;
            book.add(&format!(
                "TESSELLATED_SHAPE_REPRESENTATION('{}',(#{origin},#{ts}),#{space})",
                words(path)
            ))
        } else {
            let mut items = vec![origin];
            let hb_owned = healed_map.remove(&idx);
            let hb = hb_owned.as_ref().unwrap_or(brep);
            items.extend(book.solids(path, hb)?);
            book.add(&format!(
                "ADVANCED_BREP_SHAPE_REPRESENTATION('{}',{},#{space})",
                words(path),
                list(&items)
            ))
        };
        let def = book.product(path, (product, part));
        let held = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
        book.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{held},#{shape})"));
        let frame = proto_frames.get(idx).copied().unwrap_or(RigidFrame {
            origin: V3::default(),
            axis: V3::Z,
            side: V3::X,
        });
        canon_info.insert(idx, (def, shape, None, frame));
        shown.push((path, def, shape, origin, origin));
    }

    if shown.len() > 1 {
        let shape = book.add(&format!("SHAPE_REPRESENTATION('{}',(#{origin}),#{space})", words(name)));
        let def = book.product(name, (product, part));
        let held = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
        book.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{held},#{shape})"));
        for (path, child, inner, from_frame, to_frame) in shown {
            let p = words(path);
            let used = book.add(&format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{p}','{p}','',#{def},#{child},$)"
            ));
            let placed = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
            let turn = book.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{from_frame},#{to_frame})"));
            let link = book.add(&format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{inner},#{shape})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{turn})SHAPE_REPRESENTATION_RELATIONSHIP())"
            ));
            book.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{link},#{placed})"));
        }
    }
    let mut book_lines = String::with_capacity(book.lines.len().saturating_mul(64));
    for line in &book.lines {
        book_lines.push_str(line);
    }
    let name = words(name);
    Ok(format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{name}'),'2;1');\nFILE_NAME('{name}.step','2026-01-01T00:00:00',('arc'),('arc'),'{GENERATOR}','{GENERATOR}','');\nFILE_SCHEMA(('{STEP_SCHEMA_AP242}'));\nENDSEC;\nDATA;\n{book_lines}ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes())
}
