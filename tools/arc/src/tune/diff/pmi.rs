mod extract;
mod format;

use std::collections::BTreeMap;

use arc_mesh::{PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind};
use serde::{Deserialize, Serialize};

pub use extract::extract_pmi;
pub use format::{diff_pmi_paths, load_pmi_path, render_pmi_json, render_pmi_text};

const EPS: f64 = 1e-9;
const AXIS_EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PmiChangeKind {
    Added,
    Removed,
    Tightened,
    Loosened,
    DatumShifted,
    FinishChanged,
}

impl PmiChangeKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Tightened => "tightened",
            Self::Loosened => "loosened",
            Self::DatumShifted => "datum_shifted",
            Self::FinishChanged => "finish_changed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmiChange {
    pub kind: PmiChangeKind,
    pub category: String,
    pub feature_path: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_value: Option<String>,
    pub breaking: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmiDiffReport {
    pub changes: Vec<PmiChange>,
    pub breaking: bool,
    pub added: usize,
    pub removed: usize,
    pub tightened: usize,
    pub loosened: usize,
    pub datum_shifted: usize,
    pub finish_changed: usize,
}

impl PmiDiffReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    fn push(&mut self, change: PmiChange) {
        if change.breaking {
            self.breaking = true;
        }
        match change.kind {
            PmiChangeKind::Added => self.added += 1,
            PmiChangeKind::Removed => self.removed += 1,
            PmiChangeKind::Tightened => self.tightened += 1,
            PmiChangeKind::Loosened => self.loosened += 1,
            PmiChangeKind::DatumShifted => self.datum_shifted += 1,
            PmiChangeKind::FinishChanged => self.finish_changed += 1,
        }
        self.changes.push(change);
    }
}

fn axis_differs(a: Option<[f64; 3]>, b: Option<[f64; 3]>) -> bool {
    match (a, b) {
        (Some(u), Some(v)) => {
            (u[0] - v[0]).abs() > AXIS_EPS
                || (u[1] - v[1]).abs() > AXIS_EPS
                || (u[2] - v[2]).abs() > AXIS_EPS
        }
        (None, None) => false,
        _ => true,
    }
}

fn diff_datums(old: &[PmiDatum], new: &[PmiDatum], report: &mut PmiDiffReport) {
    let old_map: BTreeMap<&str, &PmiDatum> = old.iter().map(|d| (d.label.as_str(), d)).collect();
    let new_map: BTreeMap<&str, &PmiDatum> = new.iter().map(|d| (d.label.as_str(), d)).collect();

    for (label, od) in &old_map {
        match new_map.get(label) {
            None => report.push(PmiChange {
                kind: PmiChangeKind::Removed,
                category: "datum".to_owned(),
                feature_path: od.feature_path.clone(),
                detail: format!("datum {label} removed"),
                old_value: Some(od.feature_path.clone()),
                new_value: None,
                breaking: true,
            }),
            Some(nd) if od.feature_path != nd.feature_path || axis_differs(od.axis, nd.axis) => {
                report.push(PmiChange {
                    kind: PmiChangeKind::DatumShifted,
                    category: "datum".to_owned(),
                    feature_path: nd.feature_path.clone(),
                    detail: format!(
                        "datum {label} shifted from {} to {}",
                        od.feature_path, nd.feature_path
                    ),
                    old_value: Some(format!("{} {:?}", od.feature_path, od.axis)),
                    new_value: Some(format!("{} {:?}", nd.feature_path, nd.axis)),
                    breaking: true,
                });
            }
            Some(_) => {}
        }
    }
    for (label, nd) in &new_map {
        if !old_map.contains_key(label) {
            report.push(PmiChange {
                kind: PmiChangeKind::Added,
                category: "datum".to_owned(),
                feature_path: nd.feature_path.clone(),
                detail: format!("datum {label} added on {}", nd.feature_path),
                old_value: None,
                new_value: Some(nd.feature_path.clone()),
                breaking: false,
            });
        }
    }
}

