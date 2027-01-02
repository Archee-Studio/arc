use std::f64::consts::TAU;

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::curves::{
    eval_bspline_curve, eval_bspline_curve_trimmed, parse_bspline_with_knots, parse_complex_bspline,
    parse_uniform_bspline_curve, sample_ellipse, sample_hyperbola, sample_parabola,
    ParsedBspline,
};
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv};
use crate::mcad::step::read_env::{parse_bool, parse_ref_list, Env, StepSurfaceCounts};
use crate::mcad::step::surfaces::{parse_bspline_surface, BsplineSurface, FreeformSurface};

const CIRCLE_SEGMENTS: usize = 64;

pub(crate) enum StepSurface {
    Analytic(Surface),
    Freeform(FreeformSurface),
}

impl Env<'_> {
    fn axis1_placement(&mut self, id: u64) -> Option<(V3, V3)> {
        let ent = self.entity(id)?;
        if ent.name != "AXIS1_PLACEMENT" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let origin = self.point(parse_entity_ref(fields.get(1)?)?)?;
        let axis = fields
            .get(2)
            .and_then(|s| parse_entity_ref(s))
            .and_then(|d| self.dir(d))
            .unwrap_or(V3::Z);
        Some((origin, axis))
    }

    fn curve_3d(&self, id: u64) -> Option<u64> {
        let mut cur = id;
        for _ in 0..8 {
            let ent = self.entity(cur)?;
            match ent.name.as_str() {
                "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => {
                    let fields = split_top_level_csv(&ent.args).ok()?;
                    cur = parse_entity_ref(fields.get(1)?)?;
                }
                _ => return Some(cur),
            }
        }
        Some(cur)
    }

    fn sample_curve_open(&mut self, cid: u64, depth: usize) -> Option<Vec<V3>> {
        if depth > 6 {
            return None;
        }
        let cid = self.curve_3d(cid)?;
        let ent = self.entity(cid)?;
        let name = ent.name.clone();
        let args = ent.args.clone();
        let ls = self.length_scale();
        match name.as_str() {
            "LINE" => {
                let f = split_top_level_csv(&args).ok()?;
                let p = self.point(parse_entity_ref(f.get(1)?)?)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vent = self.entity(vid)?;
                let vf = split_top_level_csv(&vent.args).ok()?;
                let d = self.dir(parse_entity_ref(vf.get(1)?)?)?;
                let mag = parse_finite_f64(vf.get(2)?, "step.line.mag").ok()? * ls;
                Some(vec![p, p + d * mag.max(1.0)])
            }
            "CIRCLE" => {
                let f = split_top_level_csv(&args).ok()?;
                let fr = self.frame(parse_entity_ref(f.get(1)?)?)?;
                let r = parse_finite_f64(f.get(2)?, "step.circ.r").ok()? * ls;
                let up = fr.ortho_up();
                Some(
                    (0..=32_u32)
                        .map(|k| {
                            let (st, ct) = (TAU * f64::from(k) / 32.0).sin_cos();
                            fr.origin + fr.side * (r * ct) + up * (r * st)
                        })
                        .collect(),
                )
            }
            "ELLIPSE" => {
                let f = split_top_level_csv(&args).ok()?;
                let fr = self.frame(parse_entity_ref(f.get(1)?)?)?;
                let r1 = parse_finite_f64(f.get(2)?, "step.ell.r1").ok()? * ls;
                let r2 = parse_finite_f64(f.get(3)?, "step.ell.r2").ok()? * ls;
                sample_ellipse(fr, r1, r2, fr.origin + fr.side * r1, fr.origin + fr.side * r1, true, true)
            }
            "POLYLINE" => {
                let f = split_top_level_csv(&args).ok()?;
                let pts: Vec<V3> = parse_ref_list(f.get(1)?)
                    .ok()?
                    .into_iter()
                    .filter_map(|id| self.point(id))
                    .collect();
                (pts.len() >= 2).then_some(pts)
            }
            "B_SPLINE_CURVE_WITH_KNOTS" => {
                self.sample_bspline_parsed(parse_bspline_with_knots(&args)?, true)
            }
            "QUASI_UNIFORM_CURVE" | "UNIFORM_CURVE" | "BEZIER_CURVE" => {
                self.sample_bspline_parsed(parse_uniform_bspline_curve(&name, &args)?, true)
            }
            "COMPLEX_INSTANCE" => {
                self.sample_bspline_parsed(parse_complex_bspline(&args)?, true)
            }
            "TRIMMED_CURVE" => {
                let f = split_top_level_csv(&args).ok()?;
                let base_id = parse_entity_ref(f.get(1)?)?;
                self.sample_curve_open(base_id, depth + 1)
            }
            "COMPOSITE_CURVE" => {
                let f = split_top_level_csv(&args).ok()?;
                let segs = parse_ref_list(f.get(1)?).ok()?;
                let mut out = Vec::new();
                for sid in segs {
                    let Some(sent) = self.entity(sid) else { continue };
                    let Ok(sf) = split_top_level_csv(&sent.args) else { continue };
                    let same = sf.get(1).and_then(|s| parse_bool(s)).unwrap_or(true);
                    let Some(pcid) = sf.get(2).and_then(|s| parse_entity_ref(s)) else { continue };
                    if let Some(mut pts) = self.sample_curve_open(pcid, depth + 1) {
                        if !same {
                            pts.reverse();
                        }
                        out.extend(pts);
                    }
                }
                (out.len() >= 2).then_some(out)
            }
            _ => None,
        }
    }

    pub(crate) fn surface(&mut self, id: u64, counts: &mut StepSurfaceCounts) -> Option<StepSurface> {
        self.surface_depth(id, counts, 0)
    }

    fn surface_depth(
        &mut self,
        id: u64,
        counts: &mut StepSurfaceCounts,
        depth: usize,
    ) -> Option<StepSurface> {
        if depth > 6 {
            counts.other = counts.other.saturating_add(1);
            return None;
        }
        let ent = self.entity(id)?;
        let name = ent.name.clone();
        let args = ent.args.clone();
        let ls = self.length_scale();
        let ang = self.angle_scale();
        match name.as_str() {
            "PLANE" | "CYLINDRICAL_SURFACE" | "CONICAL_SURFACE" | "SPHERICAL_SURFACE" | "TOROIDAL_SURFACE" => {
                let fields = split_top_level_csv(&args).ok()?;
                let f = self.frame(parse_entity_ref(fields.get(1)?)?)?;
                match name.as_str() {
                    "PLANE" => {
                        counts.plane = counts.plane.saturating_add(1);
                        Some(StepSurface::Analytic(Surface::Plane { at: f.origin, normal: f.axis }))
                    }
                    "CYLINDRICAL_SURFACE" => {
                        counts.cylinder = counts.cylinder.saturating_add(1);
                        let radius = parse_finite_f64(fields.get(2)?, "step.read.cyl.r").ok()? * ls;
                        Some(StepSurface::Analytic(Surface::Cylinder { at: f.origin, axis: f.axis, radius }))
                    }
                    "CONICAL_SURFACE" => {
                        counts.cone = counts.cone.saturating_add(1);
                        let radius = parse_finite_f64(fields.get(2)?, "step.read.cone.r").ok()? * ls;
                        let semi = parse_finite_f64(fields.get(3)?, "step.read.cone.a").ok()? * ang;
                        Some(StepSurface::Analytic(Surface::Cone { at: f.origin, axis: f.axis, radius, slope: semi.tan() }))
                    }
                    "SPHERICAL_SURFACE" => {
                        counts.sphere = counts.sphere.saturating_add(1);
                        let radius = parse_finite_f64(fields.get(2)?, "step.read.sph.r").ok()? * ls;
                        Some(StepSurface::Analytic(Surface::Sphere { at: f.origin, radius }))
                    }
                    _ => {
                        counts.torus = counts.torus.saturating_add(1);
                        let major = parse_finite_f64(fields.get(2)?, "step.read.tor.maj").ok()? * ls;
                        let minor = parse_finite_f64(fields.get(3)?, "step.read.tor.min").ok()? * ls;
                        Some(StepSurface::Analytic(Surface::Torus { at: f.origin, axis: f.axis, major, minor }))
                    }
                }
            }
            "B_SPLINE_SURFACE_WITH_KNOTS" | "QUASI_UNIFORM_SURFACE" | "UNIFORM_SURFACE" | "BEZIER_SURFACE" | "COMPLEX_INSTANCE" => {
                counts.other = counts.other.saturating_add(1);
                let parsed = parse_bspline_surface(&name, &args)?;
                let mut cps = Vec::with_capacity(parsed.cp_rows.len());
                for row in &parsed.cp_rows {
                    let mut pts = Vec::with_capacity(row.len());
                    for &pid in row {
                        pts.push(self.point(pid)?);
                    }
                    cps.push(pts);
                }
                let bs = BsplineSurface::from_parsed(parsed, cps)?;
                Some(StepSurface::Freeform(FreeformSurface::Bspline(bs)))
            }
            "SURFACE_OF_REVOLUTION" => {
                counts.other = counts.other.saturating_add(1);
                let f = split_top_level_csv(&args).ok()?;
                let profile = self.sample_curve_open(parse_entity_ref(f.get(1)?)?, 0)?;
                let (origin, axis) = self.axis1_placement(parse_entity_ref(f.get(2)?)?)?;
                Some(StepSurface::Freeform(FreeformSurface::Revolution { profile, origin, axis }))
            }
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                counts.other = counts.other.saturating_add(1);
                let f = split_top_level_csv(&args).ok()?;
                let profile = self.sample_curve_open(parse_entity_ref(f.get(1)?)?, 0)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vent = self.entity(vid)?;
                let vf = split_top_level_csv(&vent.args).ok()?;
                let dir = self.dir(parse_entity_ref(vf.get(1)?)?)?;
                Some(StepSurface::Freeform(FreeformSurface::Extrusion { profile, dir }))
            }
            "OFFSET_SURFACE" => {
                counts.other = counts.other.saturating_add(1);
                let f = split_top_level_csv(&args).ok()?;
                let base_id = parse_entity_ref(f.get(1)?)?;
                let dist = parse_finite_f64(f.get(2)?, "step.surf.off").ok()? * ls;
                let mut dummy = StepSurfaceCounts::default();
                let base = match self.surface_depth(base_id, &mut dummy, depth + 1)? {
                    StepSurface::Freeform(ff) => ff,
                    StepSurface::Analytic(_) => return None,
                };
                Some(StepSurface::Freeform(FreeformSurface::Offset { base: Box::new(base), distance: dist }))
            }
            _ => {
                counts.other = counts.other.saturating_add(1);
                None
            }
        }
    }

    fn sample_circle(&mut self, cid: u64, p0: V3, p1: V3, closed: bool, forward: bool) -> Option<Vec<V3>> {
        let ent = self.entity(cid)?;
        let fields = split_top_level_csv(&ent.args).ok()?;
        let f = self.frame(parse_entity_ref(fields.get(1)?)?)?;
        let radius = parse_finite_f64(fields.get(2)?, "step.read.circ.r").ok()? * self.length_scale();
        let up = f.ortho_up();
        let point_at = |theta: f64| {
            let (st, ct) = theta.sin_cos();
            f.origin + f.side * (radius * ct) + up * (radius * st)
        };
        if closed {
            let step = TAU / u32::try_from(CIRCLE_SEGMENTS).map_or(32.0, f64::from);
            let sign = if forward { 1.0 } else { -1.0 };
            let mut out = Vec::with_capacity(CIRCLE_SEGMENTS + 1);
            for k in 0..=CIRCLE_SEGMENTS {
                let ku = u32::try_from(k).map_or(0.0, f64::from);
                out.push(point_at(ku * step * sign));
            }
            return Some(out);
        }
        let d0 = p0 - f.origin;
        let d1 = p1 - f.origin;
        let a0 = d0.dot(up).atan2(d0.dot(f.side));
        let a1 = d1.dot(up).atan2(d1.dot(f.side));
        let mut da = a1 - a0;
        if forward {
            while da <= 1e-9 {
                da += TAU;
            }
        } else {
            while da >= -1e-9 {
                da -= TAU;
            }
        }
        let mut steps = 2_u32;
        while steps < 128 && da.abs() / f64::from(steps) > TAU / 64.0 {
            steps = steps.saturating_add(1);
        }
        let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(2) + 1);
        out.push(p0);
        for k in 1..steps {
            let t = f64::from(k) / f64::from(steps);
            out.push(point_at(a0 + da * t));
        }
        out.push(p1);
        Some(out)
    }

    fn sample_bspline_parsed(&mut self, parsed: ParsedBspline, forward: bool) -> Option<Vec<V3>> {
        let cps: Vec<V3> = parsed.cp_refs.into_iter().filter_map(|id| self.point(id)).collect();
        if cps.len() < 2 {
            return None;
        }
        let mut sampled = eval_bspline_curve(
            parsed.degree,
            &cps,
            parsed.weights.as_deref(),
            &parsed.mults,
            &parsed.knots,
        )
        .unwrap_or(cps);
        if !forward {
            sampled.reverse();
        }
        Some(sampled)
    }

    fn sample_bspline_edge(
        &mut self,
        parsed: ParsedBspline,
        p0: V3,
        p1: V3,
        same_sense: bool,
        along: bool,
        closed: bool,
    ) -> Option<Vec<V3>> {
        let cps: Vec<V3> = parsed.cp_refs.into_iter().filter_map(|id| self.point(id)).collect();
        if cps.len() < 2 {
            return None;
        }
        let (cs, ce) = if same_sense { (p0, p1) } else { (p1, p0) };
        let trim = (!closed).then_some((cs, ce));
        let mut sampled = eval_bspline_curve_trimmed(
            parsed.degree,
            &cps,
            parsed.weights.as_deref(),
            &parsed.mults,
            &parsed.knots,
            trim,
        )
        .unwrap_or(cps);
        if along != same_sense {
            sampled.reverse();
        }
        Some(sampled)
    }

    pub(crate) fn sample_edge(&mut self, ec_id: u64, along: bool) -> Option<Vec<V3>> {
        let ent = self.entity(ec_id)?;
        if ent.name != "EDGE_CURVE" {
            return None;
        }
        let fields = split_top_level_csv(&ent.args).ok()?;
        let v0_id = parse_entity_ref(fields.get(1)?)?;
        let v1_id = parse_entity_ref(fields.get(2)?)?;
        let curve_id = self.curve_3d(parse_entity_ref(fields.get(3)?)?)?;
        let same_sense = fields.get(4).and_then(|s| parse_bool(s)).unwrap_or(true);
        let p0 = self.vertex(v0_id)?;
        let p1 = self.vertex(v1_id)?;
        let forward = along == same_sense;
        let (start, end) = if along { (p0, p1) } else { (p1, p0) };
        let curve = self.entity(curve_id)?;
        let cname = curve.name.clone();
        let cargs = curve.args.clone();
        let closed = v0_id == v1_id;
        let ls = self.length_scale();
        match cname.as_str() {
            "LINE" => Some(vec![start, end]),
            "CIRCLE" => self.sample_circle(curve_id, start, end, closed, forward),
            "ELLIPSE" => {
                let ef = split_top_level_csv(&cargs).ok()?;
                let f = self.frame(parse_entity_ref(ef.get(1)?)?)?;
                let r1 = parse_finite_f64(ef.get(2)?, "step.read.ell.r1").ok()? * ls;
                let r2 = parse_finite_f64(ef.get(3)?, "step.read.ell.r2").ok()? * ls;
                sample_ellipse(f, r1, r2, start, end, closed, forward)
            }
            "HYPERBOLA" => {
                let hf = split_top_level_csv(&cargs).ok()?;
                let f = self.frame(parse_entity_ref(hf.get(1)?)?)?;
                let a = parse_finite_f64(hf.get(2)?, "step.read.hyp.a").ok()? * ls;
                let b = parse_finite_f64(hf.get(3)?, "step.read.hyp.b").ok()? * ls;
                sample_hyperbola(f, a, b, start, end)
            }
            "PARABOLA" => {
                let pf = split_top_level_csv(&cargs).ok()?;
                let f = self.frame(parse_entity_ref(pf.get(1)?)?)?;
                let focal = parse_finite_f64(pf.get(2)?, "step.read.par.f").ok()? * ls;
                sample_parabola(f, focal, start, end)
            }
            "B_SPLINE_CURVE_WITH_KNOTS" => {
                self.sample_bspline_edge(parse_bspline_with_knots(&cargs)?, p0, p1, same_sense, along, closed)
            }
            "QUASI_UNIFORM_CURVE" | "UNIFORM_CURVE" | "BEZIER_CURVE" => {
                self.sample_bspline_edge(parse_uniform_bspline_curve(&cname, &cargs)?, p0, p1, same_sense, along, closed)
            }
            "COMPLEX_INSTANCE" => {
                self.sample_bspline_edge(parse_complex_bspline(&cargs)?, p0, p1, same_sense, along, closed)
            }
            "POLYLINE" | "TRIMMED_CURVE" | "COMPOSITE_CURVE" => {
                let mut pts = self.sample_curve_open(curve_id, 0)?;
                if !forward {
                    pts.reverse();
                }
                if let Some(first) = pts.first_mut() {
                    *first = start;
                }
                if let Some(last) = pts.last_mut() {
                    *last = end;
                }
                Some(pts)
            }
            _ => Some(vec![start, end]),
        }
    }
}
