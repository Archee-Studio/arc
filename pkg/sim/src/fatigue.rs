use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BearingKind {
    Ball,
    Roller,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BearingSpec {
    pub designation: &'static str,
    pub kind: BearingKind,
    pub d_mm: f64,
    pub outer_d_mm: f64,
    pub width_mm: f64,
    pub dyn_c_n: f64,
    pub static_c0_n: f64,
    pub fatigue_cu_n: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Iso281Report {
    pub l10h: f64,
    pub l10mh: f64,
    pub nu_cst: f64,
    pub nu1_cst: f64,
    pub kappa: f64,
    pub a_iso: f64,
    pub low_kappa_warning: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FkmMaterialKind {
    Steel,
    SgIron,
    GreyIron,
    WroughtAl,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Din743NotchSpec {
    pub d_mm: f64,
    pub outer_d_mm: f64,
    pub fillet_r_mm: f64,
    pub rm_mpa: f64,
    pub sigma_wb_mpa: f64,
    pub tau_wt_mpa: f64,
    pub rz_um: f64,
    pub k_v: f64,
    pub sigma_a_mpa: f64,
    pub tau_a_mpa: f64,
    pub is_keyway: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Din743Report {
    pub alpha_k: f64,
    pub grad_g_prime: f64,
    pub s_g_mm: f64,
    pub n_sigma: f64,
    pub beta_sigma: f64,
    pub k2_size: f64,
    pub k_f_surface: f64,
    pub k_sigma: f64,
    pub sigma_adk_mpa: f64,
    pub tau_adk_mpa: f64,
    pub safety_factor_sd: f64,
    pub passed: bool,
}

fn check_pos(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v <= 0.0 {
        return Err(SimError::InvalidSpec {
            field,
            detail: format!("must be > 0, got {v}"),
        });
    }
    Ok(())
}

#[must_use]
pub fn skf_catalog_bearing(designation: &str) -> Option<BearingSpec> {
    match designation {
        "618/5" => Some(BearingSpec {
            designation: "618/5",
            kind: BearingKind::Ball,
            d_mm: 5.0,
            outer_d_mm: 11.0,
            width_mm: 3.0,
            dyn_c_n: 468.0,
            static_c0_n: 143.0,
            fatigue_cu_n: 6.0,
        }),
        "61900" => Some(BearingSpec {
            designation: "61900",
            kind: BearingKind::Ball,
            d_mm: 10.0,
            outer_d_mm: 22.0,
            width_mm: 6.0,
            dyn_c_n: 2700.0,
            static_c0_n: 1270.0,
            fatigue_cu_n: 54.0,
        }),
        "6001" => Some(BearingSpec {
            designation: "6001",
            kind: BearingKind::Ball,
            d_mm: 12.0,
            outer_d_mm: 28.0,
            width_mm: 8.0,
            dyn_c_n: 5400.0,
            static_c0_n: 2360.0,
            fatigue_cu_n: 100.0,
        }),
        _ => None,
    }
}

pub fn mineral_oil_iso_vg46_cst(temp_c: f64) -> Result<f64, SimError> {
    if !temp_c.is_finite() || temp_c <= -200.0 {
        return Err(SimError::InvalidSpec {
            field: "oil.temp_c",
            detail: "temperature must be finite and > -200 C".to_owned(),
        });
    }
    let t1: f64 = 40.0 + 273.15;
    let t2: f64 = 100.0 + 273.15;
    let w1 = (46.0_f64 + 0.7).log10().log10();
    let w2 = (6.8_f64 + 0.7).log10().log10();
    let b = (w1 - w2) / (t2.log10() - t1.log10());
    let a = w1 + b * t1.log10();
    let t_k = temp_c + 273.15;
    let w = a - b * t_k.log10();
    let nu = 10.0_f64.powf(10.0_f64.powf(w)) - 0.7;
    Ok(nu.max(0.5))
}

#[must_use]
pub fn iso281_nu1_cst(rpm: f64, d_m_mm: f64) -> f64 {
    if rpm < 1000.0 {
        45_000.0 * rpm.powf(-0.83) * d_m_mm.powf(-0.5)
    } else {
        45.0 * rpm.powf(-0.5) * d_m_mm.powf(-0.5)
    }
}

pub fn evaluate_iso281_life(
    bearing: &BearingSpec,
    equiv_p_n: f64,
    rpm: f64,
    e_c: f64,
    nu_cst: f64,
) -> Result<Iso281Report, SimError> {
    check_pos("bearing.d_mm", bearing.d_mm)?;
    check_pos("bearing.outer_d_mm", bearing.outer_d_mm)?;
    check_pos("bearing.dyn_c_n", bearing.dyn_c_n)?;
    check_pos("bearing.fatigue_cu_n", bearing.fatigue_cu_n)?;
    check_pos("bearing.equiv_p_n", equiv_p_n)?;
    check_pos("bearing.rpm", rpm)?;
    check_pos("bearing.nu_cst", nu_cst)?;
    if !e_c.is_finite() || e_c < 0.0 || e_c > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "bearing.e_c",
            detail: "contamination factor e_C must lie in [0, 1]".to_owned(),
        });
    }
    let d_m = 0.5 * (bearing.d_mm + bearing.outer_d_mm);
    let nu1 = iso281_nu1_cst(rpm, d_m);
    let kappa_raw = nu_cst / nu1;
    let low_kappa_warning = kappa_raw < 0.1;
    let kappa = kappa_raw.clamp(0.1, 4.0);
    let x_ratio = e_c * bearing.fatigue_cu_n / equiv_p_n;
    let (p_exp, a_iso) = match bearing.kind {
        BearingKind::Ball => {
            let (c1, c2) = if kappa < 0.4 {
                (2.2649, 0.054_381)
            } else if kappa < 1.0 {
                (1.9987, 0.19087)
            } else {
                (1.9987, 0.071_739)
            };
            let base = (2.5671 - c1 / kappa.powf(c2)).max(0.0);
            let inner = 1.0 - base.powf(0.83) * x_ratio.powf(1.0 / 3.0);
            let a = if inner <= 0.0 {
                50.0
            } else {
                (0.1 * inner.powf(-9.3)).min(50.0)
            };
            (3.0, a)
        }
        BearingKind::Roller => {
            let (c1, c2) = if kappa < 0.4 {
                (1.3993, 0.054_381)
            } else if kappa < 1.0 {
                (1.2348, 0.19087)
            } else {
                (1.2348, 0.071_739)
            };
            let base = (1.5859 - c1 / kappa.powf(c2)).max(0.0);
            let inner = 1.0 - base.powf(0.4) * x_ratio.powf(0.4);
            let a = if inner <= 0.0 {
                50.0
            } else {
                (0.1 * inner.powf(-9.185)).min(50.0)
            };
            (10.0 / 3.0, a)
        }
    };
    let l10h = (1.0e6 / (60.0 * rpm)) * (bearing.dyn_c_n / equiv_p_n).powf(p_exp);
    Ok(Iso281Report {
        l10h,
        l10mh: a_iso * l10h,
        nu_cst,
        nu1_cst: nu1,
        kappa,
        a_iso,
        low_kappa_warning,
    })
}

#[must_use]
pub fn fkm_mean_stress_sensitivity(kind: FkmMaterialKind, rm_mpa: f64) -> f64 {
    let (a_m, b_m) = match kind {
        FkmMaterialKind::Steel => (0.35, -0.1),
        FkmMaterialKind::SgIron => (0.35, 0.05),
        FkmMaterialKind::GreyIron => (0.0, 0.5),
        FkmMaterialKind::WroughtAl => (1.0, -0.04),
    };
    a_m * 1e-3 * rm_mpa + b_m
}

pub fn fkm_haigh_factor(m_sigma: f64, sigma_m_mpa: f64, sigma_a_mpa: f64) -> Result<f64, SimError> {
    check_pos("fkm.sigma_a_mpa", sigma_a_mpa)?;
    if !m_sigma.is_finite() || !sigma_m_mpa.is_finite() {
        return Err(SimError::NonFinite {
            field: "fkm.haigh",
            value: m_sigma + sigma_m_mpa,
        });
    }
    let ratio = sigma_m_mpa / sigma_a_mpa;
    let k_ak = if ratio <= -1.0 {
        1.0 - m_sigma
    } else if ratio <= 1.0 {
        1.0 / (1.0 + m_sigma * ratio)
    } else {
        (1.0 + m_sigma / 3.0) / (1.0 + m_sigma)
    };
    Ok(k_ak.max(0.1))
}

pub fn fkm_static_utilization(
    sigma_eq_mpa: f64,
    rp02_mpa: f64,
    n_pl: f64,
    j_ges: f64,
) -> Result<f64, SimError> {
    if !sigma_eq_mpa.is_finite() || sigma_eq_mpa < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "fkm.sigma_eq_mpa",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    check_pos("fkm.rp02_mpa", rp02_mpa)?;
    check_pos("fkm.n_pl", n_pl)?;
    check_pos("fkm.j_ges", j_ges)?;
    let sigma_sk = rp02_mpa * n_pl;
    Ok((sigma_eq_mpa * j_ges) / sigma_sk)
}

pub fn evaluate_din743_shaft(spec: &Din743NotchSpec) -> Result<Din743Report, SimError> {
    check_pos("din743.d_mm", spec.d_mm)?;
    check_pos("din743.outer_d_mm", spec.outer_d_mm)?;
    check_pos("din743.fillet_r_mm", spec.fillet_r_mm)?;
    check_pos("din743.rm_mpa", spec.rm_mpa)?;
    check_pos("din743.sigma_wb_mpa", spec.sigma_wb_mpa)?;
    check_pos("din743.tau_wt_mpa", spec.tau_wt_mpa)?;
    check_pos("din743.k_v", spec.k_v)?;
    if spec.outer_d_mm <= spec.d_mm {
        return Err(SimError::InvalidSpec {
            field: "din743.outer_d_mm",
            detail: "D must exceed d".to_owned(),
        });
    }
    let d = spec.d_mm;
    let r = spec.fillet_r_mm;
    let t = 0.5 * (spec.outer_d_mm - d);
    let tr = t / r;
    let rd = r / d;
    let alpha_k = if spec.is_keyway {
        2.15
    } else {
        let rt = r / t;
        let d_ratio = d / spec.outer_d_mm;
        1.0 + (0.62 * rt + 2.0 * 5.8 * rd * (1.0 + 2.0 * rd).powi(2) + 0.2 * rt.powi(3) * d_ratio).powf(-0.5)
    };
    let grad_g_prime = (2.0 / r) * (1.0 + 1.0 / ((8.0 * tr).sqrt() + 2.0));
    let s_g_mm = 10.0_f64.powf(-spec.rm_mpa / 2700.0);
    let n_sigma = 1.0 + (s_g_mm * grad_g_prime).sqrt();
    let beta_sigma = if spec.is_keyway {
        (2.1 * (d / 40.0).powf(0.15)).max(1.0)
    } else {
        (alpha_k / n_sigma).max(1.0)
    };
    let k2_size = (1.0 - 0.2 * (d.max(7.5) / 7.5).log10() / 20.0_f64.log10()).clamp(0.65, 1.0);
    let k_f_surface = (1.0 - 0.22 * (spec.rz_um.max(1.0)).log10() * ((spec.rm_mpa / 2000.0).log10() + 1.0)).clamp(0.5, 1.0);
    let k_sigma = ((beta_sigma / k2_size) + (1.0 / k_f_surface) - 1.0) / spec.k_v;
    let beta_tau = (1.0 + 0.6 * (beta_sigma - 1.0)).max(1.0);
    let k_tau = ((beta_tau / k2_size) + (1.0 / (0.575 * k_f_surface + 0.425)) - 1.0) / spec.k_v;
    let sigma_adk = spec.sigma_wb_mpa / k_sigma;
    let tau_adk = spec.tau_wt_mpa / k_tau;
    let u2 = (spec.sigma_a_mpa / sigma_adk).powi(2) + (spec.tau_a_mpa / tau_adk).powi(2);
    let safety_factor_sd = if u2 > 0.0 { u2.sqrt().recip() } else { f64::INFINITY };
    Ok(Din743Report {
        alpha_k,
        grad_g_prime,
        s_g_mm,
        n_sigma,
        beta_sigma,
        k2_size,
        k_f_surface,
        k_sigma,
        sigma_adk_mpa: sigma_adk,
        tau_adk_mpa: tau_adk,
        safety_factor_sd,
        passed: safety_factor_sd >= 1.2,
    })
}
