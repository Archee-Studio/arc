mod fmt;
mod pmi;
mod pmi_lex;
mod pmi_parse;

pub use pmi::{
    AP242_SCHEMA, PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind,
    parse_step_pmi, step_ap242,
};

use arc_solid::V3;

use self::fmt::{TINY, estimate_bytes, grips, push_f, push_list, push_r, push_seq, push_u, push_w};
use crate::brep::{Brep, Edge, Face, Line, Shell};
use crate::surface::{BsplinePatch, Surface};

#[derive(Debug)]
pub(super) struct Book {
    pub(super) buf: String,
    count: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum StepError {
    #[error("{part}: edge {index} could not be exported: {reason}")]
    Edge {
        part: String,
        index: usize,
        reason: &'static str,
    },
    #[error("{part}: face loop references missing edge {index}")]
    MissingEdge { part: String, index: usize },
    #[error("{part}: has no positive-volume solid shell to export")]
    EmptySolid { part: String },
}

impl Book {
    pub(super) fn new(cap: usize) -> Self {
        Self {
            buf: String::with_capacity(cap),
            count: 0,
        }
    }
    pub(super) fn begin(&mut self, h: &str) -> usize {
        self.count += 1;
        push_r(&mut self.buf, self.count);
        self.buf.push('=');
        self.buf.push_str(h);
        self.count
    }
    pub(super) fn end(&mut self, t: &str) -> usize {
        self.buf.push_str(t);
        self.buf.push_str(";\n");
        self.count
    }
    pub(super) fn r(&mut self, id: usize) {
        push_r(&mut self.buf, id);
    }
    pub(super) fn f(&mut self, v: f64) {
        push_f(&mut self.buf, v);
    }
    pub(super) fn s(&mut self, t: &str) {
        self.buf.push_str(t);
    }
    pub(super) fn w(&mut self, t: &str) {
        push_w(&mut self.buf, t);
    }
    pub(super) fn lit(&mut self, b: &str) -> usize {
        self.begin(b);
        self.end("")
    }
    pub(super) fn r1(&mut self, h: &str, a: usize, t: &str) -> usize {
        self.begin(h);
        self.r(a);
        self.end(t)
    }
    pub(super) fn r2(&mut self, h: &str, a: usize, sep: &str, b: usize, t: &str) -> usize {
        self.begin(h);
        self.r(a);
        self.s(sep);
        self.r(b);
        self.end(t)
    }
    pub(super) fn r3(&mut self, h: &str, a: usize, b: usize, c: usize, t: &str) -> usize {
        self.begin(h);
        self.r(a);
        self.s(",");
        self.r(b);
        self.s(",");
        self.r(c);
        self.end(t)
    }
    fn rf(&mut self, h: &str, a: usize, v: f64, t: &str) -> usize {
        self.begin(h);
        self.r(a);
        self.s(",");
        self.f(v);
        self.end(t)
    }
    fn rff(&mut self, h: &str, a: usize, v1: f64, v2: f64) -> usize {
        self.begin(h);
        self.r(a);
        self.s(",");
        self.f(v1);
        self.s(",");
        self.f(v2);
        self.end(")")
    }
    fn v3(&mut self, h: &str, v: V3) -> usize {
        self.begin(h);
        self.f(v.x);
        self.s(",");
        self.f(v.y);
        self.s(",");
        self.f(v.z);
        self.end("))")
    }
    fn point(&mut self, p: V3) -> usize {
        self.v3("CARTESIAN_POINT('',(", p)
    }
    fn way(&mut self, v: V3) -> usize {
        self.v3("DIRECTION('',(", v)
    }
    fn vp(&mut self, pt: usize) -> usize {
        self.r1("VERTEX_POINT('',", pt, ")")
    }
    fn frame(&mut self, at: V3, ax: V3, sd: V3) -> usize {
        let (a, b, c) = (self.point(at), self.way(ax), self.way(sd));
        self.r3("AXIS2_PLACEMENT_3D('',", a, b, c, ")")
    }
    fn nl(&mut self, h: &str, n: &str, it: &[usize], ctx: usize) -> usize {
        self.begin(h);
        self.w(n);
        self.s("',");
        push_list(&mut self.buf, it);
        self.s(",");
        self.r(ctx);
        self.end(")")
    }
    fn ls(&mut self, h: &str, it: &[usize]) -> usize {
        self.begin(h);
        push_list(&mut self.buf, it);
        self.end(")")
    }

