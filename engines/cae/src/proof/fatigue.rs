use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaftSection {
    pub x_mm: f64,
    pub diameter_mm: f64,
    pub inner_diameter_mm: f64,
    pub bending_moment_nm: f64,
    pub torque_nm: f64,
    pub axial_force_n: f64,
    pub kf: f64,
    pub kfs: f64,
    pub se_mpa: f64,
    pub sut_mpa: f64,
    pub sy_mpa: f64,
    pub e_gpa: f64,
    pub deflection_mm: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaftSectionResult {
    pub x_mm: f64,
    pub sigma_a_mpa: f64,
    pub sigma_m_mpa: f64,
    pub tau_m_mpa: f64,
    pub vm_mean_mpa: f64,
    pub goodman_sf: f64,
    pub asme_elliptic_sf: f64,
    pub yield_sf: f64,
    pub governing_sf: f64,
    pub deflection_mm: f64,
    pub slope_rad: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaftProofReport {
    pub passed: bool,
    pub fatigue_passed: bool,
    pub deflection_passed: bool,
    pub min_sf: f64,
    pub min_goodman_sf: f64,
    pub min_asme_elliptic_sf: f64,
    pub min_yield_sf: f64,
    pub required_min_sf: f64,
    pub critical_fatigue_x_mm: f64,
    pub max_deflection_mm: f64,
    pub allowed_deflection_mm: f64,
    pub critical_deflection_x_mm: f64,
    pub max_slope_rad: f64,
    pub critical_slope_x_mm: f64,
    pub sections: Vec<ShaftSectionResult>,
    pub reason: Option<String>,
}

fn fail_report(min_sf: f64, max_deflection_mm: f64, reason: String) -> ShaftProofReport {
    ShaftProofReport {
        passed: false,
        fatigue_passed: false,
        deflection_passed: false,
        min_sf: 0.0,
        min_goodman_sf: 0.0,
        min_asme_elliptic_sf: 0.0,
        min_yield_sf: 0.0,
        required_min_sf: min_sf,
        critical_fatigue_x_mm: 0.0,
        max_deflection_mm: f64::NAN,
        allowed_deflection_mm: max_deflection_mm,
        critical_deflection_x_mm: 0.0,
        max_slope_rad: f64::NAN,
        critical_slope_x_mm: 0.0,
        sections: Vec::new(),
        reason: Some(reason),
    }
}

fn validate_section(sec: &ShaftSection) -> Option<&'static str> {
    let all_vals = [
        sec.x_mm,
        sec.diameter_mm,
        sec.inner_diameter_mm,
        sec.bending_moment_nm,
        sec.torque_nm,
        sec.axial_force_n,
        sec.kf,
        sec.kfs,
        sec.se_mpa,
        sec.sut_mpa,
        sec.sy_mpa,
        sec.e_gpa,
    ];
    if all_vals.iter().any(|v| !v.is_finite()) {
        return Some("spindle section contains non-finite value");
    }
    if let Some(d) = sec.deflection_mm
        && !d.is_finite()
    {
        return Some("spindle section deflection must be finite");
    }
    if sec.diameter_mm <= 0.0
        || sec.inner_diameter_mm < 0.0
        || sec.inner_diameter_mm >= sec.diameter_mm
    {
        return Some("spindle diameters must satisfy 0 <= inner_diameter < diameter");
    }
    if sec.kf <= 0.0 || sec.kfs <= 0.0 {
        return Some("stress concentration factors kf and kfs must be positive");
    }
    if sec.se_mpa <= 0.0 || sec.sut_mpa <= 0.0 || sec.sy_mpa <= 0.0 || sec.e_gpa <= 0.0 {
        return Some("material limits se, sut, sy, and modulus e must be positive");
    }
    None
}

struct SectionGeometry {
    area_mm2: f64,
    inertia_mm4: f64,
    zb_mm3: f64,
    zt_mm3: f64,
}

fn section_geometry(diameter_mm: f64, inner_diameter_mm: f64) -> SectionGeometry {
    let do2 = diameter_mm * diameter_mm;
    let di2 = inner_diameter_mm * inner_diameter_mm;
    let do4 = do2 * do2;
    let di4 = di2 * di2;
    let diff4 = do4 - di4;
    let area_mm2 = PI * (do2 - di2) / 4.0;
    let inertia_mm4 = PI * diff4 / 64.0;
    let zb_mm3 = PI * diff4 / (32.0 * diameter_mm);
    let zt_mm3 = PI * diff4 / (16.0 * diameter_mm);
    SectionGeometry {
        area_mm2,
        inertia_mm4,
        zb_mm3,
        zt_mm3,
    }
}

fn safe_inv(denom: f64) -> f64 {
    if denom > 0.0 {
        1.0 / denom
    } else {
        f64::INFINITY
    }
}

fn integrate_beam(ordered: &[&ShaftSection], curvatures: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = ordered.len();
    let mut theta = vec![0.0; n];
    let mut y = vec![0.0; n];
    if n < 2 {
        return (y, theta);
    }

    for i in 0..(n - 1) {
        let Some(s0) = ordered.get(i) else {
            break;
        };
        let Some(s1) = ordered.get(i + 1) else {
            break;
        };
        let dx = s1.x_mm - s0.x_mm;
        let k0 = curvatures.get(i).copied().unwrap_or(0.0);
        let k1 = curvatures.get(i + 1).copied().unwrap_or(0.0);
        let th0 = theta.get(i).copied().unwrap_or(0.0);
        let y0 = y.get(i).copied().unwrap_or(0.0);
        if let Some(th_next) = theta.get_mut(i + 1) {
            *th_next = th0 + 0.5 * (k0 + k1) * dx;
        }
        if let Some(y_next) = y.get_mut(i + 1) {
            *y_next = y0 + th0 * dx + ((2.0 * k0 + k1) / 6.0) * dx * dx;
        }
    }

    let x_start = ordered.first().map_or(0.0, |s| s.x_mm);
    let x_end = ordered.last().map_or(x_start, |s| s.x_mm);
    let span = x_end - x_start;
    if span > 0.0 {
        let y_end = y.last().copied().unwrap_or(0.0);
        let slope_shift = -y_end / span;
        for (i, sec) in ordered.iter().enumerate() {
            if let Some(th_slot) = theta.get_mut(i) {
                *th_slot += slope_shift;
            }
            if let Some(y_slot) = y.get_mut(i) {
                *y_slot += slope_shift * (sec.x_mm - x_start);
            }
        }
    }

    (y, theta)
}

#[must_use]
pub fn prove_spindle_envelope(
    sections: &[ShaftSection],
    min_sf: f64,
    max_deflection_mm: f64,
) -> ShaftProofReport {
    if !min_sf.is_finite() || min_sf <= 0.0 {
        return fail_report(
            min_sf,
            max_deflection_mm,
            "required min_sf must be finite and positive".to_owned(),
        );
    }
    if !max_deflection_mm.is_finite() || max_deflection_mm < 0.0 {
        return fail_report(
            min_sf,
            max_deflection_mm,
            "max_deflection_mm must be finite and non-negative".to_owned(),
        );
    }
    if sections.is_empty() {
        return fail_report(
            min_sf,
            max_deflection_mm,
            "spindle proof requires at least one section".to_owned(),
        );
    }
    for sec in sections {
        if let Some(msg) = validate_section(sec) {
            return fail_report(min_sf, max_deflection_mm, msg.to_owned());
        }
    }

    let mut ordered: Vec<&ShaftSection> = sections.iter().collect();
    ordered.sort_by(|a, b| a.x_mm.total_cmp(&b.x_mm));

    let curvatures: Vec<f64> = ordered
        .iter()
        .map(|sec| {
            let geom = section_geometry(sec.diameter_mm, sec.inner_diameter_mm);
            let m_nmm = sec.bending_moment_nm * 1000.0;
            let e_mpa = sec.e_gpa * 1000.0;
            m_nmm / (e_mpa * geom.inertia_mm4)
        })
        .collect();
    let (beam_y, beam_theta) = integrate_beam(&ordered, &curvatures);

    let mut results = Vec::with_capacity(ordered.len());
    let mut best_sf = f64::INFINITY;
    let mut best_goodman = f64::INFINITY;
    let mut best_asme = f64::INFINITY;
    let mut best_yield = f64::INFINITY;
    let mut critical_fatigue_x_mm = ordered.first().map_or(0.0, |s| s.x_mm);
    let mut worst_defl = 0.0_f64;
    let mut critical_deflection_x_mm = critical_fatigue_x_mm;
    let mut worst_slope = 0.0_f64;
    let mut critical_slope_x_mm = critical_fatigue_x_mm;

    for (idx, sec) in ordered.iter().enumerate() {
        let geom = section_geometry(sec.diameter_mm, sec.inner_diameter_mm);
        let sigma_a_mpa = sec.kf * sec.bending_moment_nm.abs() * 1000.0 / geom.zb_mm3;
        let sigma_m_mpa = sec.kf * sec.axial_force_n.abs() / geom.area_mm2;
        let tau_m_mpa = sec.kfs * sec.torque_nm.abs() * 1000.0 / geom.zt_mm3;
        let vm_mean_mpa = (sigma_m_mpa * sigma_m_mpa + 3.0 * tau_m_mpa * tau_m_mpa).sqrt();

        let goodman_inv = (sigma_a_mpa / sec.se_mpa) + (vm_mean_mpa / sec.sut_mpa);
        let goodman_sf = safe_inv(goodman_inv);

        let a_term = sigma_a_mpa / sec.se_mpa;
        let m_term = vm_mean_mpa / sec.sy_mpa;
        let asme_inv = (a_term * a_term + m_term * m_term).sqrt();
        let asme_elliptic_sf = safe_inv(asme_inv);

        let peak_sum = sigma_a_mpa + sigma_m_mpa;
        let vm_max = (peak_sum * peak_sum + 3.0 * tau_m_mpa * tau_m_mpa).sqrt();
        let yield_sf = if vm_max > 0.0 {
            sec.sy_mpa / vm_max
        } else {
            f64::INFINITY
        };
        let governing_sf = goodman_sf.min(yield_sf);

        let deflection_mm = sec
            .deflection_mm
            .unwrap_or_else(|| beam_y.get(idx).copied().unwrap_or(0.0));
        let slope_rad = beam_theta.get(idx).copied().unwrap_or(0.0);

        if governing_sf < best_sf {
            best_sf = governing_sf;
            critical_fatigue_x_mm = sec.x_mm;
        }
        best_goodman = best_goodman.min(goodman_sf);
        best_asme = best_asme.min(asme_elliptic_sf);
        best_yield = best_yield.min(yield_sf);

        if deflection_mm.abs() > worst_defl {
            worst_defl = deflection_mm.abs();
            critical_deflection_x_mm = sec.x_mm;
        }
        if slope_rad.abs() > worst_slope {
            worst_slope = slope_rad.abs();
            critical_slope_x_mm = sec.x_mm;
        }

        results.push(ShaftSectionResult {
            x_mm: sec.x_mm,
            sigma_a_mpa,
            sigma_m_mpa,
            tau_m_mpa,
            vm_mean_mpa,
            goodman_sf,
            asme_elliptic_sf,
            yield_sf,
            governing_sf,
            deflection_mm,
            slope_rad,
        });
    }

    let fatigue_passed = !best_sf.is_nan() && best_sf >= min_sf;
    let deflection_passed = worst_defl.is_finite() && worst_defl <= max_deflection_mm;
    let passed = fatigue_passed && deflection_passed;

    let reason = if passed {
        None
    } else if !fatigue_passed && !deflection_passed {
        Some(format!(
            "min sf {best_sf:.4} < {min_sf:.4} at x={critical_fatigue_x_mm:.2} mm and max deflection {worst_defl:.4} mm > {max_deflection_mm:.4} mm at x={critical_deflection_x_mm:.2} mm"
        ))
    } else if !fatigue_passed {
        Some(format!(
            "min sf {best_sf:.4} < {min_sf:.4} at x={critical_fatigue_x_mm:.2} mm"
        ))
    } else {
        Some(format!(
            "max deflection {worst_defl:.4} mm > {max_deflection_mm:.4} mm at x={critical_deflection_x_mm:.2} mm"
        ))
    };

    ShaftProofReport {
        passed,
        fatigue_passed,
        deflection_passed,
        min_sf: best_sf,
        min_goodman_sf: best_goodman,
        min_asme_elliptic_sf: best_asme,
        min_yield_sf: best_yield,
        required_min_sf: min_sf,
        critical_fatigue_x_mm,
        max_deflection_mm: worst_defl,
        allowed_deflection_mm: max_deflection_mm,
        critical_deflection_x_mm,
        max_slope_rad: worst_slope,
        critical_slope_x_mm,
        sections: results,
        reason,
    }
}