fn diff_tolerances(old: &[PmiTolerance], new: &[PmiTolerance], report: &mut PmiDiffReport) {
    let old_map: BTreeMap<(&str, PmiToleranceKind), &PmiTolerance> = old
        .iter()
        .map(|t| ((t.feature_path.as_str(), t.kind), t))
        .collect();
    let new_map: BTreeMap<(&str, PmiToleranceKind), &PmiTolerance> = new
        .iter()
        .map(|t| ((t.feature_path.as_str(), t.kind), t))
        .collect();

    for (&(feat, kind), ot) in &old_map {
        match new_map.get(&(feat, kind)) {
            None => report.push(PmiChange {
                kind: PmiChangeKind::Removed,
                category: "tolerance".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!("{} tolerance removed", kind.as_str()),
                old_value: Some(format!("{:.4} mm", ot.value_mm)),
                new_value: None,
                breaking: false,
            }),
            Some(nt) => {
                if nt.value_mm < ot.value_mm - EPS {
                    report.push(PmiChange {
                        kind: PmiChangeKind::Tightened,
                        category: "tolerance".to_owned(),
                        feature_path: feat.to_owned(),
                        detail: format!(
                            "{} tightened from {:.4} to {:.4} mm",
                            kind.as_str(),
                            ot.value_mm,
                            nt.value_mm
                        ),
                        old_value: Some(format!("{:.4} mm", ot.value_mm)),
                        new_value: Some(format!("{:.4} mm", nt.value_mm)),
                        breaking: true,
                    });
                } else if nt.value_mm > ot.value_mm + EPS {
                    report.push(PmiChange {
                        kind: PmiChangeKind::Loosened,
                        category: "tolerance".to_owned(),
                        feature_path: feat.to_owned(),
                        detail: format!(
                            "{} loosened from {:.4} to {:.4} mm",
                            kind.as_str(),
                            ot.value_mm,
                            nt.value_mm
                        ),
                        old_value: Some(format!("{:.4} mm", ot.value_mm)),
                        new_value: Some(format!("{:.4} mm", nt.value_mm)),
                        breaking: false,
                    });
                }
                if ot.datum_refs != nt.datum_refs {
                    report.push(PmiChange {
                        kind: PmiChangeKind::DatumShifted,
                        category: "tolerance".to_owned(),
                        feature_path: feat.to_owned(),
                        detail: format!(
                            "{} datum refs changed from [{}] to [{}]",
                            kind.as_str(),
                            ot.datum_refs.join("|"),
                            nt.datum_refs.join("|")
                        ),
                        old_value: Some(ot.datum_refs.join("|")),
                        new_value: Some(nt.datum_refs.join("|")),
                        breaking: true,
                    });
                }
                if ot.modifier != nt.modifier {
                    let tightened = ot.modifier.is_some() && nt.modifier.is_none();
                    report.push(PmiChange {
                        kind: if tightened {
                            PmiChangeKind::Tightened
                        } else {
                            PmiChangeKind::Loosened
                        },
                        category: "tolerance".to_owned(),
                        feature_path: feat.to_owned(),
                        detail: format!(
                            "{} modifier changed from {:?} to {:?}",
                            kind.as_str(),
                            ot.modifier,
                            nt.modifier
                        ),
                        old_value: ot.modifier.clone(),
                        new_value: nt.modifier.clone(),
                        breaking: tightened,
                    });
                }
            }
        }
    }
    for (&(feat, kind), nt) in &new_map {
        if !old_map.contains_key(&(feat, kind)) {
            report.push(PmiChange {
                kind: PmiChangeKind::Added,
                category: "tolerance".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!("{} {:.4} mm added", kind.as_str(), nt.value_mm),
                old_value: None,
                new_value: Some(format!("{:.4} mm", nt.value_mm)),
                breaking: true,
            });
        }
    }
}