    fn surface(&mut self, surface: &Surface) -> usize {
        match *surface {
            Surface::Plane { at, normal } => {
                let f = self.frame(at, normal, normal.normal());
                self.r1("PLANE('',", f, ")")
            }
            Surface::Cylinder { at, axis, radius } => {
                let f = self.frame(at, axis, axis.normal());
                self.rf("CYLINDRICAL_SURFACE('',", f, radius, ")")
            }
            Surface::Cone {
                at,
                axis,
                radius,
                slope,
            } => {
                let axis = if slope < 0.0 { axis * -1.0 } else { axis };
                let f = self.frame(at, axis, axis.normal());
                self.rff("CONICAL_SURFACE('',", f, radius, slope.abs().atan())
            }
            Surface::Sphere { at, radius } => {
                let f = self.frame(at, V3::Z, V3::X);
                self.rf("SPHERICAL_SURFACE('',", f, radius, ")")
            }
            Surface::Torus {
                at,
                axis,
                major,
                minor,
            } => {
                let f = self.frame(at, axis, axis.normal());
                self.rff("TOROIDAL_SURFACE('',", f, major, minor)
            }
        }
    }

    fn edge(&mut self, edge: &Edge, corners: &[usize]) -> Result<usize, &'static str> {
        let first = *edge.points.first().ok_or("edge has no points")?;
        let last = *edge.points.last().ok_or("edge has no points")?;
        let curve = match &edge.line {
            Line::Straight => {
                let span = (last - first).size();
                if !span.is_finite() || span < TINY {
                    return Err("degenerate straight edge");
                }
                let (at, way) = (self.point(first), self.way((last - first).unit()));
                let vec_id = self.rf("VECTOR('',", way, span, ")");
                self.r2("LINE('',", at, ",", vec_id, ")")
            }
            Line::Circle { at, normal, radius } => {
                if !radius.is_finite() || *radius <= 0.0 {
                    return Err("invalid circle radius");
                }
                let radial = first - *at;
                let ref_dir = if radial.size() >= TINY {
                    radial.unit()
                } else {
                    normal.normal()
                };
                let f = self.frame(*at, *normal, ref_dir);
                self.rf("CIRCLE('',", f, *radius, ")")
            }
            Line::Free => {
                let (pts, knots) = grips(&edge.points);
                if pts.len() < 4 || knots.len() < 2 {
                    return Err("degenerate freeform edge");
                }
                let ids: Vec<usize> = pts.into_iter().map(|p| self.point(p)).collect();
                let last_k = knots.len() - 1;
                self.begin("B_SPLINE_CURVE_WITH_KNOTS('',3,");
                push_list(&mut self.buf, &ids);
                self.s(",.UNSPECIFIED.,");
                self.buf.push_str(if edge.ends.0 == edge.ends.1 {
                    ".T."
                } else {
                    ".F."
                });
                self.s(",.F.,(");
                for idx in 0..knots.len() {
                    if idx > 0 {
                        self.s(",");
                    }
                    self.buf
                        .push(if idx == 0 || idx == last_k { '4' } else { '3' });
                }
                self.s("),");
                push_seq(&mut self.buf, &knots, push_f);
                self.end(",.UNSPECIFIED.)")
            }
        };
        let a = *corners
            .get(edge.ends.0)
            .ok_or("edge start vertex out of range")?;
        let b = *corners
            .get(edge.ends.1)
            .ok_or("edge end vertex out of range")?;
        Ok(self.r3("EDGE_CURVE('',", a, b, curve, ",.T.)"))
    }

