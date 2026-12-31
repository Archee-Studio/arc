use std::f64::consts::PI;

use super::Sdt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DatumGeom {
    Plane { normal: [f64; 3] },
    Cylinder { axis: [f64; 3] },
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
}

fn dominant_axis(v: [f64; 3]) -> usize {
    let (ax, ay, az) = (v[0].abs(), v[1].abs(), v[2].abs());
    if ax >= ay && ax >= az {
        0
    } else if ay >= az {
        1
    } else {
        2
    }
}

#[must_use]
pub fn build_drf_mask(datums: &[DatumFeature]) -> (DrfMask, Sdt) {
    let mut mask = DrfMask::default();
    let mut shift = Sdt::zero();
    for (idx, datum) in datums.iter().take(3).enumerate() {
        let gap = datum.shift_mm.max(0.0);
        match datum.geom {
            DatumGeom::Plane { normal } => {
                let axis = dominant_axis(normal);
                if idx == 0 {
                    match axis {
                        0 => {
                            mask.tx = true;
                            mask.ry = true;
                            mask.rz = true;
                            shift.tx += gap;
                        }
                        1 => {
                            mask.ty = true;
                            mask.rx = true;
                            mask.rz = true;
                            shift.ty += gap;
                        }
                        _ => {
                            mask.tz = true;
                            mask.rx = true;
                            mask.ry = true;
                            shift.tz += gap;
                        }
                    }
                } else if idx == 1 {
                    match axis {
                        0 => {
                            mask.tx = true;
                            shift.tx += gap;
                        }
                        1 => {
                            mask.ty = true;
                            shift.ty += gap;
                        }
                        _ => {
                            mask.tz = true;
                            shift.tz += gap;
                        }
                    }
                    if !mask.rz {
                        mask.rz = true;
                    } else if !mask.ry {
                        mask.ry = true;
                    } else {
                        mask.rx = true;
                    }
                } else {
                    match axis {
                        0 => {
                            mask.tx = true;
                            shift.tx += gap;
                        }
                        1 => {
                            mask.ty = true;
                            shift.ty += gap;
                        }
                        _ => {
                            mask.tz = true;
                            shift.tz += gap;
                        }
                    }
                }
            }
            DatumGeom::Cylinder { axis } => {
                let dom = dominant_axis(axis);
                match dom {
                    0 => {
                        mask.ty = true;
                        mask.tz = true;
                        mask.ry = true;
                        mask.rz = true;
                        shift.ty += gap;
                        shift.tz += gap;
                    }
                    1 => {
                        mask.tx = true;
                        mask.tz = true;
                        mask.rx = true;
                        mask.rz = true;
                        shift.tx += gap;
                        shift.tz += gap;
                    }
                    _ => {
                        mask.tx = true;
                        mask.ty = true;
                        mask.rx = true;
                        mask.ry = true;
                        shift.tx += gap;
                        shift.ty += gap;
                    }
                }
            }
        }
    }
    (mask, shift)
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
