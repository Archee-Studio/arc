use std::f64::consts::TAU;

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::{is_point_inside_mesh, triangle_centroid, Lbvh, MeshError, TriMesh};

const MM_TO_M: f64 = 1e-3;
const M_TO_MM: f64 = 1e3;
const Z_OFF: f64 = 2e-4;
const EPS: f64 = 1e-9;
const SWEEP_SEGS: usize = 24;
const CYL_SEGS: usize = 32;
const H_MIN_M: f64 = 0.008;
const SPAN_EPS: f64 = 1e-6;
const GRAVITY: f64 = 9.806_65;
pub const DEFAULT_MAX_LIFT_TILT_DEG: f64 = 5.0;
pub const ISO_15534_KNUCKLE_MARGIN_MM: f64 = 30.0;
pub const SOCKET_RADIAL_ALLOWANCE_MM: f64 = 2.0;
pub const ISO_2860_BARE_HAND_DIA_MM: f64 = 110.0;
pub const ISO_2860_GLOVED_HAND_DIA_MM: f64 = 150.0;
pub const ISO_2860_SINGLE_ARM_DIA_MM: f64 = 200.0;
pub const ISO_15534_INDEX_FINGER_DEPTH_MM: f64 = 59.0;
pub const ISO_15534_FLAT_HAND_DEPTH_MM: f64 = 88.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DinWrenchSpec {
    pub thread_mm: f64, pub across_flats_mm: f64, pub wrench_len_mm: f64, pub open_head_width_mm: f64,
    pub open_thick_mm: f64, pub ring_head_od_mm: f64, pub ring_thick_mm: f64, pub socket_d1_mm: f64,
    pub socket_d2_mm: f64, pub socket_len_mm: f64,
}

const fn dw(v: [f64; 10]) -> DinWrenchSpec {
    let [t, s, wl, ow, ot, ro, rt, d1, d2, sl] = v;
    DinWrenchSpec {
        thread_mm: t, across_flats_mm: s, wrench_len_mm: wl, open_head_width_mm: ow, open_thick_mm: ot,
        ring_head_od_mm: ro, ring_thick_mm: rt, socket_d1_mm: d1, socket_d2_mm: d2, socket_len_mm: sl,
    }
}

pub const DIN_WRENCH_CATALOG: [DinWrenchSpec; 8] = [
    dw([6.0, 10.0, 144.0, 23.0, 4.6, 15.7, 7.3, 15.0, 23.3, 38.0]),
    dw([8.0, 13.0, 169.0, 29.2, 5.9, 19.7, 8.4, 19.0, 23.3, 38.0]),
    dw([10.0, 17.0, 212.0, 37.5, 7.1, 25.6, 10.2, 24.0, 23.2, 38.0]),
    dw([12.0, 19.0, 233.0, 41.3, 8.4, 28.3, 11.4, 27.0, 23.2, 38.0]),
    dw([14.0, 21.0, 254.0, 44.5, 7.9, 30.7, 12.4, 29.2, 26.0, 41.5]),
    dw([16.0, 24.0, 285.0, 50.3, 9.0, 36.1, 14.0, 32.1, 27.8, 42.0]),
    dw([20.0, 30.0, 390.0, 62.1, 11.4, 43.0, 16.5, 40.0, 33.8, 46.0]),
    dw([24.0, 36.0, 412.0, 73.9, 10.9, 51.3, 17.5, 47.0, 33.0, 46.0]),
];

impl DinWrenchSpec {
    #[must_use]
    pub fn catalog() -> &'static [Self] { &DIN_WRENCH_CATALOG }

    #[must_use]
    pub fn lookup(thread_mm: f64) -> Option<Self> {
        if !thread_mm.is_finite() || thread_mm <= 0.0 { return None; }
        DIN_WRENCH_CATALOG.iter().copied().find(|e| (e.thread_mm - thread_mm).abs() <= 0.01)
    }

