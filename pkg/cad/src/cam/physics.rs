use core::f64::consts::PI;

use crate::cam::error::CamError;

const TABLE: &str = include_str!("../../data/cutting.txt");
const CARBIDE_E_GPA: f64 = 600.0;
const HSS_E_GPA: f64 = 210.0;
const MAX_TOOL_LIFE_MIN: f64 = 999.0;
const MIN_TOOL_LIFE_WARN_MIN: f64 = 15.0;
const THIN_WALL_RATIO: f64 = 0.03;
const THIN_WALL_LIMIT_MM: f64 = 0.8;
const MAX_DEFLECTION_FINISH_MM: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CuttingMaterial {
    pub name: &'static str,
    pub kc11_n_mm2: f64,
    pub mc: f64,
    pub turn_rough_m_min: f64,
    pub turn_finish_m_min: f64,
    pub mill_rough_m_min: f64,
    pub mill_finish_m_min: f64,
    pub taylor_n: f64,
    pub taylor_c: f64,
    pub modulus_gpa: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CuttingPhysics {
    pub material_name: &'static str,
    pub kc_eff_n_mm2: f64,
    pub force_n: f64,
    pub power_kw: f64,
    pub taylor_life_min: f64,
    pub deflection_mm: f64,
    pub ra_um: f64,
    pub thin_wall_chatter_risk: bool,
    pub warnings: Vec<&'static str>,
}

fn plain(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
}

fn pair_mid(text: &str) -> Option<f64> {
    let (low, high) = text.split_once(' ')?;
    Some(f64::midpoint(low.parse().ok()?, high.parse().ok()?))
}

fn pair_vals(text: &str) -> Option<(f64, f64)> {
    let (low, high) = text.split_once(' ')?;
    Some((low.parse().ok()?, high.parse().ok()?))
}

fn parse_row(line: &'static str) -> Option<(&'static str, CuttingMaterial)> {
    let mut cells = line.split('|');
    let keys = cells.next()?;
    let name = cells.next()?;
    let kc11_n_mm2 = cells.next()?.parse().ok()?;
    let mc = cells.next()?.parse().ok()?;
    let turn_rough_m_min = pair_mid(cells.next()?)?;
    let turn_finish_m_min = pair_mid(cells.next()?)?;
    let mill_rough_m_min = pair_mid(cells.next()?)?;
    let mill_finish_m_min = pair_mid(cells.next()?)?;
    let (taylor_n, taylor_c) = pair_vals(cells.next()?)?;
    let modulus_gpa = cells.next()?.parse().ok()?;
    Some((
        keys,
        CuttingMaterial {
            name,
            kc11_n_mm2,
            mc,
            turn_rough_m_min,
            turn_finish_m_min,
            mill_rough_m_min,
            mill_finish_m_min,
            taylor_n,
            taylor_c,
            modulus_gpa,
        },
    ))
}

#[must_use]
pub fn is_non_machinable(material: &str) -> bool {
    let p = plain(material);
    if p.is_empty() {
        return false;
    }
    const SKIP: [&str; 12] = [
        "rubber",
        "fkm",
        "epdm",
        "nbr",
        "viton",
        "silicone",
        "neoprene",
        "elastomer",
        "gasket",
        "felt",
        "cork",
        "foam",
    ];
    SKIP.iter().any(|k| p.contains(k))
}

#[must_use]
pub fn is_wood(material: &str) -> bool {
    let p = plain(material);
    ["wood", "oak", "pine", "maple", "birch", "plywood", "mdf"].iter().any(|k| p.contains(k))
}

#[must_use]
pub fn max_ramp_deg_for(material: &str) -> f64 {
    let p = plain(material);
    if ["aluminum", "aluminium", "al6061", "al7075", "6061", "7075", "brass", "bronze", "copper", "pom", "acetal", "pvc"]
        .iter()
        .any(|k| p.contains(k))
    {
        5.0
    } else {
        3.0
    }
}

impl CuttingMaterial {
    pub fn of(material: &str) -> Result<Self, CamError> {
        if is_non_machinable(material) {
            return Err(CamError::NoCuttingData { material: material.to_owned() });
        }
        let asked = plain(material);
        let match_row = |keys: &str| {
            keys.split(' ').any(|key| {
                asked.match_indices(key).any(|(at, _)| {
                    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
                    let before = asked.get(..at).and_then(|t| t.chars().next_back());
                    let after = asked.get(at + key.len()..).and_then(|t| t.chars().next());
                    let inside = key.starts_with(|c: char| c.is_ascii_digit()) && digit(before);
                    !inside && !digit(after)
                })
            })
        };
        TABLE
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .filter_map(parse_row)
            .find(|(keys, _)| match_row(keys))
            .map(|(_, mat)| mat)
            .ok_or_else(|| CamError::NoCuttingData { material: material.to_owned() })
    }
}

#[must_use]
pub fn kienzle_specific_force_n_mm2(
    mat: &CuttingMaterial,
    chip_thickness_mm: f64,
    rake_deg: f64,
) -> f64 {
    let h = chip_thickness_mm.max(0.01);
    let rake_factor = (1.0 - 0.01 * rake_deg).clamp(0.7, 1.15);
    mat.kc11_n_mm2 * h.powf(-mat.mc) * rake_factor
}

#[must_use]
pub fn taylor_tool_life_min(vc_m_min: f64, taylor_n: f64, taylor_c: f64) -> f64 {
    if !vc_m_min.is_finite() || vc_m_min <= 0.0 || taylor_n <= 0.0 || taylor_c <= 0.0 {
        return 0.0;
    }
    let ratio = taylor_c / vc_m_min;
    if ratio <= 0.0 {
        return 0.0;
    }
    let life = ratio.powf(1.0 / taylor_n);
    if !life.is_finite() { MAX_TOOL_LIFE_MIN } else { life.clamp(0.1, MAX_TOOL_LIFE_MIN) }
}

#[must_use]
pub fn tool_deflection_mm(radial_force_n: f64, stickout_mm: f64, diameter_mm: f64, is_carbide: bool) -> f64 {
    if radial_force_n <= 0.0 || stickout_mm <= 0.0 || diameter_mm <= 0.0 {
        return 0.0;
    }
    let e_mpa = (if is_carbide { CARBIDE_E_GPA } else { HSS_E_GPA }) * 1000.0;
    let d4 = diameter_mm.powi(4);
    (64.0 * radial_force_n * stickout_mm.powi(3)) / (3.0 * PI * e_mpa * d4)
}

#[must_use]
pub fn thin_wall_ring_deflection_mm(
    radial_force_n: f64,
    outer_radius_mm: f64,
    wall_mm: f64,
    modulus_gpa: f64,
) -> f64 {
    if radial_force_n <= 0.0 || outer_radius_mm <= 0.0 || wall_mm <= 0.0 || modulus_gpa <= 0.0 {
        return 0.0;
    }
    let e_mpa = modulus_gpa * 1000.0;
    let l_eff = (2.0 * outer_radius_mm).clamp(5.0, 20.0);
    (radial_force_n * outer_radius_mm.powi(3)) / (e_mpa * l_eff * wall_mm.powi(3))
}

#[must_use]
pub fn theoretical_ra_um(feed_mm: f64, nose_radius_mm: f64) -> f64 {
    if feed_mm <= 0.0 || nose_radius_mm <= 0.0 {
        return 0.0;
    }
    feed_mm * feed_mm / (32.0 * nose_radius_mm) * 1000.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnCutSpec {
    pub speed_m_min: f64,
    pub feed_mm: f64,
    pub depth_mm: f64,
    pub lead_deg: f64,
    pub nose_mm: f64,
    pub efficiency: f64,
    pub outer_radius_mm: f64,
    pub wall_thickness_mm: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MillCutSpec {
    pub diameter_mm: f64,
    pub flutes: u16,
    pub ap_mm: f64,
    pub ae_mm: f64,
    pub speed_m_min: f64,
    pub fz_mm: f64,
    pub stickout_mm: f64,
    pub efficiency: f64,
}

#[must_use]
pub fn turning_physics(mat: &CuttingMaterial, c: TurnCutSpec) -> CuttingPhysics {
    let sin_k = c.lead_deg.to_radians().sin().max(0.2);
    let h = (c.feed_mm * sin_k).max(0.01);
    let kc = kienzle_specific_force_n_mm2(mat, h, 6.0);
    let force_n = kc * c.depth_mm * c.feed_mm;
    let eff = c.efficiency.clamp(0.1, 1.0);
    let power_kw = force_n * c.speed_m_min / (60_000.0 * eff);
    let taylor_life_min = taylor_tool_life_min(c.speed_m_min, mat.taylor_n, mat.taylor_c);
    let ra_um = theoretical_ra_um(c.feed_mm, c.nose_mm);
    let radial_n = 0.4 * force_n;
    let mut warnings = Vec::new();
    let mut thin_wall_chatter_risk = false;
    let deflection_mm = match c.wall_thickness_mm {
        Some(wall) if wall > 0.0 && c.outer_radius_mm > 0.0 => {
            if wall < THIN_WALL_LIMIT_MM || wall / (2.0 * c.outer_radius_mm) < THIN_WALL_RATIO {
                thin_wall_chatter_risk = true;
                warnings.push("thin wall chatter risk: use expanding mandrel or soft jaws");
            }
            thin_wall_ring_deflection_mm(radial_n, c.outer_radius_mm, wall, mat.modulus_gpa)
        }
        _ => tool_deflection_mm(radial_n, 25.0, 20.0, true),
    };
    if taylor_life_min < MIN_TOOL_LIFE_WARN_MIN {
        warnings.push("low Taylor tool life (<15 min): reduce Vc");
    }
    if deflection_mm > MAX_DEFLECTION_FINISH_MM {
        warnings.push("deflection > 0.02 mm: reduce ap or add support");
    }
    CuttingPhysics {
        material_name: mat.name,
        kc_eff_n_mm2: kc,
        force_n,
        power_kw,
        taylor_life_min,
        deflection_mm,
        ra_um,
        thin_wall_chatter_risk,
        warnings,
    }
}

#[must_use]
pub fn milling_physics(mat: &CuttingMaterial, c: MillCutSpec) -> CuttingPhysics {
    let d = c.diameter_mm.max(0.1);
    let ratio = (c.ae_mm / d).clamp(0.02, 1.0);
    let h_m = if ratio < 0.3 { c.fz_mm * ratio.sqrt() } else { c.fz_mm * ratio };
    let kc = kienzle_specific_force_n_mm2(mat, h_m, 8.0);
    let rpm = (c.speed_m_min * 1000.0) / (PI * d);
    let feed_mm_min = rpm * f64::from(c.flutes.max(1)) * c.fz_mm;
    let mrr_cm3_min = (c.ap_mm * c.ae_mm * feed_mm_min) / 1000.0;
    let eff = c.efficiency.clamp(0.1, 1.0);
    let power_kw = (mrr_cm3_min * kc) / (60_000.0 * eff);
    let force_n = kc * c.ap_mm * h_m * (f64::from(c.flutes.max(1)) * ratio).max(1.0);
    let mill_c = mat.taylor_c * 0.8;
    let taylor_life_min = taylor_tool_life_min(c.speed_m_min, mat.taylor_n, mill_c);
    let deflection_mm = tool_deflection_mm(0.45 * force_n, c.stickout_mm, 0.8 * d, true);
    let ra_um = theoretical_ra_um(c.fz_mm, 0.5 * d.min(1.6));
    let mut warnings = Vec::new();
    let thin_wall_chatter_risk = c.stickout_mm / d > 4.0;
    if thin_wall_chatter_risk {
        warnings.push("tool stickout L/D > 4: chatter risk");
    }
    if taylor_life_min < MIN_TOOL_LIFE_WARN_MIN {
        warnings.push("low Taylor tool life (<15 min): reduce Vc");
    }
    if deflection_mm > MAX_DEFLECTION_FINISH_MM {
        warnings.push("tool deflection > 0.02 mm: reduce ae/ap or stickout");
    }
    CuttingPhysics {
        material_name: mat.name,
        kc_eff_n_mm2: kc,
        force_n,
        power_kw,
        taylor_life_min,
        deflection_mm,
        ra_um,
        thin_wall_chatter_risk,
        warnings,
    }
}

#[must_use]
pub fn drilling_physics(
    mat: &CuttingMaterial,
    diameter_mm: f64,
    speed_m_min: f64,
    feed_mm_rev: f64,
    efficiency: f64,
) -> CuttingPhysics {
    let d = diameter_mm.max(0.1);
    let h = 0.5 * feed_mm_rev * 59.0_f64.to_radians().sin();
    let kc = kienzle_specific_force_n_mm2(mat, h, 4.0);
    let torque_nm = (kc * feed_mm_rev * d * d) / 8000.0;
    let rpm = (speed_m_min * 1000.0) / (PI * d);
    let eff = efficiency.clamp(0.1, 1.0);
    let power_kw = (2.0 * PI * rpm * torque_nm) / (60_000.0 * eff);
    let force_n = kc * 0.5 * d * feed_mm_rev;
    let taylor_life_min = taylor_tool_life_min(speed_m_min, mat.taylor_n, mat.taylor_c * 0.75);
    let deflection_mm = tool_deflection_mm(0.15 * force_n, 4.0 * d, 0.7 * d, false);
    let ra_um = theoretical_ra_um(feed_mm_rev, 0.2);
    let mut warnings = Vec::new();
    if taylor_life_min < MIN_TOOL_LIFE_WARN_MIN {
        warnings.push("low Taylor drill life (<15 min): reduce Vc");
    }
    CuttingPhysics {
        material_name: mat.name,
        kc_eff_n_mm2: kc,
        force_n,
        power_kw,
        taylor_life_min,
        deflection_mm,
        ra_um,
        thin_wall_chatter_risk: false,
        warnings,
    }
}

impl CuttingPhysics {
    #[must_use]
    pub fn header_line(&self) -> String {
        format!(
            "PHYSICS: {} KC={:.0}N/MM2 FC={:.0}N PC={:.2}KW T={:.1}MIN DEF={:.4}MM RA={:.2}UM",
            self.material_name.to_ascii_uppercase(),
            self.kc_eff_n_mm2,
            self.force_n,
            self.power_kw,
            self.taylor_life_min,
            self.deflection_mm,
            self.ra_um
        )
    }
}