fn diff_fits(old: &[PmiFit], new: &[PmiFit], report: &mut PmiDiffReport) {
    let old_map: BTreeMap<&str, &PmiFit> =
        old.iter().map(|f| (f.feature_path.as_str(), f)).collect();
    let new_map: BTreeMap<&str, &PmiFit> =
        new.iter().map(|f| (f.feature_path.as_str(), f)).collect();

    for (&feat, of) in &old_map {
        match new_map.get(feat) {
            None => report.push(PmiChange {
                kind: PmiChangeKind::Removed,
                category: "fit".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!("fit {} removed", of.fit_code),
                old_value: Some(format!(
                    "{} ({:.4}..{:.4} mm)",
                    of.fit_code, of.lower_mm, of.upper_mm
                )),
                new_value: None,
                breaking: false,
            }),
            Some(nf) => {
                let same = of.fit_code == nf.fit_code
                    && (of.nominal_mm - nf.nominal_mm).abs() <= EPS
                    && (of.lower_mm - nf.lower_mm).abs() <= EPS
                    && (of.upper_mm - nf.upper_mm).abs() <= EPS;
                if !same {
                    let old_band = (of.upper_mm - of.lower_mm).abs();
                    let new_band = (nf.upper_mm - nf.lower_mm).abs();
                    let loosened =
                        new_band > old_band + EPS && (of.nominal_mm - nf.nominal_mm).abs() <= EPS;
                    let kind = if loosened {
                        PmiChangeKind::Loosened
                    } else {
                        PmiChangeKind::Tightened
                    };
                    report.push(PmiChange {
                        kind,
                        category: "fit".to_owned(),
                        feature_path: feat.to_owned(),
                        detail: format!(
                            "fit changed from {} ({:.4}..{:.4} mm) to {} ({:.4}..{:.4} mm)",
                            of.fit_code,
                            of.lower_mm,
                            of.upper_mm,
                            nf.fit_code,
                            nf.lower_mm,
                            nf.upper_mm
                        ),
                        old_value: Some(format!(
                            "{} ({:.4}..{:.4})",
                            of.fit_code, of.lower_mm, of.upper_mm
                        )),
                        new_value: Some(format!(
                            "{} ({:.4}..{:.4})",
                            nf.fit_code, nf.lower_mm, nf.upper_mm
                        )),
                        breaking: !loosened,
                    });
                }
            }
        }
    }
    for (&feat, nf) in &new_map {
        if !old_map.contains_key(feat) {
            report.push(PmiChange {
                kind: PmiChangeKind::Added,
                category: "fit".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!(
                    "fit {} added ({:.4}..{:.4} mm)",
                    nf.fit_code, nf.lower_mm, nf.upper_mm
                ),
                old_value: None,
                new_value: Some(nf.fit_code.clone()),
                breaking: true,
            });
        }
    }
}

fn diff_finishes(old: &[PmiFinish], new: &[PmiFinish], report: &mut PmiDiffReport) {
    let old_map: BTreeMap<&str, &PmiFinish> =
        old.iter().map(|f| (f.feature_path.as_str(), f)).collect();
    let new_map: BTreeMap<&str, &PmiFinish> =
        new.iter().map(|f| (f.feature_path.as_str(), f)).collect();

    for (&feat, of) in &old_map {
        match new_map.get(feat) {
            None => report.push(PmiChange {
                kind: PmiChangeKind::Removed,
                category: "finish".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!("surface finish Ra {:.2} um removed", of.ra_um),
                old_value: Some(format!("Ra {:.2} um", of.ra_um)),
                new_value: None,
                breaking: false,
            }),
            Some(nf) if (of.ra_um - nf.ra_um).abs() > EPS => {
                let tighter = nf.ra_um < of.ra_um - EPS;
                report.push(PmiChange {
                    kind: PmiChangeKind::FinishChanged,
                    category: "finish".to_owned(),
                    feature_path: feat.to_owned(),
                    detail: format!(
                        "surface finish changed from Ra {:.2} to Ra {:.2} um",
                        of.ra_um, nf.ra_um
                    ),
                    old_value: Some(format!("Ra {:.2} um", of.ra_um)),
                    new_value: Some(format!("Ra {:.2} um", nf.ra_um)),
                    breaking: tighter,
                });
            }
            Some(_) => {}
        }
    }
    for (&feat, nf) in &new_map {
        if !old_map.contains_key(feat) {
            report.push(PmiChange {
                kind: PmiChangeKind::Added,
                category: "finish".to_owned(),
                feature_path: feat.to_owned(),
                detail: format!("surface finish Ra {:.2} um added", nf.ra_um),
                old_value: None,
                new_value: Some(format!("Ra {:.2} um", nf.ra_um)),
                breaking: false,
            });
        }
    }
}

#[must_use]
pub fn diff_pmi(old: &PmiModel, new: &PmiModel) -> PmiDiffReport {
    let mut report = PmiDiffReport::default();
    diff_datums(&old.datums, &new.datums, &mut report);
    diff_tolerances(&old.tolerances, &new.tolerances, &mut report);
    diff_fits(&old.fits, &new.fits, &mut report);
    diff_finishes(&old.finishes, &new.finishes, &mut report);
    report
}

#[cfg(test)]
#[path = "pmi.test.rs"]
mod tests;
