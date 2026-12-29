use std::collections::BTreeMap;

use crate::mcad::lift_verify::AmbiguityQuestion;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactKind {
    PartDimension,
    BearingFit,
    BoltFastener,
    LinkLength,
    AngleLimit,
    RodSpacing,
    SurfaceFinish,
    GdtTolerance,
    MountingPattern,
    MaterialSpec,
    SymmetryRepeat,
}

impl FactKind {
    const fn requires_exact_spec(self) -> bool {
        matches!(
            self,
            Self::BearingFit
                | Self::BoltFastener
                | Self::GdtTolerance
                | Self::SurfaceFinish
                | Self::MaterialSpec
        )
    }

    const fn label(self) -> &'static str {
        match self {
            Self::PartDimension => "part dimension",
            Self::BearingFit => "bearing fit",
            Self::BoltFastener => "fastener",
            Self::LinkLength => "link length",
            Self::AngleLimit => "angle limit",
            Self::RodSpacing => "rod spacing",
            Self::SurfaceFinish => "surface finish",
            Self::GdtTolerance => "GD&T tolerance",
            Self::MountingPattern => "mounting pattern",
            Self::MaterialSpec => "material spec",
            Self::SymmetryRepeat => "symmetry/repeat",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroundTruthFact {
    pub id: String,
    pub owner: String,
    pub kind: FactKind,
    pub expected_value: String,
    pub numeric_val: Option<f64>,
    pub tolerance: f64,
    pub critical_for_assembly: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetObservation {
    pub sheet_id: String,
    pub view_name: String,
    pub scale_ratio: f64,
    pub feature_size_mm: f64,
    pub observed_fact_id: String,
    pub observed_value: String,
    pub observed_numeric: Option<f64>,
    pub readable_text_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RebuildGapKind {
    MissingFromAllSheets,
    UnreadableScale { paper_mm: f64, min_required_mm: f64 },
    ValueDisagreement { expected: String, observed: String },
    AmbiguousProjection { question: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RebuildGap {
    pub fact_id: String,
    pub owner: String,
    pub kind: RebuildGapKind,
    pub remediation: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RebuildabilityReport {
    pub total_facts: usize,
    pub rebuilt_correctly: usize,
    pub rebuildability_pct: f64,
    pub assembly_buildable: bool,
    pub gaps: Vec<RebuildGap>,
    pub blind_reconstructed_map: BTreeMap<String, String>,
}

fn fnum(n: usize) -> f64 {
    match u32::try_from(n) {
        Ok(v) => f64::from(v),
        Err(_) => f64::from(u32::MAX),
    }
}

fn normalize_text(raw: &str) -> String {
    raw.split_ascii_whitespace().collect::<Vec<&str>>().join(" ")
}

fn paper_size_mm(obs: &SheetObservation) -> f64 {
    if !obs.feature_size_mm.is_finite() || !obs.scale_ratio.is_finite() {
        return 0.0;
    }
    if obs.feature_size_mm < 0.0 || obs.scale_ratio <= 0.0 {
        return 0.0;
    }
    let prod = obs.feature_size_mm * obs.scale_ratio;
    if prod.is_finite() { prod } else { 0.0 }
}

fn is_feature_readable(obs: &SheetObservation, min_readable_feature_mm: f64) -> bool {
    obs.scale_ratio.is_finite()
        && obs.scale_ratio > 0.0
        && obs.feature_size_mm.is_finite()
        && obs.feature_size_mm >= 0.0
        && paper_size_mm(obs) >= min_readable_feature_mm
}

fn is_text_readable(obs: &SheetObservation, min_text_mm: f64) -> bool {
    obs.readable_text_mm.is_finite() && obs.readable_text_mm >= min_text_mm
}

fn is_readable(obs: &SheetObservation, min_readable_feature_mm: f64, min_text_mm: f64) -> bool {
    is_feature_readable(obs, min_readable_feature_mm) && is_text_readable(obs, min_text_mm)
}

fn numeric_matches(expected: f64, observed: f64, tolerance: f64) -> bool {
    expected.is_finite()
        && observed.is_finite()
        && tolerance.is_finite()
        && tolerance >= 0.0
        && (observed - expected).abs() <= tolerance
}

fn observation_matches(fact: &GroundTruthFact, obs: &SheetObservation) -> bool {
    let text_ok = normalize_text(&fact.expected_value) == normalize_text(&obs.observed_value);
    if fact.kind.requires_exact_spec() {
        let num_ok = match (fact.numeric_val, obs.observed_numeric) {
            (Some(exp), Some(got)) => numeric_matches(exp, got, fact.tolerance),
            _ => true,
        };
        return text_ok && num_ok;
    }
    match (fact.numeric_val, obs.observed_numeric) {
        (Some(exp), Some(got)) => numeric_matches(exp, got, fact.tolerance),
        _ => text_ok,
    }
}

fn missing_remediation(fact: &GroundTruthFact) -> String {
    match fact.kind {
        FactKind::BearingFit => format!(
            "Add ~1:1 joint section sheet for {} ({}) specifying {}",
            fact.owner, fact.id, fact.expected_value
        ),
        FactKind::BoltFastener => format!(
            "Add callout on {} for missing fastener {} ({})",
            fact.owner, fact.id, fact.expected_value
        ),
        _ => format!(
            "Add {} callout for {} ({}, expected {})",
            fact.kind.label(),
            fact.owner,
            fact.id,
            fact.expected_value
        ),
    }
}

fn suggested_scale_text(kind: FactKind, feature_size_mm: f64, min_readable_feature_mm: f64) -> String {
    if !feature_size_mm.is_finite() || feature_size_mm <= 0.0 || !min_readable_feature_mm.is_finite() {
        return "~1:1".to_owned();
    }
    let ratio = min_readable_feature_mm / feature_size_mm;
    if ratio > 1.0 {
        let mag = ratio.ceil().max(2.0);
        return format!("~{mag:.0}:1");
    }
    if matches!(kind, FactKind::BearingFit | FactKind::BoltFastener) || feature_size_mm <= 30.0 {
        return "~1:1".to_owned();
    }
    let denom = (feature_size_mm / min_readable_feature_mm).floor().max(1.0);
    format!("~1:{denom:.0}")
}

fn unreadable_gap(
    fact: &GroundTruthFact,
    unreadable_obs: &[&SheetObservation],
    min_readable_feature_mm: f64,
    min_text_mm: f64,
) -> Option<RebuildGap> {
    let best = unreadable_obs.iter().copied().max_by(|a, b| {
        paper_size_mm(a)
            .total_cmp(&paper_size_mm(b))
            .then_with(|| a.readable_text_mm.total_cmp(&b.readable_text_mm))
    })?;
    let p_mm = paper_size_mm(best);
    if !is_feature_readable(best, min_readable_feature_mm) {
        let scale = suggested_scale_text(fact.kind, best.feature_size_mm, min_readable_feature_mm);
        let sheet_kind = match fact.kind {
            FactKind::BearingFit | FactKind::BoltFastener => "joint section sheet",
            _ => "detail/section sheet",
        };
        let remediation = format!(
            "Add {scale} {sheet_kind} for {} ({}): {p_mm:.1} mm on paper (< {min_readable_feature_mm:.1} mm required) on sheet {}",
            fact.owner, fact.id, best.sheet_id
        );
        return Some(RebuildGap {
            fact_id: fact.id.clone(),
            owner: fact.owner.clone(),
            kind: RebuildGapKind::UnreadableScale {
                paper_mm: p_mm,
                min_required_mm: min_readable_feature_mm,
            },
            remediation,
        });
    }
    let txt_mm = if best.readable_text_mm.is_finite() && best.readable_text_mm > 0.0 {
        best.readable_text_mm
    } else {
        0.0
    };
    let remediation = format!(
        "Increase annotation text height for {} ({}) on sheet {}: {txt_mm:.1} mm (< {min_text_mm:.1} mm required)",
        fact.owner, fact.id, best.sheet_id
    );
    Some(RebuildGap {
        fact_id: fact.id.clone(),
        owner: fact.owner.clone(),
        kind: RebuildGapKind::UnreadableScale {
            paper_mm: txt_mm,
            min_required_mm: min_text_mm,
        },
        remediation,
    })
}

fn ambiguity_remediation(q: &AmbiguityQuestion) -> String {
    if q.candidates.is_empty() {
        format!("Resolve ambiguity for {} on {:?} view", q.feature_label, q.view)
    } else {
        format!(
            "Clarify {} on {:?} view (specify one of: {})",
            q.feature_label,
            q.view,
            q.candidates.join(", ")
        )
    }
}

#[must_use]
pub fn grade_drawing_pack_rebuildability(
    ground_truth: &[GroundTruthFact],
    observations: &[SheetObservation],
    extra_ambiguities: &[AmbiguityQuestion],
    min_readable_feature_mm: f64,
    min_text_mm: f64,
) -> RebuildabilityReport {
    let mut readable_by_id: BTreeMap<&str, Vec<&SheetObservation>> = BTreeMap::new();
    let mut unreadable_by_id: BTreeMap<&str, Vec<&SheetObservation>> = BTreeMap::new();
    for obs in observations {
        if is_readable(obs, min_readable_feature_mm, min_text_mm) {
            readable_by_id
                .entry(obs.observed_fact_id.as_str())
                .or_default()
                .push(obs);
        } else {
            unreadable_by_id
                .entry(obs.observed_fact_id.as_str())
                .or_default()
                .push(obs);
        }
    }

    let mut blind_reconstructed_map = BTreeMap::new();
    for (&fact_id, obs_list) in &readable_by_id {
        if let Some(first) = obs_list.first() {
            blind_reconstructed_map.insert(fact_id.to_owned(), first.observed_value.clone());
        }
    }

    let mut gaps = Vec::new();
    let mut rebuilt_correctly = 0_usize;
    let mut has_critical_failure = false;

    for fact in ground_truth {
        let key = fact.id.as_str();
        if let Some(obs_list) = readable_by_id.get(key) {
            let mismatch = obs_list.iter().copied().find(|obs| !observation_matches(fact, obs));
            if let Some(bad) = mismatch {
                blind_reconstructed_map.insert(fact.id.clone(), bad.observed_value.clone());
                if fact.critical_for_assembly {
                    has_critical_failure = true;
                }
                let remediation = format!(
                    "Fix value disagreement for {} ({}) on sheet {} ({}): expected '{}', observed '{}'",
                    fact.owner,
                    fact.id,
                    bad.sheet_id,
                    bad.view_name,
                    fact.expected_value,
                    bad.observed_value
                );
                gaps.push(RebuildGap {
                    fact_id: fact.id.clone(),
                    owner: fact.owner.clone(),
                    kind: RebuildGapKind::ValueDisagreement {
                        expected: fact.expected_value.clone(),
                        observed: bad.observed_value.clone(),
                    },
                    remediation,
                });
            } else {
                rebuilt_correctly = rebuilt_correctly.saturating_add(1);
            }
            continue;
        }

        if fact.critical_for_assembly {
            has_critical_failure = true;
        }
        if let Some(unreadable_obs) = unreadable_by_id.get(key)
            && let Some(gap) = unreadable_gap(fact, unreadable_obs, min_readable_feature_mm, min_text_mm)
        {
            gaps.push(gap);
        } else {
            gaps.push(RebuildGap {
                fact_id: fact.id.clone(),
                owner: fact.owner.clone(),
                kind: RebuildGapKind::MissingFromAllSheets,
                remediation: missing_remediation(fact),
            });
        }
    }

    for q in extra_ambiguities {
        has_critical_failure = true;
        gaps.push(RebuildGap {
            fact_id: q.feature_label.clone(),
            owner: format!("{:?}", q.view),
            kind: RebuildGapKind::AmbiguousProjection {
                question: q.question.clone(),
            },
            remediation: ambiguity_remediation(q),
        });
    }

    let total_facts = ground_truth.len();
    let rebuildability_pct = if total_facts == 0 {
        100.0
    } else {
        100.0 * fnum(rebuilt_correctly) / fnum(total_facts)
    };
    let assembly_buildable = !has_critical_failure && rebuildability_pct >= 99.9;

    RebuildabilityReport {
        total_facts,
        rebuilt_correctly,
        rebuildability_pct,
        assembly_buildable,
        gaps,
        blind_reconstructed_map,
    }
}