    fn face(&mut self, part: &str, face: &Face, edges: &[usize]) -> Result<usize, StepError> {
        let mut bounds = Vec::with_capacity(face.loops.len().max(1));
        for ring in &face.loops {
            let mut sides = Vec::with_capacity(ring.len());
            for &(edge_index, along) in ring {
                let edge = *edges
                    .get(edge_index)
                    .ok_or_else(|| StepError::MissingEdge {
                        part: part.to_owned(),
                        index: edge_index,
                    })?;
                self.begin("ORIENTED_EDGE('',*,*,");
                self.r(edge);
                self.s(if along { ",.T." } else { ",.F." });
                sides.push(self.end(")"));
            }
            let lid = self.ls("EDGE_LOOP('',", &sides);
            bounds.push(self.r1("FACE_BOUND('',", lid, ",.T.)"));
        }
        if bounds.is_empty() {
            let at = match face.surface {
                Surface::Torus {
                    at,
                    axis,
                    major,
                    minor,
                } => at + axis.normal() * (major + minor),
                Surface::Sphere { at, radius } => at + V3::Z * radius,
                Surface::Plane { at, .. }
                | Surface::Cylinder { at, .. }
                | Surface::Cone { at, .. } => at,
            };
            let pt = self.point(at);
            let corner = self.vp(pt);
            let lid = self.r1("VERTEX_LOOP('',", corner, ")");
            bounds.push(self.r1("FACE_BOUND('',", lid, ",.T.)"));
        }
        let surf = self.surface(&face.surface);
        self.begin("ADVANCED_FACE('',");
        push_list(&mut self.buf, &bounds);
        self.s(",");
        self.r(surf);
        self.s(if face.outward { ",.T." } else { ",.F." });
        Ok(self.end(")"))
    }

    fn solids(&mut self, name: &str, brep: &Brep) -> Result<Vec<usize>, StepError> {
        let mut corners = Vec::with_capacity(brep.corners.len());
        for &p in &brep.corners {
            let pt = self.point(p);
            corners.push(self.vp(pt));
        }
        let mut edges = Vec::with_capacity(brep.edges.len());
        for (i, e) in brep.edges.iter().enumerate() {
            edges.push(self.edge(e, &corners).map_err(|reason| StepError::Edge {
                part: name.to_owned(),
                index: i,
                reason,
            })?);
        }
        let mut shells = Vec::with_capacity(brep.shells.len());
        for sh in &brep.shells {
            let mut fs = Vec::with_capacity(sh.faces.len());
            for f in &sh.faces {
                fs.push(self.face(name, f, &edges)?);
            }
            shells.push(self.ls("CLOSED_SHELL('',", &fs));
        }
        let holds = |o: &Shell, i: &Shell| {
            let (a, b) = (i.low - o.low, o.high - i.high);
            [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|g| *g > 0.0)
        };
        let mut out = Vec::new();
        for (sh, &sid) in brep.shells.iter().zip(&shells) {
            if !sh.volume.is_finite() || sh.volume <= 0.0 {
                continue;
            }
            let mut voids = Vec::new();
            for (inn, &iid) in brep.shells.iter().zip(&shells) {
                if inn.volume.is_finite() && inn.volume < 0.0 && holds(sh, inn) {
                    voids.push(self.r1("ORIENTED_CLOSED_SHELL('',*,", iid, ",.T.)"));
                }
            }
            self.begin(if voids.is_empty() {
                "MANIFOLD_SOLID_BREP('"
            } else {
                "BREP_WITH_VOIDS('"
            });
            self.w(name);
            self.s("',");
            self.r(sid);
            if !voids.is_empty() {
                self.s(",");
                push_list(&mut self.buf, &voids);
            }
            out.push(self.end(")"));
        }
        if out.is_empty() {
            return Err(StepError::EmptySolid {
                part: name.to_owned(),
            });
        }
        Ok(out)
    }

    fn product(&mut self, name: &str, (app, part): (usize, usize)) -> usize {
        self.begin("PRODUCT('");
        self.w(name);
        self.s("','");
        self.w(name);
        self.s("','',(");
        self.r(app);
        let prod = self.end("))");
        self.r1("PRODUCT_RELATED_PRODUCT_CATEGORY('part','',(", prod, "))");
        let form = self.r1("PRODUCT_DEFINITION_FORMATION('','',", prod, ")");
        self.r2("PRODUCT_DEFINITION('design','',", form, ",", part, ")")
    }

