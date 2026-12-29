use std::collections::BTreeMap;

use crate::mcad::bom::model::BomLine;
use crate::mcad::pmi::bundle::{PmiBundle, PmiTolerance};

const TOL_EPS: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiffSeverity {
    Info,
    Additive,
    Breaking,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PmiChange {
    pub key: String,
    pub severity: DiffSeverity,
    pub before: Option<String>,
    pub after: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PmiDiffReport {
    pub changes: Vec<PmiChange>,
    pub breaking_count: usize,
    pub additive_count: usize,
    pub identical: bool,
}

fn build_report(changes: Vec<PmiChange>) -> PmiDiffReport {
    let mut breaking_count = 0_usize;
    let mut additive_count = 0_usize;
    for ch in &changes {
        match ch.severity {
            DiffSeverity::Breaking => breaking_count += 1,
            DiffSeverity::Additive => additive_count += 1,
            DiffSeverity::Info => {}
        }
    }
    let identical = changes.is_empty();
    PmiDiffReport { changes, breaking_count, additive_count, identical }
}

fn normalize_interval(pair: (f64, f64)) -> (f64, f64) {
    if pair.0 <= pair.1 {
        pair
    } else {
        (pair.1, pair.0)
    }
}

fn fmt_interval(pair: (f64, f64)) -> String {
    let (lo, hi) = normalize_interval(pair);
    format!("[{lo:.6}, {hi:.6}]")
}

fn floats_differ(a: f64, b: f64) -> bool {
    !a.is_finite() || !b.is_finite() || (a - b).abs() > TOL_EPS
}

fn classify_interval_change(before: (f64, f64), after: (f64, f64)) -> Option<(DiffSeverity, &'static str)> {
    if !before.0.is_finite() || !before.1.is_finite() || !after.0.is_finite() || !after.1.is_finite() {
        return Some((DiffSeverity::Breaking, "non-finite tolerance bound"));
    }
    let (b_lo, b_hi) = normalize_interval(before);
    let (a_lo, a_hi) = normalize_interval(after);
    if (b_lo - a_lo).abs() <= TOL_EPS && (b_hi - a_hi).abs() <= TOL_EPS {
        return None;
    }
    let b_span = b_hi - b_lo;
    let a_span = a_hi - a_lo;
    let within_old = a_lo >= b_lo - TOL_EPS && a_hi <= b_hi + TOL_EPS;
    if within_old && a_span + TOL_EPS < b_span {
        return Some((DiffSeverity::Breaking, "tolerance tightened"));
    }
    if a_lo > b_lo + TOL_EPS || a_hi < b_hi - TOL_EPS {
        return Some((DiffSeverity::Breaking, "tolerance shifted"));
    }
    Some((DiffSeverity::Info, "tolerance loosened"))
}

#[must_use]
pub fn diff_tolerance_maps(
    before: &BTreeMap<String, (f64, f64)>,
    after: &BTreeMap<String, (f64, f64)>,
) -> PmiDiffReport {
    let mut changes = Vec::new();
    for (key, &b_val) in before {
        match after.get(key) {
            None => changes.push(PmiChange {
                key: key.clone(),
                severity: DiffSeverity::Breaking,
                before: Some(fmt_interval(b_val)),
                after: None,
                reason: "tolerance removed".to_owned(),
            }),
            Some(&a_val) => {
                if let Some((severity, reason)) = classify_interval_change(b_val, a_val) {
                    changes.push(PmiChange {
                        key: key.clone(),
                        severity,
                        before: Some(fmt_interval(b_val)),
                        after: Some(fmt_interval(a_val)),
                        reason: reason.to_owned(),
                    });
                }
            }
        }
    }
    for (key, &a_val) in after {
        if !before.contains_key(key) {
            changes.push(PmiChange {
                key: key.clone(),
                severity: DiffSeverity::Additive,
                before: None,
                after: Some(fmt_interval(a_val)),
                reason: "tolerance added".to_owned(),
            });
        }
    }
    build_report(changes)
}

fn fmt_bom_summary(line: &BomLine) -> String {
    let spec = line.spec_ref.as_deref().unwrap_or("-");
    format!(
        "rev={} qty={} mat={} spec={spec} mass={:.6}",
        line.revision, line.quantity, line.material_name, line.unit_mass_kg
    )
}

#[must_use]
pub fn diff_bom_entries(before: &[BomLine], after: &[BomLine]) -> PmiDiffReport {
    let mut b_map: BTreeMap<&str, &BomLine> = BTreeMap::new();
    let mut a_map: BTreeMap<&str, &BomLine> = BTreeMap::new();
    for line in before {
        let _ = b_map.insert(line.part_number.as_str(), line);
    }
    for line in after {
        let _ = a_map.insert(line.part_number.as_str(), line);
    }

    let mut changes = Vec::new();
    for (&part_no, &b_line) in &b_map {
        match a_map.get(part_no) {
            None => changes.push(PmiChange {
                key: part_no.to_owned(),
                severity: DiffSeverity::Breaking,
                before: Some(fmt_bom_summary(b_line)),
                after: None,
                reason: "part removed".to_owned(),
            }),
            Some(&a_line) => {
                if b_line.material_name != a_line.material_name
                    || b_line.spec_ref != a_line.spec_ref
                {
                    changes.push(PmiChange {
                        key: format!("{part_no}.material"),
                        severity: DiffSeverity::Breaking,
                        before: Some(format!(
                            "{} ({})",
                            b_line.material_name,
                            b_line.spec_ref.as_deref().unwrap_or("-")
                        )),
                        after: Some(format!(
                            "{} ({})",
                            a_line.material_name,
                            a_line.spec_ref.as_deref().unwrap_or("-")
                        )),
                        reason: "material specification changed".to_owned(),
                    });
                }
                if b_line.quantity != a_line.quantity {
                    changes.push(PmiChange {
                        key: format!("{part_no}.quantity"),
                        severity: DiffSeverity::Breaking,
                        before: Some(b_line.quantity.to_string()),
                        after: Some(a_line.quantity.to_string()),
                        reason: "quantity changed".to_owned(),
                    });
                }
                if b_line.revision != a_line.revision {
                    changes.push(PmiChange {
                        key: format!("{part_no}.revision"),
                        severity: DiffSeverity::Info,
                        before: Some(b_line.revision.clone()),
                        after: Some(a_line.revision.clone()),
                        reason: "revision changed".to_owned(),
                    });
                }
                if floats_differ(b_line.unit_mass_kg, a_line.unit_mass_kg) {
                    changes.push(PmiChange {
                        key: format!("{part_no}.unit_mass_kg"),
                        severity: DiffSeverity::Info,
                        before: Some(format!("{:.6}", b_line.unit_mass_kg)),
                        after: Some(format!("{:.6}", a_line.unit_mass_kg)),
                        reason: "unit mass changed".to_owned(),
                    });
                }
                if b_line.name != a_line.name {
                    changes.push(PmiChange {
                        key: format!("{part_no}.name"),
                        severity: DiffSeverity::Info,
                        before: Some(b_line.name.clone()),
                        after: Some(a_line.name.clone()),
                        reason: "part name changed".to_owned(),
                    });
                }
            }
        }
    }
    for (&part_no, &a_line) in &a_map {
        if !b_map.contains_key(part_no) {
            changes.push(PmiChange {
                key: part_no.to_owned(),
                severity: DiffSeverity::Additive,
                before: None,
                after: Some(fmt_bom_summary(a_line)),
                reason: "part added".to_owned(),
            });
        }
    }
    build_report(changes)
}

fn tolerance_interval_mm(tol: &PmiTolerance) -> (f64, f64) {
    match tol {
        PmiTolerance::Symmetric(half) => (-*half, *half),
        PmiTolerance::Asymmetric { upper_mm, lower_mm } => (*lower_mm, *upper_mm),
        PmiTolerance::IsoFit { upper_um, lower_um, .. } => (*lower_um * 0.001, *upper_um * 0.001),
    }
}

fn push_chg(
    out: &mut Vec<PmiChange>,
    key: String,
    severity: DiffSeverity,
    before: Option<String>,
    after: Option<String>,
    reason: &str,
) {
    out.push(PmiChange { key, severity, before, after, reason: reason.to_owned() });
}

fn push_finish_diff(
    out: &mut Vec<PmiChange>,
    before: &[crate::mcad::pmi::bundle::PmiSurfaceFinish],
    after: &[crate::mcad::pmi::bundle::PmiSurfaceFinish],
) {
    let b_fin: BTreeMap<String, _> = before.iter().map(|f| (f.topo_id.to_hex(), f)).collect();
    let a_fin: BTreeMap<String, _> = after.iter().map(|f| (f.topo_id.to_hex(), f)).collect();
    for (hex, &bf) in &b_fin {
        match a_fin.get(hex) {
            None => push_chg(out, format!("finish:{hex}"), DiffSeverity::Breaking, Some(format!("Ra={:.6}", bf.ra_um)), None, "surface finish removed"),
            Some(&af) => {
                if floats_differ(bf.ra_um, af.ra_um) {
                    let (sev, msg) = if !af.ra_um.is_finite() || !bf.ra_um.is_finite() || af.ra_um < bf.ra_um { (DiffSeverity::Breaking, "surface finish Ra tightened") } else { (DiffSeverity::Info, "surface finish Ra loosened") };
                    push_chg(out, format!("finish:{hex}.ra_um"), sev, Some(format!("{:.6}", bf.ra_um)), Some(format!("{:.6}", af.ra_um)), msg);
                }
                match (bf.rz_um, af.rz_um) {
                    (None, Some(ar)) => push_chg(out, format!("finish:{hex}.rz_um"), DiffSeverity::Breaking, None, Some(format!("{ar:.6}")), "surface finish Rz added"),
                    (Some(br), None) => push_chg(out, format!("finish:{hex}.rz_um"), DiffSeverity::Info, Some(format!("{br:.6}")), None, "surface finish Rz removed"),
                    (Some(br), Some(ar)) if floats_differ(br, ar) => {
                        let (sev, msg) = if !ar.is_finite() || !br.is_finite() || ar < br { (DiffSeverity::Breaking, "surface finish Rz tightened") } else { (DiffSeverity::Info, "surface finish Rz loosened") };
                        push_chg(out, format!("finish:{hex}.rz_um"), sev, Some(format!("{br:.6}")), Some(format!("{ar:.6}")), msg);
                    }
                    _ => {}
                }
            }
        }
    }
    for (hex, &af) in &a_fin {
        if !b_fin.contains_key(hex) {
            push_chg(out, format!("finish:{hex}"), DiffSeverity::Additive, None, Some(format!("Ra={:.6}", af.ra_um)), "surface finish added");
        }
    }
}

#[must_use]
pub fn diff_pmi_bundles(before: &PmiBundle, after: &PmiBundle) -> PmiDiffReport {
    let mut changes = Vec::new();
    let b_datums: BTreeMap<&str, _> = before.datums.iter().map(|d| (d.label.as_str(), d.topo_id)).collect();
    let a_datums: BTreeMap<&str, _> = after.datums.iter().map(|d| (d.label.as_str(), d.topo_id)).collect();
    for (&label, &b_topo) in &b_datums {
        match a_datums.get(label) {
            None => push_chg(&mut changes, format!("datum:{label}"), DiffSeverity::Breaking, Some(b_topo.to_hex()), None, "datum removed"),
            Some(&a_topo) if a_topo != b_topo => push_chg(&mut changes, format!("datum:{label}"), DiffSeverity::Breaking, Some(b_topo.to_hex()), Some(a_topo.to_hex()), "datum target changed"),
            Some(_) => {}
        }
    }
    for (&label, &a_topo) in &a_datums {
        if !b_datums.contains_key(label) {
            push_chg(&mut changes, format!("datum:{label}"), DiffSeverity::Additive, None, Some(a_topo.to_hex()), "datum added");
        }
    }

    let b_dims: BTreeMap<&str, _> = before.dimensions.iter().map(|d| (d.id.as_str(), d)).collect();
    let a_dims: BTreeMap<&str, _> = after.dimensions.iter().map(|d| (d.id.as_str(), d)).collect();
    for (&id, &bd) in &b_dims {
        match a_dims.get(id) {
            None => push_chg(&mut changes, format!("dim:{id}"), DiffSeverity::Breaking, Some(format!("{:.6}", bd.nominal_mm)), None, "dimension removed"),
            Some(&ad) => {
                if floats_differ(bd.nominal_mm, ad.nominal_mm) {
                    push_chg(&mut changes, format!("dim:{id}.nominal"), DiffSeverity::Breaking, Some(format!("{:.6}", bd.nominal_mm)), Some(format!("{:.6}", ad.nominal_mm)), "nominal dimension changed");
                }
                let (bi, ai) = (tolerance_interval_mm(&bd.tolerance), tolerance_interval_mm(&ad.tolerance));
                if let Some((sev, msg)) = classify_interval_change(bi, ai) {
                    push_chg(&mut changes, format!("dim:{id}.tolerance"), sev, Some(fmt_interval(bi)), Some(fmt_interval(ai)), msg);
                }
                if bd.topo_id != ad.topo_id {
                    push_chg(&mut changes, format!("dim:{id}.topo"), DiffSeverity::Breaking, Some(bd.topo_id.to_hex()), Some(ad.topo_id.to_hex()), "dimension target changed");
                }
                if bd.norm_ref != ad.norm_ref {
                    push_chg(&mut changes, format!("dim:{id}.norm_ref"), DiffSeverity::Info, bd.norm_ref.clone(), ad.norm_ref.clone(), "norm reference changed");
                }
            }
        }
    }
    for (&id, &ad) in &a_dims {
        if !b_dims.contains_key(id) {
            push_chg(&mut changes, format!("dim:{id}"), DiffSeverity::Additive, None, Some(format!("{:.6}", ad.nominal_mm)), "dimension added");
        }
    }

    let b_gdts: BTreeMap<&str, _> = before.gdts.iter().map(|g| (g.id.as_str(), g)).collect();
    let a_gdts: BTreeMap<&str, _> = after.gdts.iter().map(|g| (g.id.as_str(), g)).collect();
    for (&id, &bg) in &b_gdts {
        match a_gdts.get(id) {
            None => push_chg(&mut changes, format!("gdt:{id}"), DiffSeverity::Breaking, Some(bg.kind.step_entity_name().to_owned()), None, "GD&T frame removed"),
            Some(&ag) => {
                if bg.kind != ag.kind || bg.modifier != ag.modifier || bg.datums != ag.datums {
                    let b_s = format!("{}:{}:{}", bg.kind.step_entity_name(), bg.modifier.as_step_token(), bg.datums.join("-"));
                    let a_s = format!("{}:{}:{}", ag.kind.step_entity_name(), ag.modifier.as_step_token(), ag.datums.join("-"));
                    push_chg(&mut changes, format!("gdt:{id}.spec"), DiffSeverity::Breaking, Some(b_s), Some(a_s), "GD&T specification changed");
                }
                if floats_differ(bg.tolerance_mm, ag.tolerance_mm) {
                    let (sev, msg) = if !ag.tolerance_mm.is_finite() || !bg.tolerance_mm.is_finite() || ag.tolerance_mm < bg.tolerance_mm { (DiffSeverity::Breaking, "GD&T tolerance tightened") } else { (DiffSeverity::Info, "GD&T tolerance loosened") };
                    push_chg(&mut changes, format!("gdt:{id}.tolerance"), sev, Some(format!("{:.6}", bg.tolerance_mm)), Some(format!("{:.6}", ag.tolerance_mm)), msg);
                }
                if bg.topo_id != ag.topo_id {
                    push_chg(&mut changes, format!("gdt:{id}.topo"), DiffSeverity::Breaking, Some(bg.topo_id.to_hex()), Some(ag.topo_id.to_hex()), "GD&T target changed");
                }
            }
        }
    }
    for (&id, &ag) in &a_gdts {
        if !b_gdts.contains_key(id) {
            push_chg(&mut changes, format!("gdt:{id}"), DiffSeverity::Additive, None, Some(ag.kind.step_entity_name().to_owned()), "GD&T frame added");
        }
    }

    push_finish_diff(&mut changes, &before.finishes, &after.finishes);
    build_report(changes)
}