    #[must_use]
    pub fn socket_clearance_radius_mm(self) -> f64 {
        0.5 * self.socket_d1_mm.max(self.socket_d2_mm) + SOCKET_RADIAL_ALLOWANCE_MM
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrenchProfile { SixPoint, TwelvePoint }

impl WrenchProfile {
    #[must_use]
    pub fn swing_arc_deg(self) -> f64 {
        match self { Self::SixPoint => 60.0, Self::TwelvePoint => 30.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrenchEnd { OpenEnd, RingEnd }

#[derive(Debug, Clone, PartialEq)]
pub struct WrenchSwingQuery {
    pub fastener_id: String, pub thread_mm: f64, pub head_origin: [f64; 3], pub axis_dir: [f64; 3],
    pub start_dir: Option<[f64; 3]>, pub start_angle_deg: f64, pub profile: WrenchProfile,
    pub end: WrenchEnd, pub exposed_bolt_mm: f64, pub include_knuckle_margin: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct WrenchSwingReport {
    pub fastener_id: String, pub thread_mm: f64, pub swing_arc_deg: f64, pub wrench_pass: bool,
    pub socket_pass: bool, pub pass: bool, pub min_wrench_clearance_mm: f64,
    pub min_socket_clearance_mm: f64, pub min_clearance_mm: f64, pub colliding_obstacle: Option<String>,
    pub wrench_blockers: Vec<String>, pub socket_blockers: Vec<String>, pub standard_ref: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessEnvelopeKind {
    IndexFinger, FlatHandFourFinger, BareHandOpening, GlovedHandOpening, SingleArmOpening,
}

impl AccessEnvelopeKind {
    #[must_use]
    pub fn is_rectangular(self) -> bool { matches!(self, Self::FlatHandFourFinger) }

    #[must_use]
    pub fn cross_section_mm(self) -> (f64, f64) {
        match self {
            Self::IndexFinger => (23.0, 23.0),
            Self::FlatHandFourFinger => (97.0, 30.0),
            Self::BareHandOpening => (ISO_2860_BARE_HAND_DIA_MM, ISO_2860_BARE_HAND_DIA_MM),
            Self::GlovedHandOpening => (ISO_2860_GLOVED_HAND_DIA_MM, ISO_2860_GLOVED_HAND_DIA_MM),
            Self::SingleArmOpening => (ISO_2860_SINGLE_ARM_DIA_MM, ISO_2860_SINGLE_ARM_DIA_MM),
        }
    }

    #[must_use]
    pub fn max_depth_mm(self) -> f64 {
        match self {
            Self::IndexFinger => ISO_15534_INDEX_FINGER_DEPTH_MM,
            Self::FlatHandFourFinger => ISO_15534_FLAT_HAND_DEPTH_MM,
            Self::BareHandOpening | Self::GlovedHandOpening => 152.0,
            Self::SingleArmOpening => 340.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandAccessQuery {
    pub port_id: String, pub port_origin: [f64; 3], pub approach_dir: [f64; 3],
    pub width_axis: Option<[f64; 3]>, pub depth_mm: f64, pub envelope: AccessEnvelopeKind,
}
#[derive(Debug, Clone, PartialEq)]
pub struct HandAccessReport {
    pub port_id: String, pub envelope: AccessEnvelopeKind, pub depth_mm: f64, pub max_depth_mm: f64,
    pub depth_pass: bool, pub corridor_pass: bool, pub pass: bool, pub min_clearance_mm: f64,
    pub colliding_obstacle: Option<String>, pub blocking_obstacles: Vec<String>, pub standard_ref: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct MassBody<'a> { pub name: &'a str, pub mesh: &'a TriMesh, pub density_kg_m3: f64 }

#[derive(Debug, Clone, PartialEq)]
pub struct LiftingEye { pub name: String, pub position_m: [f64; 3] }

#[derive(Debug, Clone, PartialEq)]
pub struct EyeLoadShare { pub name: String, pub fraction: f64, pub force_n: f64 }

#[derive(Debug, Clone, PartialEq)]
pub struct LiftingCogReport {
    pub total_mass_kg: f64, pub cog_m: [f64; 3], pub lift_anchor_m: [f64; 3], pub lateral_offset_mm: f64,
    pub vertical_drop_mm: f64, pub tilt_deg: f64, pub max_tilt_deg: f64, pub cog_inside_span: bool,
    pub load_shares: Vec<EyeLoadShare>, pub pass: bool,
}

#[derive(Clone, Copy)]
struct Frame { o: Vec3, axis: Vec3, u: Vec3, v: Vec3 }

impl Frame {
    fn new(o_raw: [f64; 3], axis_raw: [f64; 3], ref_raw: Option<[f64; 3]>) -> Result<Self, MeshError> {
        let o = pt3(o_raw)?;
        let [ax, ay, az] = axis_raw;
        let axis = Vec3::new(ax, ay, az).try_normalize()?;
        let (du, dv) = Vec3::orthonormal_basis(axis)?;
        if let Some(rr) = ref_raw {
            let r = pt3(rr)?;
            let proj = r - axis.scale(r.dot(axis));
            if proj.norm() > EPS {
                let u = proj.try_normalize()?;
                return Ok(Self { o, axis, u, v: axis.cross(u).try_normalize()? });
            }
        }
        Ok(Self { o, axis, u: du, v: dv })
    }

    fn polar(&self, r: f64, theta: f64) -> Vec3 {
        self.u.scale(theta.cos() * r) + self.v.scale(theta.sin() * r)
    }
}

fn u32_f64(i: usize) -> Result<f64, MeshError> {
    u32::try_from(i).map(f64::from).map_err(|_e| MeshError::IndexOverflow)
}

fn pt3(raw: [f64; 3]) -> Result<Vec3, MeshError> {
    let [x, y, z] = raw;
    let p = Vec3::new(x, y, z);
    if p.is_finite() { Ok(p) } else { Err(MeshError::InvalidRayDirection) }
}

fn ring_prism(fr: Frame, offs: &[Vec3], z0: f64, z1: f64, tag: &str) -> Result<TriMesh, MeshError> {
    let n = offs.len();
    if n < 3 { return Err(MeshError::EmptyMesh); }
    let (pb, pt) = (fr.o + fr.axis.scale(z0), fr.o + fr.axis.scale(z1));
    let topo = TopoId::derive("serviceability", tag, "prism")?;
    let mut m = TriMesh::default();
    let (mut bi, mut ti) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for &off in offs { bi.push(m.push_vertex(pb + off)?); ti.push(m.push_vertex(pt + off)?); }
    let (bc, tc) = (m.push_vertex(pb)?, m.push_vertex(pt)?);
    for i in 0..n {
        let nx = (i + 1) % n;
        let (Some(&b0), Some(&b1), Some(&t0), Some(&t1)) = (bi.get(i), bi.get(nx), ti.get(i), ti.get(nx)) else {
            return Err(MeshError::IndexOverflow);
        };
        for tri in [[bc, b1, b0], [tc, t0, t1], [b0, b1, t1], [b0, t1, t0]] { m.push_triangle(tri, topo)?; }
    }
    m.validate_buffers()?;
    Ok(m)
}

fn cyl_mesh(fr: Frame, r: f64, z0: f64, z1: f64, tag: &str) -> Result<TriMesh, MeshError> {
    let sf = u32_f64(CYL_SEGS)?;
    let offs: Vec<Vec3> = (0..CYL_SEGS).map(|i| Ok(fr.polar(r, TAU * u32_f64(i)? / sf))).collect::<Result<_, MeshError>>()?;
    ring_prism(fr, &offs, z0, z1, tag)
}

fn rect_mesh(fr: Frame, hw: f64, hh: f64, z0: f64, z1: f64) -> Result<TriMesh, MeshError> {
    let offs = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(a, b)| fr.u.scale(a) + fr.v.scale(b));
    ring_prism(fr, &offs, z0, z1, "hand")
}

fn sector_mesh(fr: Frame, head_r: f64, handle_r: f64, start: f64, arc: f64, z: (f64, f64)) -> Result<TriMesh, MeshError> {
    let (cap, sf) = (12_usize, u32_f64(SWEEP_SEGS)?);
    let cf = u32_f64(cap)?;
    let mut offs = Vec::with_capacity(SWEEP_SEGS + cap);
    for i in 0..=SWEEP_SEGS { offs.push(fr.polar(handle_r, start + arc * u32_f64(i)? / sf)); }
    for i in 1..cap { offs.push(fr.polar(head_r, start + arc + (TAU - arc) * u32_f64(i)? / cf)); }
    ring_prism(fr, &offs, z.0, z.1, "wrench")
}

fn eval_env(env: &TriMesh, obs_list: &[(&str, &TriMesh)], req_m: f64) -> Result<(f64, Option<String>, Vec<String>), MeshError> {
    if obs_list.is_empty() { return Ok((f64::INFINITY, None, Vec::new())); }
    let (eb, ea) = (Lbvh::from_mesh(env)?, env.aabb()?);
    let ep = triangle_centroid(env.triangle(0)?.0);
    let (mut min_d, mut near, mut blk) = (f64::INFINITY, None, Vec::new());
    for &(name, obs) in obs_list {
        obs.validate_buffers()?;
        if obs.triangle_count() == 0 { continue; }
        let (ob, oa) = (Lbvh::from_mesh(obs)?, obs.aabb()?);
        let op = triangle_centroid(obs.triangle(0)?.0);
        let hit = ea.intersects(oa) && (!eb.find_mesh_clashes(env, &ob, obs)?.is_empty() || is_point_inside_mesh(ep, obs, &ob)? || is_point_inside_mesh(op, env, &eb)?);
        let d_min = if hit { 0.0 } else {
            let mut best = min_d.max(req_m + EPS);
            for (s, d, db, da) in [(env, obs, &ob, oa), (obs, env, &eb, ea)] {
                for vi in 0..s.vertex_count() {
                    let p = s.vertex(u32::try_from(vi).map_err(|_e| MeshError::IndexOverflow)?)?;
                    if da.distance_sq_to_point(p).sqrt() >= best { continue; }
                    let dist = db.min_distance_to_point(d, p)?.distance;
                    if dist < best { best = dist; }
                }
            }
            best
        };
        if hit || d_min < req_m - EPS { blk.push(name.to_owned()); }
        if d_min < min_d { min_d = d_min; near = Some(name.to_owned()); }
    }
    let mm = if min_d.is_finite() { (min_d - req_m) * M_TO_MM } else { f64::INFINITY };
    Ok((mm, blk.first().cloned().or(if min_d <= req_m { near } else { None }), blk))
}

fn chk_f(name: &'static str, v: f64, positive: bool) -> Result<(), MeshError> {
    if !v.is_finite() || (if positive { v <= 0.0 } else { v < 0.0 }) {
        return Err(MeshError::InvalidTolerance { name, value: v });
    }
    Ok(())
}

pub fn audit_wrench_swing(q: &WrenchSwingQuery, obs: &[(&str, &TriMesh)]) -> Result<WrenchSwingReport, MeshError> {
    let s = DinWrenchSpec::lookup(q.thread_mm).ok_or(MeshError::InvalidTolerance { name: "thread_mm", value: q.thread_mm })?;
    if !q.start_angle_deg.is_finite() { return Err(MeshError::InvalidTolerance { name: "start_angle_deg", value: q.start_angle_deg }); }
    chk_f("exposed_bolt_mm", q.exposed_bolt_mm, false)?;
    let fr = Frame::new(q.head_origin, q.axis_dir, q.start_dir)?;
    let arc = q.profile.swing_arc_deg();
    let (hw, ht) = match q.end { WrenchEnd::OpenEnd => (s.open_head_width_mm, s.open_thick_mm), WrenchEnd::RingEnd => (s.ring_head_od_mm, s.ring_thick_mm) };
    let mgn = if q.include_knuckle_margin { ISO_15534_KNUCKLE_MARGIN_MM * MM_TO_M } else { 0.0 };
    let wm = sector_mesh(fr, 0.5 * hw * MM_TO_M, s.wrench_len_mm * MM_TO_M, q.start_angle_deg.to_radians(), arc.to_radians(), (Z_OFF, Z_OFF + (ht * MM_TO_M).max(H_MIN_M)))?;
    let sm = cyl_mesh(fr, s.socket_clearance_radius_mm() * MM_TO_M, Z_OFF, Z_OFF + (s.socket_len_mm + q.exposed_bolt_mm) * MM_TO_M, "socket")?;
    let (w_mm, wh, wrench_blockers) = eval_env(&wm, obs, mgn)?;
    let (s_mm, sh, socket_blockers) = eval_env(&sm, obs, 0.0)?;
    let (wp, sp) = (wrench_blockers.is_empty(), socket_blockers.is_empty());
    Ok(WrenchSwingReport {
        fastener_id: q.fastener_id.clone(), thread_mm: s.thread_mm, swing_arc_deg: arc,
        wrench_pass: wp, socket_pass: sp, pass: wp && sp, min_wrench_clearance_mm: w_mm,
        min_socket_clearance_mm: s_mm, min_clearance_mm: w_mm.min(s_mm), colliding_obstacle: wh.or(sh),
        wrench_blockers, socket_blockers, standard_ref: "ISO 691 / DIN 3113 / DIN 3124 / MIL-STD-1472H",
    })
}

pub fn audit_hand_access(q: &HandAccessQuery, obs: &[(&str, &TriMesh)]) -> Result<HandAccessReport, MeshError> {
    chk_f("depth_mm", q.depth_mm, true)?;
    let fr = Frame::new(q.port_origin, q.approach_dir, q.width_axis)?;
    let (w, h) = q.envelope.cross_section_mm();
    let z1 = q.depth_mm * MM_TO_M;
    let z0 = Z_OFF.min(z1 * 0.1);
    let env = if q.envelope.is_rectangular() { rect_mesh(fr, 0.5 * w * MM_TO_M, 0.5 * h * MM_TO_M, z0, z1)? } else { cyl_mesh(fr, 0.5 * w * MM_TO_M, z0, z1, "hand")? };
    let (min_clearance_mm, colliding_obstacle, blocking_obstacles) = eval_env(&env, obs, 0.0)?;
    let max_depth_mm = q.envelope.max_depth_mm();
    let (dp, cp) = (q.depth_mm <= max_depth_mm + 1e-6, blocking_obstacles.is_empty());
    Ok(HandAccessReport {
        port_id: q.port_id.clone(), envelope: q.envelope, depth_mm: q.depth_mm, max_depth_mm,
        depth_pass: dp, corridor_pass: cp, pass: dp && cp, min_clearance_mm, colliding_obstacle,
        blocking_obstacles, standard_ref: "ISO 15534-3 / ISO 2860",
    })
}

fn vol_and_cog(mesh: &TriMesh) -> Result<(f64, Vec3), MeshError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 { return Err(MeshError::EmptyMesh); }
    let ([origin, _, _], _) = mesh.triangle(0)?;
    let (mut vol, mut mom) = (0.0_f64, Vec3::ZERO);
    for ti in 0..mesh.triangle_count() {
        let ([a, b, c], _) = mesh.triangle(ti)?;
        let (qa, qb, qc) = (a - origin, b - origin, c - origin);
        let tv = qa.dot(qb.cross(qc)) / 6.0;
        vol += tv;
        mom = mom + (qa + qb + qc).scale(tv * 0.25);
    }
    if vol.abs() <= 1e-18 { return Err(MeshError::EmptyMesh); }
    Ok((vol.abs(), origin + mom.scale(1.0 / vol)))
}

fn cross_2d(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn in_hull_2d(points: &[(f64, f64)], pt: (f64, f64)) -> bool {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let half = |it: &mut dyn Iterator<Item = &(f64, f64)>| {
        let mut h: Vec<(f64, f64)> = Vec::new();
        for &p in it {
            while h.len() >= 2 {
                let (Some(&a), Some(&b)) = (h.get(h.len() - 2), h.last()) else { break };
                if cross_2d(a, b, p) <= 0.0 { let _ = h.pop(); } else { break }
            }
            h.push(p);
        }
        let _ = h.pop();
        h
    };
    let mut hull = half(&mut pts.iter());
    hull.extend(half(&mut pts.iter().rev()));
    let Some(&(mut p)) = hull.last() else { return false };
    hull.len() >= 3 && hull.iter().all(|&c| { let ok = cross_2d(p, c, pt) >= -SPAN_EPS; p = c; ok })
}

fn poly_shares(pts: &[(f64, f64)]) -> Result<Vec<f64>, MeshError> {
    if let [a, b, c] = *pts {
        let d = cross_2d(a, b, c);
        if d.abs() > SPAN_EPS * SPAN_EPS {
            let (w0, w1) = (cross_2d((0.0, 0.0), b, c) / d, cross_2d((0.0, 0.0), c, a) / d);
            let w2 = 1.0 - w0 - w1;
            if w0 >= -SPAN_EPS && w1 >= -SPAN_EPS && w2 >= -SPAN_EPS { return Ok(vec![w0.max(0.0), w1.max(0.0), w2.max(0.0)]); }
        }
    }
    let inv: Vec<f64> = pts.iter().map(|&(x, y)| { let r = x.hypot(y); if r <= SPAN_EPS { 1e6 } else { 1.0 / r } }).collect();
    let s: f64 = inv.iter().sum();
    if s <= 0.0 { return Ok(vec![1.0 / u32_f64(pts.len())?; pts.len()]); }
    Ok(inv.into_iter().map(|w| w / s).collect())
}

pub fn audit_lifting_cog(bodies: &[MassBody<'_>], eyes: &[LiftingEye], up_dir: [f64; 3], max_tilt_deg: f64) -> Result<LiftingCogReport, MeshError> {
    if bodies.is_empty() || eyes.is_empty() { return Err(MeshError::EmptyMesh); }
    if !max_tilt_deg.is_finite() || max_tilt_deg <= 0.0 || max_tilt_deg >= 90.0 {
        return Err(MeshError::InvalidTolerance { name: "max_tilt_deg", value: max_tilt_deg });
    }
    let [ux, uy, uz] = up_dir;
    let up = Vec3::new(ux, uy, uz).try_normalize()?;
    let (u, v) = Vec3::orthonormal_basis(up)?;
    let (mut mass_kg, mut mom) = (0.0_f64, Vec3::ZERO);
    for b in bodies {
        chk_f("density_kg_m3", b.density_kg_m3, true)?;
        let (vol, c) = vol_and_cog(b.mesh)?;
        let m = vol * b.density_kg_m3;
        mass_kg += m;
        mom = mom + c.scale(m);
    }
    let cog = mom.scale(1.0 / mass_kg);
    let epts: Vec<Vec3> = eyes.iter().map(|e| pt3(e.position_m)).collect::<Result<_, _>>()?;
    let (anchor, inside, shares) = match epts.as_slice() {
        [p0] => (*p0, (*p0 - cog).dot(u).hypot((*p0 - cog).dot(v)) <= SPAN_EPS, vec![1.0]),
        [p0, p1] => {
            let d = *p1 - *p0;
            let (du, dv) = (d.dot(u), d.dot(v));
            let l2 = du * du + dv * dv;
            let tr = if l2 > SPAN_EPS * SPAN_EPS { ((cog - *p0).dot(u) * du + (cog - *p0).dot(v) * dv) / l2 } else { 0.5 };
            let t = tr.clamp(0.0, 1.0);
            (*p0 + d.scale(t), (-SPAN_EPS..=1.0 + SPAN_EPS).contains(&tr), vec![1.0 - t, t])
        }
        many => {
            let rel: Vec<(f64, f64)> = many.iter().map(|&p| { let r = p - cog; (r.dot(u), r.dot(v)) }).collect();
            let avg = many.iter().copied().fold(Vec3::ZERO, |a, p| a + p).scale(1.0 / u32_f64(many.len())?);
            (avg, in_hull_2d(&rel, (0.0, 0.0)), poly_shares(&rel)?)
        }
    };
    let d = anchor - cog;
    let (lat, vert) = (d.dot(u).hypot(d.dot(v)), d.dot(up));
    let tilt = lat.atan2(vert).to_degrees();
    let tw = mass_kg * GRAVITY;
    let ls = eyes.iter().zip(shares).map(|(e, f)| EyeLoadShare { name: e.name.clone(), fraction: f, force_n: tw * f }).collect();
    Ok(LiftingCogReport {
        total_mass_kg: mass_kg, cog_m: [cog.x, cog.y, cog.z], lift_anchor_m: [anchor.x, anchor.y, anchor.z],
        lateral_offset_mm: lat * M_TO_MM, vertical_drop_mm: vert * M_TO_MM, tilt_deg: tilt, max_tilt_deg,
        cog_inside_span: inside, load_shares: ls, pass: inside && vert > 0.0 && tilt <= max_tilt_deg,
    })
}