    fn preamble(&mut self) -> (usize, usize, usize, usize, usize) {
        self.preamble_with(
            "core data for automotive mechanical design processes",
            "automotive_design",
            2000,
        )
    }

    pub(super) fn preamble_ap242(&mut self) -> (usize, usize, usize, usize, usize) {
        self.preamble_with(
            "managed model based 3d engineering",
            "ap242_managed_model_based_3d_engineering",
            2014,
        )
    }

    fn preamble_with(
        &mut self,
        context_text: &str,
        protocol: &str,
        year: usize,
    ) -> (usize, usize, usize, usize, usize) {
        self.begin("APPLICATION_CONTEXT('");
        self.w(context_text);
        let app = self.end("')");
        self.begin("APPLICATION_PROTOCOL_DEFINITION('international standard','");
        self.w(protocol);
        self.s("',");
        push_u(&mut self.buf, year);
        self.s(",");
        self.r(app);
        self.end(")");
        let prod = self.r1("PRODUCT_CONTEXT('',", app, ",'mechanical')");
        let part = self.r1(
            "PRODUCT_DEFINITION_CONTEXT('part definition',",
            app,
            ",'design')",
        );
        let len = self.lit("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
        let ang = self.lit("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        let sol = self.lit("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
        let tol = self.r1(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),",
            len,
            ",'distance_accuracy_value','')",
        );
        self.begin("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((");
        self.r(tol);
        self.s("))GLOBAL_UNIT_ASSIGNED_CONTEXT((");
        self.r(len);
        self.s(",");
        self.r(ang);
        self.s(",");
        self.r(sol);
        let ctx = self.end("))REPRESENTATION_CONTEXT('',''))");
        (
            prod,
            part,
            ctx,
            self.frame(V3::default(), V3::Z, V3::X),
            len,
        )
    }

    fn volume_prop(&mut self, def: usize, vol: f64, len: usize, ctx: usize) {
        if !vol.is_finite() || vol <= 0.0 {
            return;
        }
        let el = self.r1("DERIVED_UNIT_ELEMENT(", len, ",3.)");
        let unit = self.r1("(DERIVED_UNIT((", el, "))NAMED_UNIT(*))");
        self.begin("(MEASURE_REPRESENTATION_ITEM('volume measure',VOLUME_MEASURE(");
        self.f(vol);
        self.s("),");
        self.r(unit);
        let item = self.end(")REPRESENTATION_ITEM('volume'))");
        let rep = self.r2("REPRESENTATION('volume',(", item, "),", ctx, ")");
        let pd = self.r1("PROPERTY_DEFINITION('validation property','',", def, ")");
        self.r2("PROPERTY_DEFINITION_REPRESENTATION(", pd, ",", rep, ")");
    }

    fn def_shape(&mut self, def: usize, shape: usize) -> usize {
        let held = self.r1("PRODUCT_DEFINITION_SHAPE('','',", def, ")");
        self.r2("SHAPE_DEFINITION_REPRESENTATION(", held, ",", shape, ")");
        held
    }

    pub(super) fn populate_parts(
        &mut self,
        name: &str,
        parts: &[(String, Brep)],
        (prod, part, ctx, ori, len): (usize, usize, usize, usize, usize),
    ) -> Result<(usize, Vec<(String, usize)>), StepError> {
        let mut shown = Vec::with_capacity(parts.len());
        let mut pds_map = Vec::with_capacity(parts.len());
        for (path, brep) in parts {
            let mut it = vec![ori];
            it.extend(self.solids(path, brep)?);
            let sh = self.nl("ADVANCED_BREP_SHAPE_REPRESENTATION('", path, &it, ctx);
            let df = self.product(path, (prod, part));
            let pds = self.def_shape(df, sh);
            let vol = brep
                .shells
                .iter()
                .filter(|s| s.volume.is_finite())
                .map(|s| s.volume)
                .sum();
            self.volume_prop(df, vol, len, ctx);
            pds_map.push((path.clone(), pds));
            shown.push((path, df, sh));
        }
        let root_pds = if shown.len() > 1 {
            let sh = self.nl("SHAPE_REPRESENTATION('", name, &[ori], ctx);
            let df = self.product(name, (prod, part));
            let pds = self.def_shape(df, sh);
            for (p, ch, inn) in shown {
                self.begin("NEXT_ASSEMBLY_USAGE_OCCURRENCE('");
                self.w(p);
                self.s("','");
                self.w(p);
                self.s("','',");
                self.r(df);
                self.s(",");
                self.r(ch);
                let used = self.end(",$)");
                let pl = self.r1("PRODUCT_DEFINITION_SHAPE('','',", used, ")");
                let tr = self.r2("ITEM_DEFINED_TRANSFORMATION('','',", ori, ",", ori, ")");
                self.begin("(REPRESENTATION_RELATIONSHIP('','',");
                self.r(inn);
                self.s(",");
                self.r(sh);
                self.s(")REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(");
                self.r(tr);
                let lk = self.end(")SHAPE_REPRESENTATION_RELATIONSHIP())");
                self.r2("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(", lk, ",", pl, ")");
            }
            pds
        } else {
            pds_map.first().map_or(0, |(_, pds)| *pds)
        };
        Ok((root_pds, pds_map))
    }

    fn finish(self, name: &str) -> Vec<u8> {
        self.finish_with_schema(name, "AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }")
    }

    pub(super) fn finish_with_schema(self, name: &str, schema: &str) -> Vec<u8> {
        let mut o = String::with_capacity(self.buf.len() + name.len() * 2 + schema.len() + 256);
        o.push_str("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('");
        push_w(&mut o, name);
        o.push_str("'),'2;1');\nFILE_NAME('");
        push_w(&mut o, name);
        o.push_str(concat!(
            ".step','2000-01-01T00:00:00',(''),(''),'arc ",
            env!("CARGO_PKG_VERSION"),
            "','arc','');\nFILE_SCHEMA(('"
        ));
        o.push_str(schema);
        o.push_str("'));\nENDSEC;\nDATA;\n");
        o.push_str(&self.buf);
        o.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        o.into_bytes()
    }
}

pub fn step(name: &str, parts: &[(String, Brep)]) -> Result<Vec<u8>, StepError> {
    let mut b = Book::new(estimate_bytes(parts));
    let pre = b.preamble();
    let _ = b.populate_parts(name, parts, pre)?;
    Ok(b.finish(name))
}

pub fn loft_step(name: &str, patch: &BsplinePatch) -> Result<Vec<u8>, StepError> {
    let cols = patch.control_points.first().map_or(0, Vec::len);
    if patch.control_points.len() < 2
        || cols < 2
        || patch.control_points.iter().any(|r| r.len() != cols)
    {
        return Err(StepError::EmptySolid {
            part: name.to_owned(),
        });
    }
    let mut b = Book::new(
        patch
            .control_points
            .len()
            .saturating_mul(cols)
            .saturating_mul(96)
            .saturating_add(1024),
    );
    let (prod, part, ctx, ori, _) = b.preamble();
    let rows: Vec<Vec<usize>> = patch
        .control_points
        .iter()
        .map(|r| r.iter().map(|&p| b.point(p)).collect())
        .collect();
    b.begin("B_SPLINE_SURFACE_WITH_KNOTS('',");
    push_u(&mut b.buf, patch.u_degree);
    b.s(",");
    push_u(&mut b.buf, patch.v_degree);
    b.s(",(");
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            b.s(",");
        }
        push_list(&mut b.buf, r);
    }
    b.s(if patch.closed_v {
        "),.UNSPECIFIED.,.F.,.T.,.F.,"
    } else {
        "),.UNSPECIFIED.,.F.,.F.,.F.,"
    });
    push_seq(&mut b.buf, &patch.u_mults, push_u);
    b.s(",");
    push_seq(&mut b.buf, &patch.v_mults, push_u);
    b.s(",");
    push_seq(&mut b.buf, &patch.u_knots, push_f);
    b.s(",");
    push_seq(&mut b.buf, &patch.v_knots, push_f);
    let sf = b.end("),.UNSPECIFIED.)");
    let sh = b.nl(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('",
        name,
        &[ori, sf],
        ctx,
    );
    let df = b.product(name, (prod, part));
    b.def_shape(df, sh);
    Ok(b.finish(name))
}
