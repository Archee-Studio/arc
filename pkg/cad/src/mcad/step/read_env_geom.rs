use std::f64::consts::TAU;

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::curves::{
    eval_at, eval_bspline_curve, eval_bspline_curve_trimmed, expand_knots, parse_bspline_with_knots,
    parse_complex_bspline, parse_uniform_bspline_curve, sample_ellipse, sample_hyperbola,
    sample_parabola, ParsedBspline,
};
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv};
use crate::mcad::step::promote::{count_analytic, offset_analytic};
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

    pub(crate) fn curve_3d(&self, id: u64) -> Option<u64> {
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
                if depth == 0 && let Some(cached) = self.freeform_cache.get(&id) {
                    return cached.clone().map(StepSurface::Freeform);
                }
                let built = (|| {
                    let parsed = parse_bspline_surface(&name, &args)?;
                    let mut cps = Vec::with_capacity(parsed.cp_rows.len());
                    for row in &parsed.cp_rows {
                        let mut pts = Vec::with_capacity(row.len());
                        for &pid in row {
                            pts.push(self.point(pid)?);
                        }
                        cps.push(pts);
                    }
                    Some(FreeformSurface::Bspline(BsplineSurface::from_parsed(parsed, cps)?))
                })();
                if depth == 0 {
                    let _ = self.freeform_cache.insert(id, built.clone());
                }
                built.map(StepSurface::Freeform)
            }
            "SURFACE_OF_REVOLUTION" => {
                let f = split_top_level_csv(&args).ok()?;
                let cid = parse_entity_ref(f.get(1)?)?;
                let (origin, axis) = self.axis1_placement(parse_entity_ref(f.get(2)?)?)?;
                if let Some(promoted) = self.try_promote_revolution(cid, origin, axis) {
                    count_analytic(promoted, counts);
                    return Some(StepSurface::Analytic(promoted));
                }
                counts.other = counts.other.saturating_add(1);
                let profile = self.sample_curve_open(cid, 0)?;
                Some(StepSurface::Freeform(FreeformSurface::Revolution { profile, origin, axis }))
            }
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let f = split_top_level_csv(&args).ok()?;
                let cid = parse_entity_ref(f.get(1)?)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vent = self.entity(vid)?;
                let vf = split_top_level_csv(&vent.args).ok()?;
                let dir = self.dir(parse_entity_ref(vf.get(1)?)?)?;
                if let Some(promoted) = self.try_promote_extrusion(cid, dir) {
                    count_analytic(promoted, counts);
                    return Some(StepSurface::Analytic(promoted));
                }
                counts.other = counts.other.saturating_add(1);
                let profile = self.sample_curve_open(cid, 0)?;
                Some(StepSurface::Freeform(FreeformSurface::Extrusion { profile, dir }))
            }
            "OFFSET_SURFACE" => {
                let f = split_top_level_csv(&args).ok()?;
                let base_id = parse_entity_ref(f.get(1)?)?;
                let dist = parse_finite_f64(f.get(2)?, "step.surf.off").ok()? * ls;
                let mut dummy = StepSurfaceCounts::default();
                match self.surface_depth(base_id, &mut dummy, depth + 1)? {
                    StepSurface::Freeform(ff) => {
                        counts.other = counts.other.saturating_add(1);
                        Some(StepSurface::Freeform(FreeformSurface::Offset { base: Box::new(ff), distance: dist }))
                    }
                    StepSurface::Analytic(s) => {
                        let off = offset_analytic(s, dist)?;
                        count_analytic(off, counts);
                        Some(StepSurface::Analytic(off))
                    }
                }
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
        let canonical = if let Some(cached) = self.edge_cache.get(&ec_id) {
            cached.as_ref()?.clone()
        } else {
            let built = self.sample_edge_uncached(ec_id);
            let _ = self.edge_cache.insert(ec_id, built.clone());
            built?
        };
        if along {
            Some(canonical)
        } else {
            let mut rev = canonical;
            rev.reverse();
            Some(rev)
        }
    }

    fn sample_edge_uncached(&mut self, ec_id: u64) -> Option<Vec<V3>> {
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
        let along = true;
        let forward = same_sense;
        let (start, end) = (p0, p1);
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

    fn pcurve_def_curve(&self, pc_id: u64, surf_id: u64) -> Option<u64> {
        let pc = self.entity(pc_id)?;
        if pc.name != "PCURVE" {
            return None;
        }
        let pf = split_top_level_csv(&pc.args).ok()?;
        if parse_entity_ref(pf.get(1)?)? != surf_id {
            return None;
        }
        let dr = self.entity(parse_entity_ref(pf.get(2)?)?)?;
        if dr.name != "DEFINITIONAL_REPRESENTATION" {
            return None;
        }
        let df = split_top_level_csv(&dr.args).ok()?;
        let items = parse_ref_list(df.get(1)?).ok()?;
        items.first().copied()
    }

    fn pcurve_ids_for_edge(&self, ec_id: u64, surf_id: u64) -> Vec<u64> {
        let Some(ent) = self.entity(ec_id) else { return Vec::new() };
        if ent.name != "EDGE_CURVE" {
            return Vec::new();
        }
        let Ok(fields) = split_top_level_csv(&ent.args) else { return Vec::new() };
        let Some(geom_id) = fields.get(3).and_then(|s| parse_entity_ref(s)) else { return Vec::new() };
        let Some(geom) = self.entity(geom_id) else { return Vec::new() };
        if !matches!(geom.name.as_str(), "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE") {
            return Vec::new();
        }
        let Ok(gf) = split_top_level_csv(&geom.args) else { return Vec::new() };
        let Ok(assocs) = gf.get(2).map_or(Ok(Vec::new()), |s| parse_ref_list(s)) else { return Vec::new() };
        let mut out = Vec::new();
        for aid in assocs {
            if let Some(cid) = self.pcurve_def_curve(aid, surf_id) {
                out.push(cid);
            }
        }
        out
    }

    fn clip_line_uv(p: (f64, f64), d: (f64, f64), b: (f64, f64, f64, f64)) -> Option<(f64, f64)> {
        let (u_min, u_max, v_min, v_max) = b;
        let pad_u = (u_max - u_min) * 1e-4;
        let pad_v = (v_max - v_min) * 1e-4;
        let (mut t0, mut t1) = (-1.0e9_f64, 1.0e9_f64);
        for (orig, dir, lo, hi) in [
            (p.0, d.0, u_min - pad_u, u_max + pad_u),
            (p.1, d.1, v_min - pad_v, v_max + pad_v),
        ] {
            if dir.abs() <= 1e-12 {
                if orig < lo || orig > hi {
                    return None;
                }
            } else {
                let a = (lo - orig) / dir;
                let c = (hi - orig) / dir;
                t0 = t0.max(a.min(c));
                t1 = t1.min(a.max(c));
            }
        }
        (t1 >= t0 - 1e-12).then_some((t0, t1.max(t0)))
    }

    fn match_pcurve_curve(
        &mut self,
        c2d_id: u64,
        pts_3d: &[V3],
        surf: &FreeformSurface,
    ) -> Option<Vec<(f64, f64)>> {
        if pts_3d.len() < 2 {
            return None;
        }
        let bounds = surf.uv_bounds()?;
        let ent = self.entity(c2d_id)?;
        let cname = ent.name.clone();
        let cargs = ent.args.clone();
        type UvCurveEval = (f64, f64, Box<dyn Fn(f64) -> Option<(f64, f64)>>);
        let (t0, t1, eval_uv): UvCurveEval = match cname.as_str() {
            "LINE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let p = self.point_2d(parse_entity_ref(f.get(1)?)?)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vf = split_top_level_csv(&self.entity(vid)?.args).ok()?;
                let d = self.dir_2d(parse_entity_ref(vf.get(1)?)?)?;
                let (lo, hi) = Self::clip_line_uv(p, d, bounds)?;
                (lo, hi, Box::new(move |s| Some((p.0 + d.0 * s, p.1 + d.1 * s))))
            }
            "POLYLINE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let pts: Vec<(f64, f64)> = parse_ref_list(f.get(1)?)
                    .ok()?
                    .into_iter()
                    .filter_map(|id| self.point_2d(id))
                    .collect();
                if pts.len() < 2 {
                    return None;
                }
                let hi = f64::from(u32::try_from(pts.len() - 1).ok()?);
                (0.0, hi, Box::new(move |s| {
                    let sc = s.clamp(0.0, hi);
                    let mut idx = 0_usize;
                    while idx + 2 < pts.len() && f64::from(u32::try_from(idx + 1).unwrap_or(1)) <= sc {
                        idx += 1;
                    }
                    let frac = (sc - f64::from(u32::try_from(idx).unwrap_or(0))).clamp(0.0, 1.0);
                    let a = *pts.get(idx)?;
                    let b = pts.get(idx + 1).copied().unwrap_or(a);
                    Some((a.0 + (b.0 - a.0) * frac, a.1 + (b.1 - a.1) * frac))
                }))
            }
            "B_SPLINE_CURVE_WITH_KNOTS"
            | "QUASI_UNIFORM_CURVE"
            | "UNIFORM_CURVE"
            | "BEZIER_CURVE"
            | "COMPLEX_INSTANCE" => {
                let parsed = match cname.as_str() {
                    "B_SPLINE_CURVE_WITH_KNOTS" => parse_bspline_with_knots(&cargs)?,
                    "COMPLEX_INSTANCE" => parse_complex_bspline(&cargs)?,
                    _ => parse_uniform_bspline_curve(&cname, &cargs)?,
                };
                let cps: Vec<V3> = parsed
                    .cp_refs
                    .into_iter()
                    .filter_map(|id| self.point_2d(id).map(|(u, v)| V3::new(u, v, 0.0)))
                    .collect();
                if cps.len() < parsed.degree + 1 || parsed.degree == 0 {
                    return None;
                }
                let knots = expand_knots(&parsed.mults, &parsed.knots)?;
                if knots.len() != cps.len() + parsed.degree + 1 {
                    return None;
                }
                let lo = knots.get(parsed.degree).copied()?;
                let hi = knots.get(cps.len()).copied()?;
                if hi - lo <= 1e-12 {
                    return None;
                }
                let deg = parsed.degree;
                let ws = parsed.weights;
                (lo, hi, Box::new(move |t| {
                    let pt = eval_at(deg, &cps, ws.as_deref(), &knots, t)?;
                    Some((pt.x, pt.y))
                }))
            }
            _ => return None,
        };
        let n_samp = (pts_3d.len().saturating_mul(3)).clamp(64, 256);
        let n_u = u32::try_from(n_samp).ok()?;
        let mut samples: Vec<(f64, (f64, f64), V3)> = Vec::with_capacity(n_samp + 1);
        for k in 0..=n_samp {
            let ku = u32::try_from(k).unwrap_or(0);
            let t = t0 + (t1 - t0) * (f64::from(ku) / f64::from(n_u));
            if let Some(uv) = eval_uv(t)
                && let Some(p3) = surf.eval(uv.0, uv.1)
            {
                samples.push((t, uv, p3));
            }
        }
        if samples.len() < 2 {
            return None;
        }
        let d2 = |a: V3, b: V3| { let d = a - b; d.dot(d) };
        let best_in = |target: V3| -> Option<(f64, (f64, f64), f64)> {
            let mut best = None;
            let mut best_e = f64::INFINITY;
            for &(t, uv, p3) in &samples {
                let e = d2(p3, target);
                if e < best_e {
                    best_e = e;
                    best = Some((t, uv, e));
                }
            }
            best
        };
        let refine_t = |mut t: f64, lo_b: f64, hi_b: f64, target: V3| -> (f64, (f64, f64), f64) {
            let mut uv = eval_uv(t).unwrap_or((bounds.0, bounds.2));
            let mut e = surf.eval(uv.0, uv.1).map_or(f64::INFINITY, |p| d2(p, target));
            let mut step = (hi_b - lo_b) / f64::from(n_u);
            for _ in 0..8 {
                if e <= 1e-10 {
                    break;
                }
                let mut moved = false;
                for cand in [(t - step).max(lo_b), (t + step).min(hi_b)] {
                    if let Some(cuv) = eval_uv(cand)
                        && let Some(cp) = surf.eval(cuv.0, cuv.1)
                    {
                        let ce = d2(cp, target);
                        if ce < e {
                            t = cand;
                            uv = cuv;
                            e = ce;
                            moved = true;
                        }
                    }
                }
                if !moved {
                    step *= 0.5;
                }
            }
            (t, uv, e)
        };
        let first_p = *pts_3d.first()?;
        let last_p = *pts_3d.last()?;
        let closed_3d = (first_p - last_p).size() <= 1e-4;
        let (ts, te) = if closed_3d {
            let p1 = pts_3d.get(1).copied().unwrap_or(first_p);
            let fwd = eval_uv(t0 + (t1 - t0) * 0.02).and_then(|uv| surf.eval(uv.0, uv.1));
            let rev = eval_uv(t1 - (t1 - t0) * 0.02).and_then(|uv| surf.eval(uv.0, uv.1));
            let df = fwd.map_or(f64::INFINITY, |q| d2(q, p1));
            let dr = rev.map_or(f64::INFINITY, |q| d2(q, p1));
            if df <= dr { (t0, t1) } else { (t1, t0) }
        } else {
            let (ts0, _, _) = best_in(first_p)?;
            let (te0, _, _) = best_in(last_p)?;
            let (tsr, _, _) = refine_t(ts0, t0, t1, first_p);
            let (ter, _, _) = refine_t(te0, t0, t1, last_p);
            (tsr, ter)
        };
        let forward = ts <= te;
        let (lo_seg, hi_seg) = if forward { (ts, te) } else { (te, ts) };
        let tol = (0.05 * surf.bbox_diag()).clamp(0.05, 2.0);
        let tol2 = tol * tol;
        let mut out = Vec::with_capacity(pts_3d.len());
        let mut cur_t = ts;
        for (idx, &p) in pts_3d.iter().enumerate() {
            if idx == 0 {
                let (rt, ruv, re) = refine_t(ts, t0, t1, p);
                if re > tol2 { return None; }
                cur_t = rt;
                out.push(ruv);
                continue;
            }
            if idx + 1 == pts_3d.len() {
                let (_, ruv, re) = refine_t(te, t0, t1, p);
                if re > tol2 { return None; }
                out.push(ruv);
                continue;
            }
            let (s_lo, s_hi) = if forward { (cur_t, hi_seg) } else { (lo_seg, cur_t) };
            let mut best = (cur_t, eval_uv(cur_t)?, f64::INFINITY);
            for &(t, uv, p3) in &samples {
                if t >= s_lo - 1e-12 && t <= s_hi + 1e-12 {
                    let e = d2(p3, p);
                    if e < best.2 {
                        best = (t, uv, e);
                    }
                }
            }
            let (rt, ruv, re) = refine_t(best.0, s_lo, s_hi, p);
            if re > tol2 {
                return None;
            }
            cur_t = rt;
            out.push(ruv);
        }
        Some(out)
    }

    pub(crate) fn edge_pcurve_candidates(
        &mut self,
        ec_id: u64,
        surf_id: u64,
        pts_3d: &[V3],
        surf: &FreeformSurface,
    ) -> Vec<Vec<(f64, f64)>> {
        let cids = self.pcurve_ids_for_edge(ec_id, surf_id);
        let mut out = Vec::with_capacity(cids.len());
        for cid in cids {
            if let Some(uvs) = self.match_pcurve_curve(cid, pts_3d, surf) {
                out.push(uvs);
            }
        }
        out
    }
}
