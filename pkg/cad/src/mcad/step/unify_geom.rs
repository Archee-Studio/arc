use arc_kernel::mesh::{Edge, Face, Line, Surface};
use arc_kernel::solid::V3;

pub(super) const EPS_L: f64 = 1e-5;
pub(super) const EPS_THETA: f64 = 1e-4;
pub(super) const EPS_MATCH: f64 = 1e-4;
const EPS_AABB: f64 = 1e-3;

pub(super) fn norm_plane(s: Surface) -> Option<(V3, V3)> {
    match s {
        Surface::Plane { at, normal } => {
            let len = normal.size();
            (len > 1e-12).then(|| (at, normal * (1.0 / len)))
        }
        Surface::Cylinder { .. }
        | Surface::Cone { .. }
        | Surface::Sphere { .. }
        | Surface::Torus { .. } => None,
    }
}

pub(super) fn plane_world_normal(face: &Face) -> Option<V3> {
    let (_, n) = norm_plane(face.surface)?;
    Some(if face.outward { n } else { n * -1.0 })
}

pub(super) fn same_domain(a: Surface, b: Surface) -> bool {
    match (a, b) {
        (Surface::Plane { at: pa, normal: na }, Surface::Plane { at: pb, normal: nb }) => {
            let (ua, ub) = (na.unit(), nb.unit());
            ua.dot(ub).abs() >= 1.0 - EPS_THETA && (pb - pa).dot(ua).abs() <= EPS_L
        }
        (
            Surface::Cylinder { at: pa, axis: ua, radius: ra },
            Surface::Cylinder { at: pb, axis: ub, radius: rb },
        ) => {
            let (da, db) = (ua.unit(), ub.unit());
            da.dot(db).abs() >= 1.0 - EPS_THETA
                && (pb - pa).cross(da).size() <= EPS_L
                && (ra - rb).abs() <= EPS_L
        }
        (
            Surface::Cone { at: pa, axis: ua, radius: ra, slope: sa },
            Surface::Cone { at: pb, axis: ub, radius: rb, slope: sb },
        ) => {
            let (da, db) = (ua.unit(), ub.unit());
            let dot = da.dot(db);
            let turn = if dot >= 0.0 { 1.0 } else { -1.0 };
            dot.abs() >= 1.0 - EPS_THETA
                && (pb - pa).cross(da).size() <= EPS_L
                && (sa - sb * turn).abs() <= EPS_THETA
                && (ra + sa * da.dot(pb - pa) - rb).abs() <= EPS_L
        }
        (Surface::Sphere { at: pa, radius: ra }, Surface::Sphere { at: pb, radius: rb }) => {
            (pb - pa).size() <= EPS_L && (ra - rb).abs() <= EPS_L
        }
        _ => false,
    }
}

pub(super) fn aligned_outward(fa: &Face, fb: &Face) -> bool {
    match (fa.surface, fb.surface) {
        (Surface::Plane { normal: na, .. }, Surface::Plane { normal: nb, .. }) => {
            let same_dir = na.unit().dot(nb.unit()) >= 0.0;
            if same_dir {
                fa.outward == fb.outward
            } else {
                fa.outward != fb.outward
            }
        }
        (Surface::Cylinder { .. }, Surface::Cylinder { .. })
        | (Surface::Cone { .. }, Surface::Cone { .. })
        | (Surface::Sphere { .. }, Surface::Sphere { .. }) => fa.outward == fb.outward,
        _ => false,
    }
}

pub(super) fn aabbs_touch(low_a: V3, high_a: V3, low_b: V3, high_b: V3) -> bool {
    low_a.x <= high_b.x + EPS_AABB
        && high_a.x >= low_b.x - EPS_AABB
        && low_a.y <= high_b.y + EPS_AABB
        && high_a.y >= low_b.y - EPS_AABB
        && low_a.z <= high_b.z + EPS_AABB
        && high_a.z >= low_b.z - EPS_AABB
}

