use std::f64::consts::PI;

use super::Sdt;

const RANK_EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DatumGeom {
    Plane { normal: [f64; 3] },
    Cylinder { axis: [f64; 3] },
    Point { point: [f64; 3] },
    PlaneAt { normal: [f64; 3], point: [f64; 3] },
    CylinderAt { axis: [f64; 3], point: [f64; 3] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DatumFeature {
    pub letter: String,
    pub geom: DatumGeom,
    pub shift_mm: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrfMask {
    pub rx: bool,
    pub ry: bool,
    pub rz: bool,
    pub tx: bool,
    pub ty: bool,
    pub tz: bool,
}

impl DrfMask {
    #[must_use]
    pub fn locked_count(self) -> usize {
        usize::from(self.rx)
            + usize::from(self.ry)
            + usize::from(self.rz)
            + usize::from(self.tx)
            + usize::from(self.ty)
            + usize::from(self.tz)
    }

    fn flag_mut(&mut self, idx: usize) -> Option<&mut bool> {
        match idx {
            0 => Some(&mut self.tx),
            1 => Some(&mut self.ty),
            2 => Some(&mut self.tz),
            3 => Some(&mut self.rx),
            4 => Some(&mut self.ry),
            5 => Some(&mut self.rz),
            _ => None,
        }
    }

    fn is_locked(self, idx: usize) -> bool {
        match idx {
            0 => self.tx,
            1 => self.ty,
            2 => self.tz,
            3 => self.rx,
            4 => self.ry,
            5 => self.rz,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrfFrame {
    pub origin: [f64; 3],
    pub e1: [f64; 3],
    pub e2: [f64; 3],
    pub e3: [f64; 3],
    pub rank: usize,
    pub mask: DrfMask,
    pub shift: Sdt,
    pub redundant: bool,
    pub is_full_lock: bool,
    pub basis: [[f64; 6]; 6],
    pub scale_mm: f64,
}

impl DrfFrame {
    #[must_use]
    pub fn world_to_local_vec(&self, v: [f64; 3]) -> [f64; 3] {
        [dot3(v, self.e1), dot3(v, self.e2), dot3(v, self.e3)]
    }

    #[must_use]
    pub fn world_to_local_point(&self, p: [f64; 3]) -> [f64; 3] {
        self.world_to_local_vec(sub3(p, self.origin))
    }

    #[must_use]
    pub fn residual_norm(&self, twist: [f64; 6]) -> f64 {
        let s = self.scale_mm.max(1.0);
        let scaled = [
            twist[0],
            twist[1],
            twist[2],
            twist[3] * s,
            twist[4] * s,
            twist[5] * s,
        ];
        let mut sq = 0.0_f64;
        for row in self.basis.iter().take(self.rank) {
            let d = dot6(*row, scaled);
            sq += d * d;
        }
        sq.sqrt()
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f64; 3]) -> f64 {
    dot3(v, v).sqrt()
}

fn try_normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm3(v);
    if !n.is_finite() || n <= 1e-12 {
        return None;
    }
    Some([v[0] / n, v[1] / n, v[2] / n])
}

fn basis_perp(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ref_axis = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let proj = sub3(ref_axis, scale3(n, dot3(ref_axis, n)));
    let u = try_normalize3(proj).unwrap_or([1.0, 0.0, 0.0]);
    let v = try_normalize3(cross3(n, u)).unwrap_or([0.0, 1.0, 0.0]);
    (u, v)
}

fn datum_origin(geom: DatumGeom) -> Option<[f64; 3]> {
    match geom {
        DatumGeom::Point { point }
        | DatumGeom::PlaneAt { point, .. }
        | DatumGeom::CylinderAt { point, .. } => Some(point),
        DatumGeom::Plane { .. } | DatumGeom::Cylinder { .. } => None,
    }
}

fn datum_direction(geom: DatumGeom) -> Option<[f64; 3]> {
    match geom {
        DatumGeom::Plane { normal } | DatumGeom::PlaneAt { normal, .. } => try_normalize3(normal),
        DatumGeom::Cylinder { axis } | DatumGeom::CylinderAt { axis, .. } => try_normalize3(axis),
        DatumGeom::Point { .. } => None,
    }
}

fn construct_frame(datums: &[DatumFeature]) -> ([f64; 3], [f64; 3], [f64; 3], [f64; 3]) {
    let origin = datums
        .iter()
        .find_map(|d| datum_origin(d.geom))
        .unwrap_or([0.0, 0.0, 0.0]);

    let mut e3_opt = datums.iter().find_map(|d| datum_direction(d.geom));
    if e3_opt.is_none() {
        for d in datums {
            if let Some(p) = datum_origin(d.geom)
                && let Some(dir) = try_normalize3(sub3(p, origin))
            {
                e3_opt = Some(dir);
                break;
            }
        }
    }
    let e3 = e3_opt.unwrap_or([0.0, 0.0, 1.0]);

    let mut e2_opt: Option<[f64; 3]> = None;
    for d in datums {
        if let Some(dir) = datum_direction(d.geom) {
            let perp = sub3(dir, scale3(e3, dot3(dir, e3)));
            if norm3(perp) > RANK_EPS {
                e2_opt = try_normalize3(perp);
                break;
            }
        }
    }
    if e2_opt.is_none() {
        for d in datums {
            if let Some(p) = datum_origin(d.geom) {
                let delta = sub3(p, origin);
                let perp = sub3(delta, scale3(e3, dot3(delta, e3)));
                if norm3(perp) > RANK_EPS {
                    e2_opt = try_normalize3(perp);
                    break;
                }
            }
        }
    }
    let e2 = e2_opt.unwrap_or_else(|| {
        if e3[2].abs() > 0.9 && e3[0].abs() < 0.1 && e3[1].abs() < 0.1 {
            [0.0, 1.0, 0.0]
        } else {
            basis_perp(e3).0
        }
    });
    let e1 = try_normalize3(cross3(e2, e3)).unwrap_or([1.0, 0.0, 0.0]);
    (origin, e1, e2, e3)
}

fn dot6(a: [f64; 6], b: [f64; 6]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] + a[4] * b[4] + a[5] * b[5]
}

fn norm6(v: [f64; 6]) -> f64 {
    dot6(v, v).sqrt()
}

fn push_constraint_row(
    basis: &mut [[f64; 6]; 6],
    rank: &mut usize,
    mask: &mut DrfMask,
    row: [f64; 6],
) -> bool {
    if *rank >= 6 {
        return false;
    }
    let raw_norm = norm6(row);
    if !raw_norm.is_finite() || raw_norm <= RANK_EPS {
        return false;
    }
    let mut r = [
        row[0] / raw_norm,
        row[1] / raw_norm,
        row[2] / raw_norm,
        row[3] / raw_norm,
        row[4] / raw_norm,
        row[5] / raw_norm,
    ];
    for _pass in 0..2 {
        for q in basis.iter().take(*rank) {
            let proj = dot6(r, *q);
            r = [
                r[0] - proj * q[0],
                r[1] - proj * q[1],
                r[2] - proj * q[2],
                r[3] - proj * q[3],
                r[4] - proj * q[4],
                r[5] - proj * q[5],
            ];
        }
    }
    let rem = norm6(r);
    if !rem.is_finite() || rem <= RANK_EPS {
        return false;
    }
    let q = [
        r[0] / rem,
        r[1] / rem,
        r[2] / rem,
        r[3] / rem,
        r[4] / rem,
        r[5] / rem,
    ];
    if let Some(slot) = basis.get_mut(*rank) {
        *slot = q;
    }
    *rank += 1;

    let mut chosen: Option<(usize, f64)> = None;
    for (idx, &val) in q.iter().enumerate() {
        if mask.is_locked(idx) {
            continue;
        }
        let mag = val.abs();
        if chosen.is_none_or(|(_, best)| mag > best) {
            chosen = Some((idx, mag));
        }
    }
    if let Some((idx, _)) = chosen
        && let Some(flag) = mask.flag_mut(idx)
    {
        *flag = true;
    }
    true
}

fn datum_rows(
    geom: DatumGeom,
    origin: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
    e3: [f64; 3],
    scale: f64,
) -> Vec<[f64; 6]> {
    let to_local_vec = |v: [f64; 3]| [dot3(v, e1), dot3(v, e2), dot3(v, e3)];
    let to_local_pt = |p: [f64; 3]| to_local_vec(sub3(p, origin));
    let trans_row = |dir_l: [f64; 3], p_l: [f64; 3]| -> [f64; 6] {
        let m = scale3(cross3(p_l, dir_l), 1.0 / scale);
        [dir_l[0], dir_l[1], dir_l[2], m[0], m[1], m[2]]
    };
    match geom {
        DatumGeom::Plane { normal } => {
            let Some(n_w) = try_normalize3(normal) else {
                return Vec::new();
            };
            let n = to_local_vec(n_w);
            let (u, v) = basis_perp(n);
            vec![
                [n[0], n[1], n[2], 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, u[0], u[1], u[2]],
                [0.0, 0.0, 0.0, v[0], v[1], v[2]],
            ]
        }
        DatumGeom::PlaneAt { normal, point } => {
            let Some(n_w) = try_normalize3(normal) else {
                return Vec::new();
            };
            let n = to_local_vec(n_w);
            let p = to_local_pt(point);
            let (u, v) = basis_perp(n);
            vec![
                trans_row(n, p),
                [0.0, 0.0, 0.0, u[0], u[1], u[2]],
                [0.0, 0.0, 0.0, v[0], v[1], v[2]],
            ]
        }
        DatumGeom::Cylinder { axis } => {
            let Some(a_w) = try_normalize3(axis) else {
                return Vec::new();
            };
            let a = to_local_vec(a_w);
            let (u, v) = basis_perp(a);
            vec![
                [u[0], u[1], u[2], 0.0, 0.0, 0.0],
                [v[0], v[1], v[2], 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, u[0], u[1], u[2]],
                [0.0, 0.0, 0.0, v[0], v[1], v[2]],
            ]
        }
        DatumGeom::CylinderAt { axis, point } => {
            let Some(a_w) = try_normalize3(axis) else {
                return Vec::new();
            };
            let a = to_local_vec(a_w);
            let p = to_local_pt(point);
            let (u, v) = basis_perp(a);
            vec![
                trans_row(u, p),
                trans_row(v, p),
                [0.0, 0.0, 0.0, u[0], u[1], u[2]],
                [0.0, 0.0, 0.0, v[0], v[1], v[2]],
            ]
        }
        DatumGeom::Point { point } => {
            let p = to_local_pt(point);
            vec![
                trans_row([1.0, 0.0, 0.0], p),
                trans_row([0.0, 1.0, 0.0], p),
                trans_row([0.0, 0.0, 1.0], p),
            ]
        }
    }
}

#[must_use]
pub fn solve_drf(datums: &[DatumFeature]) -> DrfFrame {
    let (origin, e1, e2, e3) = construct_frame(datums);
    let mut scale_mm = 1.0_f64;
    for d in datums {
        if let Some(p) = datum_origin(d.geom) {
            let local = [
                dot3(sub3(p, origin), e1),
                dot3(sub3(p, origin), e2),
                dot3(sub3(p, origin), e3),
            ];
            scale_mm = scale_mm.max(norm3(local));
        }
    }
    let mut basis = [[0.0_f64; 6]; 6];
    let mut rank = 0_usize;
    let mut mask = DrfMask::default();
    let mut shift = Sdt::zero();
    let mut redundant = false;

    for datum in datums {
        let rows = datum_rows(datum.geom, origin, e1, e2, e3, scale_mm);
        if rows.is_empty() {
            redundant = true;
            continue;
        }
        let before = rank;
        for row in rows {
            let _ = push_constraint_row(&mut basis, &mut rank, &mut mask, row);
        }
        if rank == before {
            redundant = true;
            continue;
        }
        let gap = datum.shift_mm.max(0.0);
        if gap > 0.0 {
            match datum.geom {
                DatumGeom::Plane { normal } | DatumGeom::PlaneAt { normal, .. } => {
                    if let Some(n) = try_normalize3(normal) {
                        shift.tx += gap * n[0].abs();
                        shift.ty += gap * n[1].abs();
                        shift.tz += gap * n[2].abs();
                    }
                }
                DatumGeom::Cylinder { axis } | DatumGeom::CylinderAt { axis, .. } => {
                    if let Some(a) = try_normalize3(axis) {
                        shift.tx += gap * (1.0 - a[0] * a[0]).max(0.0).sqrt();
                        shift.ty += gap * (1.0 - a[1] * a[1]).max(0.0).sqrt();
                        shift.tz += gap * (1.0 - a[2] * a[2]).max(0.0).sqrt();
                    }
                }
                DatumGeom::Point { .. } => {
                    shift.tx += gap;
                    shift.ty += gap;
                    shift.tz += gap;
                }
            }
        }
    }

    DrfFrame {
        origin,
        e1,
        e2,
        e3,
        rank,
        mask,
        shift,
        redundant,
        is_full_lock: rank == 6,
        basis,
        scale_mm,
    }
}

#[must_use]
pub fn build_drf_mask(datums: &[DatumFeature]) -> (DrfMask, Sdt) {
    let frame = solve_drf(datums);
    (frame.mask, frame.shift)
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChainLink {
    pub label: String,
    pub sdt: Sdt,
    pub rot: [[f64; 3]; 3],
    pub trans_mm: [f64; 3],
    pub jacobian: f64,
}

impl ChainLink {
    #[must_use]
    pub const fn identity(label: String, sdt: Sdt, jacobian: f64) -> Self {
        Self {
            label,
            sdt,
            rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans_mm: [0.0, 0.0, 0.0],
            jacobian,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StackupReport {
    pub nominal_clearance_mm: f64,
    pub wc_half_mm: f64,
    pub rss_half_mm: f64,
    pub wc_margin_mm: f64,
    pub rss_margin_mm: f64,
    pub loop_sdt_wc: Sdt,
    pub loop_sdt_rss: Sdt,
    pub links: usize,
}

#[must_use]
pub fn evaluate_stackup(nominal_clearance_mm: f64, chain: &[ChainLink]) -> StackupReport {
    let mut wc_sdt = Sdt::zero();
    let mut rss_sq = Sdt::zero();
    let mut wc_half_mm = 0.0_f64;
    let mut rss_half_sq = 0.0_f64;
    for link in chain {
        let mapped = link.sdt.adjoint(link.rot, link.trans_mm).abs();
        let j = link.jacobian.abs();
        let scaled = mapped.scale(j);
        wc_sdt = wc_sdt.sum(scaled);
        rss_sq = rss_sq.sq_add(scaled);
        let contrib = scaled.trans_norm();
        wc_half_mm += contrib;
        rss_half_sq += contrib * contrib;
    }
    let rss_half_mm = rss_half_sq.sqrt();
    StackupReport {
        nominal_clearance_mm,
        wc_half_mm,
        rss_half_mm,
        wc_margin_mm: nominal_clearance_mm - wc_half_mm,
        rss_margin_mm: nominal_clearance_mm - rss_half_mm,
        loop_sdt_wc: wc_sdt,
        loop_sdt_rss: rss_sq.sqrt(),
        links: chain.len(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BearingMisalignment {
    pub span_mm: f64,
    pub theta_a_wc_arcmin: f64,
    pub theta_b_wc_arcmin: f64,
    pub theta_a_rss_arcmin: f64,
    pub theta_b_rss_arcmin: f64,
    pub limit_arcmin: f64,
    pub within_limit: bool,
}

#[must_use]
pub fn bearing_misalignment(
    sdt_a: Sdt,
    sdt_b: Sdt,
    span_mm: f64,
    flex_slope_a_rad: f64,
    flex_slope_b_rad: f64,
    limit_arcmin: f64,
) -> BearingMisalignment {
    let s = span_mm.max(1e-3);
    let to_arcmin = |rad: f64| rad * (180.0 * 60.0 / PI);
    let du = sdt_b.tx.abs() + sdt_a.tx.abs();
    let dv = sdt_b.ty.abs() + sdt_a.ty.abs();
    let du_rss = (sdt_b.tx * sdt_b.tx + sdt_a.tx * sdt_a.tx).sqrt();
    let dv_rss = (sdt_b.ty * sdt_b.ty + sdt_a.ty * sdt_a.ty).sqrt();

    let theta_a_wc = ((sdt_a.rx.abs() + du / s).powi(2) + (sdt_a.ry.abs() + dv / s).powi(2)).sqrt()
        + flex_slope_a_rad.abs();
    let theta_b_wc = ((sdt_b.rx.abs() + du / s).powi(2) + (sdt_b.ry.abs() + dv / s).powi(2)).sqrt()
        + flex_slope_b_rad.abs();

    let theta_a_rss = ((sdt_a.rx * sdt_a.rx + (du_rss / s).powi(2))
        + (sdt_a.ry * sdt_a.ry + (dv_rss / s).powi(2)))
    .sqrt()
        + flex_slope_a_rad.abs();
    let theta_b_rss = ((sdt_b.rx * sdt_b.rx + (du_rss / s).powi(2))
        + (sdt_b.ry * sdt_b.ry + (dv_rss / s).powi(2)))
    .sqrt()
        + flex_slope_b_rad.abs();

    let theta_a_wc_arcmin = to_arcmin(theta_a_wc);
    let theta_b_wc_arcmin = to_arcmin(theta_b_wc);
    let theta_a_rss_arcmin = to_arcmin(theta_a_rss);
    let theta_b_rss_arcmin = to_arcmin(theta_b_rss);
    let within_limit = theta_a_wc_arcmin <= limit_arcmin && theta_b_wc_arcmin <= limit_arcmin;

    BearingMisalignment {
        span_mm: s,
        theta_a_wc_arcmin,
        theta_b_wc_arcmin,
        theta_a_rss_arcmin,
        theta_b_rss_arcmin,
        limit_arcmin,
        within_limit,
    }
}
