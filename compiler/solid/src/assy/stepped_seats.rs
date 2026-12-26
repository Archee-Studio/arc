use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{EPS, push_unique};

pub const DEFAULT_SCORING_TOL_MM: f64 = 0.05;

const fn default_scoring_tol() -> f64 {
    DEFAULT_SCORING_TOL_MM
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideEnd {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaftJournal {
    pub name: String,
    pub x_start_mm: f64,
    pub x_end_mm: f64,
    pub diameter_mm: f64,
    #[serde(default)]
    pub is_precision_seat: bool,
}

impl ShaftJournal {
    #[must_use]
    pub fn new(name: impl Into<String>, x_start_mm: f64, x_end_mm: f64, diameter_mm: f64) -> Self {
        Self {
            name: name.into(),
            x_start_mm,
            x_end_mm,
            diameter_mm,
            is_precision_seat: false,
        }
    }

    #[must_use]
    pub const fn precision_seat(mut self) -> Self {
        self.is_precision_seat = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MountedPart {
    pub name: String,
    pub target_journal: String,
    pub bore_mm: f64,
    #[serde(default)]
    pub interference_fit: bool,
    #[serde(default = "default_scoring_tol")]
    pub scoring_tol_mm: f64,
}

impl MountedPart {
    #[must_use]
    pub fn new(name: impl Into<String>, target_journal: impl Into<String>, bore_mm: f64) -> Self {
        Self {
            name: name.into(),
            target_journal: target_journal.into(),
            bore_mm,
            interference_fit: false,
            scoring_tol_mm: DEFAULT_SCORING_TOL_MM,
        }
    }

    #[must_use]
    pub const fn interference_fit(mut self) -> Self {
        self.interference_fit = true;
        self
    }

    #[must_use]
    pub const fn with_scoring_tol(mut self, scoring_tol_mm: f64) -> Self {
        self.scoring_tol_mm = scoring_tol_mm;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountPlan {
    pub part: String,
    pub target_journal: String,
    pub end: SlideEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaftStepIssue {
    EmptyShaft,
    NonFiniteInput,
    InvalidJournal,
    InvalidPart,
    UnknownJournal,
    StepBlockedBothEnds,
    PrecisionSeatScoring,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaftStepFinding {
    pub part: String,
    pub target_journal: String,
    pub issue: ShaftStepIssue,
    pub end: Option<SlideEnd>,
    pub blocking_journal: Option<String>,
    pub required_bore_mm: f64,
    pub step_diameter_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaftStepReport {
    pub passed: bool,
    pub journal_count: usize,
    pub mount_count: usize,
    pub plans: Vec<MountPlan>,
    pub findings: Vec<ShaftStepFinding>,
    pub issues: Vec<ShaftStepIssue>,
}

fn find_scored_seat(
    ordered: &[&ShaftJournal],
    start: usize,
    end: usize,
    bore_mm: f64,
    tol_mm: f64,
) -> Option<(String, f64)> {
    ordered
        .iter()
        .take(end)
        .skip(start)
        .find(|j| j.is_precision_seat && (j.diameter_mm - bore_mm).abs() <= tol_mm + EPS)
        .map(|j| (j.name.clone(), j.diameter_mm))
}

fn compute_prefix_max(ordered: &[&ShaftJournal]) -> Vec<Option<(usize, f64)>> {
    let mut out = Vec::with_capacity(ordered.len());
    let mut best: Option<(usize, f64)> = None;
    for (idx, j) in ordered.iter().enumerate() {
        out.push(best);
        let cand = (idx, j.diameter_mm);
        best = Some(match best {
            Some(prev) if prev.1 >= cand.1 => prev,
            _ => cand,
        });
    }
    out
}

fn compute_suffix_max(ordered: &[&ShaftJournal]) -> Vec<Option<(usize, f64)>> {
    let mut out = vec![None; ordered.len()];
    let mut best: Option<(usize, f64)> = None;
    for ((idx, j), slot) in ordered.iter().enumerate().rev().zip(out.iter_mut().rev()) {
        *slot = best;
        let cand = (idx, j.diameter_mm);
        best = Some(match best {
            Some(prev) if prev.1 >= cand.1 => prev,
            _ => cand,
        });
    }
    out
}

struct ShaftProfile<'a> {
    ordered: &'a [&'a ShaftJournal],
    prefix_max: &'a [Option<(usize, f64)>],
    suffix_max: &'a [Option<(usize, f64)>],
}

fn evaluate_mount(
    part: &MountedPart,
    target_idx: usize,
    profile: &ShaftProfile<'_>,
    issues: &mut Vec<ShaftStepIssue>,
    plans: &mut Vec<MountPlan>,
    findings: &mut Vec<ShaftStepFinding>,
) {
    let left_blocker = profile
        .prefix_max
        .get(target_idx)
        .copied()
        .flatten()
        .filter(|&(_, d)| d > part.bore_mm + EPS);
    let right_blocker = profile
        .suffix_max
        .get(target_idx)
        .copied()
        .flatten()
        .filter(|&(_, d)| d > part.bore_mm + EPS);

    if let (Some((li, ld)), Some((ri, rd))) = (left_blocker, right_blocker) {
        push_unique(issues, ShaftStepIssue::StepBlockedBothEnds);
        findings.push(ShaftStepFinding {
            part: part.name.clone(),
            target_journal: part.target_journal.clone(),
            issue: ShaftStepIssue::StepBlockedBothEnds,
            end: Some(SlideEnd::Left),
            blocking_journal: profile.ordered.get(li).map(|j| j.name.clone()),
            required_bore_mm: part.bore_mm,
            step_diameter_mm: ld,
        });
        findings.push(ShaftStepFinding {
            part: part.name.clone(),
            target_journal: part.target_journal.clone(),
            issue: ShaftStepIssue::StepBlockedBothEnds,
            end: Some(SlideEnd::Right),
            blocking_journal: profile.ordered.get(ri).map(|j| j.name.clone()),
            required_bore_mm: part.bore_mm,
            step_diameter_mm: rd,
        });
        return;
    }

    let left_scored = if left_blocker.is_none() && part.interference_fit {
        find_scored_seat(
            profile.ordered,
            0,
            target_idx,
            part.bore_mm,
            part.scoring_tol_mm,
        )
    } else {
        None
    };
    let right_scored = if right_blocker.is_none() && part.interference_fit {
        find_scored_seat(
            profile.ordered,
            target_idx + 1,
            profile.ordered.len(),
            part.bore_mm,
            part.scoring_tol_mm,
        )
    } else {
        None
    };

    let (chosen, scored) = match (left_blocker.is_none(), right_blocker.is_none()) {
        (true, true) => {
            if left_scored.is_none() {
                (SlideEnd::Left, None)
            } else if right_scored.is_none() {
                (SlideEnd::Right, None)
            } else {
                (SlideEnd::Left, left_scored)
            }
        }
        (true, false) => (SlideEnd::Left, left_scored),
        (false, true) => (SlideEnd::Right, right_scored),
        (false, false) => return,
    };

    plans.push(MountPlan {
        part: part.name.clone(),
        target_journal: part.target_journal.clone(),
        end: chosen,
    });

    if let Some((journal_name, sd)) = scored {
        push_unique(issues, ShaftStepIssue::PrecisionSeatScoring);
        findings.push(ShaftStepFinding {
            part: part.name.clone(),
            target_journal: part.target_journal.clone(),
            issue: ShaftStepIssue::PrecisionSeatScoring,
            end: Some(chosen),
            blocking_journal: Some(journal_name),
            required_bore_mm: part.bore_mm,
            step_diameter_mm: sd,
        });
    }
}

#[must_use]
pub fn prove_journal_monotonicity(
    steps: &[ShaftJournal],
    mounts: &[MountedPart],
) -> ShaftStepReport {
    let mut issues = Vec::new();
    let mut findings = Vec::new();
    let mut plans = Vec::new();

    if steps.is_empty() {
        push_unique(&mut issues, ShaftStepIssue::EmptyShaft);
        return ShaftStepReport {
            passed: false,
            journal_count: 0,
            mount_count: mounts.len(),
            plans,
            findings,
            issues,
        };
    }

    let mut ordered: Vec<&ShaftJournal> = Vec::with_capacity(steps.len());
    for s in steps {
        if !s.x_start_mm.is_finite() || !s.x_end_mm.is_finite() || !s.diameter_mm.is_finite() {
            push_unique(&mut issues, ShaftStepIssue::NonFiniteInput);
            continue;
        }
        if s.x_end_mm < s.x_start_mm - EPS || s.diameter_mm <= 0.0 {
            push_unique(&mut issues, ShaftStepIssue::InvalidJournal);
            continue;
        }
        ordered.push(s);
    }

    ordered.sort_by(|a, b| {
        a.x_start_mm
            .total_cmp(&b.x_start_mm)
            .then_with(|| a.x_end_mm.total_cmp(&b.x_end_mm))
            .then_with(|| a.name.cmp(&b.name))
    });

    let by_name: HashMap<&str, usize> = ordered
        .iter()
        .enumerate()
        .map(|(idx, j)| (j.name.as_str(), idx))
        .collect();
    let prefix_max = compute_prefix_max(&ordered);
    let suffix_max = compute_suffix_max(&ordered);
    let profile = ShaftProfile {
        ordered: &ordered,
        prefix_max: &prefix_max,
        suffix_max: &suffix_max,
    };

    for part in mounts {
        if !part.bore_mm.is_finite() || !part.scoring_tol_mm.is_finite() {
            push_unique(&mut issues, ShaftStepIssue::NonFiniteInput);
            continue;
        }
        if part.bore_mm <= 0.0 || part.scoring_tol_mm < 0.0 {
            push_unique(&mut issues, ShaftStepIssue::InvalidPart);
            continue;
        }
        let Some(&target_idx) = by_name.get(part.target_journal.as_str()) else {
            push_unique(&mut issues, ShaftStepIssue::UnknownJournal);
            findings.push(ShaftStepFinding {
                part: part.name.clone(),
                target_journal: part.target_journal.clone(),
                issue: ShaftStepIssue::UnknownJournal,
                end: None,
                blocking_journal: None,
                required_bore_mm: part.bore_mm,
                step_diameter_mm: 0.0,
            });
            continue;
        };
        evaluate_mount(
            part,
            target_idx,
            &profile,
            &mut issues,
            &mut plans,
            &mut findings,
        );
    }

    let passed = issues.is_empty();
    ShaftStepReport {
        passed,
        journal_count: ordered.len(),
        mount_count: mounts.len(),
        plans,
        findings,
        issues,
    }
}
