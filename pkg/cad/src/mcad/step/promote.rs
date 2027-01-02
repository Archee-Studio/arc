use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv};
use crate::mcad::step::read_env::{Env, StepSurfaceCounts};

pub(crate) fn count_analytic(surf: Surface, counts: &mut StepSurfaceCounts) {
    match surf {
        Surface::Plane { .. } => counts.plane = counts.plane.saturating_add(1),
        Surface::Cylinder { .. } => counts.cylinder = counts.cylinder.saturating_add(1),
        Surface::Cone { .. } => counts.cone = counts.cone.saturating_add(1),
        Surface::Sphere { .. } => counts.sphere = counts.sphere.saturating_add(1),
        Surface::Torus { .. } => counts.torus = counts.torus.saturating_add(1),
    }
}

pub(crate) fn offset_analytic(surf: Surface, dist: f64) -> Option<Surface> {
    match surf {
        Surface::Plane { at, normal } => Some(Surface::Plane { at: at + normal * dist, normal }),
        Surface::Cylinder { at, axis, radius } => {
            let r = radius + dist;
            (r > 1e-9).then_some(Surface::Cylinder { at, axis, radius: r })
        }
        Surface::Cone { at, axis, radius, slope } => {
            let r = radius + dist * (1.0 + slope * slope).sqrt();
            (r >= 0.0).then_some(Surface::Cone { at, axis, radius: r, slope })
        }
        Surface::Sphere { at, radius } => {
            let r = radius + dist;
            (r > 1e-9).then_some(Surface::Sphere { at, radius: r })
        }
        Surface::Torus { at, axis, major, minor } => {
            let m = minor + dist;
            (m > 1e-9).then_some(Surface::Torus { at, axis, major, minor: m })
        }
    }
}

impl Env<'_> {
    pub(crate) fn try_promote_revolution(
        &mut self,
        curve_id: u64,
        origin: V3,
        axis: V3,
    ) -> Option<Surface> {
        let cid = self.curve_3d(curve_id)?;
        let ent = self.entity(cid)?;
        let cname = ent.name.clone();
        let cargs = ent.args.clone();
        let ls = self.length_scale();
        let ax = if axis.size() > 1e-12 { axis.unit() } else { return None };
        match cname.as_str() {
            "CIRCLE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let cf = self.frame(parse_entity_ref(f.get(1)?)?)?;
                let r = parse_finite_f64(f.get(2)?, "step.rev.circ.r").ok()? * ls;
                if r <= 1e-9 || !r.is_finite() {
                    return None;
                }
                if cf.axis.dot(ax).abs() > 1e-4 {
                    return None;
                }
                if (cf.origin - origin).dot(cf.axis).abs() > 1e-3 * r.max(1.0) {
                    return None;
                }
                let proj = origin + ax * (cf.origin - origin).dot(ax);
                let major = (cf.origin - proj).size();
                if major <= 1e-4 * r.max(1.0) {
                    Some(Surface::Sphere { at: proj, radius: r })
                } else if major > r + 1e-6 {
                    Some(Surface::Torus { at: proj, axis: ax, major, minor: r })
                } else {
                    None
                }
            }
            "LINE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let p = self.point(parse_entity_ref(f.get(1)?)?)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vf = split_top_level_csv(&self.entity(vid)?.args).ok()?;
                let d = self.dir(parse_entity_ref(vf.get(1)?)?)?;
                let rel = p - origin;
                if rel.cross(ax).dot(d).abs() > 1e-4 * rel.size().max(1.0) {
                    return None;
                }
                let dz = d.dot(ax);
                let proj = origin + ax * rel.dot(ax);
                let rad_vec = p - proj;
                let r = rad_vec.size();
                if dz.abs() <= 1e-5 {
                    Some(Surface::Plane { at: p, normal: ax })
                } else if d.cross(ax).size() <= 1e-5 {
                    (r > 1e-9).then_some(Surface::Cylinder { at: origin, axis: ax, radius: r })
                } else if r > 1e-9 {
                    let dr = (d - ax * dz).dot(rad_vec * (1.0 / r));
                    let slope = dr / dz;
                    slope.is_finite().then_some(Surface::Cone { at: proj, axis: ax, radius: r, slope })
                } else {
                    let tan_a = (d - ax * dz).size() / dz.abs();
                    tan_a.is_finite().then_some(Surface::Cone { at: proj, axis: ax, radius: 0.0, slope: tan_a })
                }
            }
            _ => None,
        }
    }

    pub(crate) fn try_promote_extrusion(
        &mut self,
        curve_id: u64,
        dir: V3,
    ) -> Option<Surface> {
        let cid = self.curve_3d(curve_id)?;
        let ent = self.entity(cid)?;
        let cname = ent.name.clone();
        let cargs = ent.args.clone();
        let ls = self.length_scale();
        let ed = if dir.size() > 1e-12 { dir.unit() } else { return None };
        match cname.as_str() {
            "CIRCLE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let cf = self.frame(parse_entity_ref(f.get(1)?)?)?;
                let r = parse_finite_f64(f.get(2)?, "step.ext.circ.r").ok()? * ls;
                if r > 1e-9 && cf.axis.cross(ed).size() <= 1e-5 {
                    Some(Surface::Cylinder { at: cf.origin, axis: ed, radius: r })
                } else {
                    None
                }
            }
            "LINE" => {
                let f = split_top_level_csv(&cargs).ok()?;
                let p = self.point(parse_entity_ref(f.get(1)?)?)?;
                let vid = parse_entity_ref(f.get(2)?)?;
                let vf = split_top_level_csv(&self.entity(vid)?.args).ok()?;
                let d = self.dir(parse_entity_ref(vf.get(1)?)?)?;
                let n = d.cross(ed);
                (n.size() > 1e-5).then_some(Surface::Plane { at: p, normal: n.unit() })
            }
            _ => None,
        }
    }
}