fn closed_circle(ring: &[(usize, bool)], edges: &[Edge]) -> Option<(usize, bool, V3, f64)> {
    if ring.len() != 1 {
        return None;
    }
    let &(ei, sense) = ring.first()?;
    let edge = edges.get(ei)?;
    if edge.ends.0 != edge.ends.1 {
        return None;
    }
    match edge.line {
        Line::Circle { at, radius, .. } if radius.is_finite() && radius > 0.0 => {
            Some((ei, sense, at, radius))
        }
        Line::Straight | Line::Free | Line::Circle { .. } => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct RadialFace {
    pub(super) origin: V3,
    pub(super) normal: V3,
    pub(super) inner: Option<(usize, bool, f64)>,
    pub(super) outer: (usize, bool, f64),
}

impl RadialFace {
    pub(super) fn r_in(self) -> f64 {
        self.inner.map_or(0.0, |(_, _, r)| r)
    }

    pub(super) fn r_out(self) -> f64 {
        self.outer.2
    }
}

pub(super) fn radial_face(face: &Face, edges: &[Edge]) -> Option<RadialFace> {
    let (_, normal) = norm_plane(face.surface)?;
    if face.loops.is_empty() || face.loops.len() > 2 {
        return None;
    }
    let mut circles = Vec::with_capacity(face.loops.len());
    for ring in &face.loops {
        circles.push(closed_circle(ring, edges)?);
    }
    circles.sort_by(|a, b| a.3.total_cmp(&b.3));
    if circles.len() == 1 {
        let (ei, sense, at, r) = *circles.first()?;
        return Some(RadialFace {
            origin: at,
            normal,
            inner: None,
            outer: (ei, sense, r),
        });
    }
    let (in_ei, in_s, in_at, r_in) = *circles.first()?;
    let (out_ei, out_s, out_at, r_out) = *circles.get(1)?;
    if (out_at - in_at).cross(normal).size() > EPS_MATCH || r_out - r_in <= EPS_MATCH {
        return None;
    }
    Some(RadialFace {
        origin: out_at,
        normal,
        inner: Some((in_ei, in_s, r_in)),
        outer: (out_ei, out_s, r_out),
    })
}

fn same_edge_geom(ea: &Edge, eb: &Edge, corners: &[V3]) -> Option<bool> {
    let (pa0, pa1) = (corners.get(ea.ends.0).copied()?, corners.get(ea.ends.1).copied()?);
    let (pb0, pb1) = (corners.get(eb.ends.0).copied()?, corners.get(eb.ends.1).copied()?);
    match (&ea.line, &eb.line) {
        (Line::Straight, Line::Straight) => {
            if (pa0 - pb0).size() <= EPS_MATCH && (pa1 - pb1).size() <= EPS_MATCH {
                Some(false)
            } else if (pa0 - pb1).size() <= EPS_MATCH && (pa1 - pb0).size() <= EPS_MATCH {
                Some(true)
            } else {
                None
            }
        }
        (
            Line::Circle { at: ca, normal: na, radius: ra },
            Line::Circle { at: cb, normal: nb, radius: rb },
        ) if ea.ends.0 == ea.ends.1 && eb.ends.0 == eb.ends.1 => {
            if (*ca - *cb).size() <= EPS_MATCH
                && (ra - rb).abs() <= EPS_MATCH
                && na.unit().dot(nb.unit()).abs() >= 1.0 - EPS_THETA
            {
                Some(na.unit().dot(nb.unit()) < 0.0)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn exact_poly_match(
    fa: &Face,
    fb: &Face,
    edges: &[Edge],
    corners: &[V3],
) -> Option<Vec<(usize, usize, bool)>> {
    if fa.loops.len() != 1 || fb.loops.len() != 1 {
        return None;
    }
    let ra = fa.loops.first()?;
    let rb = fb.loops.first()?;
    if ra.len() != rb.len() || ra.len() < 2 {
        return None;
    }
    let mut used = vec![false; rb.len()];
    let mut welds = Vec::with_capacity(ra.len());
    for &(ea_idx, sa) in ra {
        let ea = edges.get(ea_idx)?;
        let mut found = None;
        for (j, &(eb_idx, sb)) in rb.iter().enumerate() {
            if used.get(j).copied().unwrap_or(true) {
                continue;
            }
            let eb = edges.get(eb_idx)?;
            if same_edge_geom(ea, eb, corners).is_some() {
                if let Some(slot) = used.get_mut(j) {
                    *slot = true;
                }
                found = Some((eb_idx, ea_idx, sa == sb));
                break;
            }
        }
        welds.push(found?);
    }
    Some(welds)
}
