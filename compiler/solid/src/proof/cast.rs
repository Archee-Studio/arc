use serde::{Deserialize, Serialize};

use crate::vector::V3;

const EPS: f64 = 1e-9;

pub const CAST_IRON_MIN_WALL_MM: f64 = 8.0;
pub const DEFAULT_HOT_SPOT_RATIO: f64 = 2.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallSample {
    pub id: String,
    pub thickness_mm: f64,
    pub normal: V3,
    #[serde(default)]
    pub junction_thickness_mm: Option<f64>,
}

impl WallSample {
    #[must_use]
    pub fn new(id: impl Into<String>, thickness_mm: f64, normal: V3) -> Self {
        Self {
            id: id.into(),
            thickness_mm,
            normal,
            junction_thickness_mm: None,
        }
    }

    #[must_use]
    pub const fn with_junction(mut self, junction_thickness_mm: f64) -> Self {
        self.junction_thickness_mm = Some(junction_thickness_mm);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotSpot {
    pub wall_id: String,
    pub ratio: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastIssue {
    EmptyWalls,
    NonFiniteInput,
    InvalidPullDir,
    InvalidWallSpec,
    InvalidDraftSpec,
    InvalidNormal,
    ThinWall,
    HotSpotJunction,
    Undercut,
    InsufficientDraft,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CastReport {
    pub passed: bool,
    pub wall_count: usize,
    pub min_wall_found_mm: f64,
    pub max_wall_found_mm: f64,
    pub min_draft_found_deg: f64,
    pub max_hot_spot_ratio: f64,
    pub thin_walls: Vec<String>,
    pub hot_spots: Vec<HotSpot>,
    pub undercuts: Vec<String>,
    pub insufficient_draft: Vec<String>,
    pub issues: Vec<CastIssue>,
}

fn push_unique(issues: &mut Vec<CastIssue>, issue: CastIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn vec_finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn empty_report(wall_count: usize, issues: Vec<CastIssue>) -> CastReport {
    CastReport {
        passed: false,
        wall_count,
        min_wall_found_mm: 0.0,
        max_wall_found_mm: 0.0,
        min_draft_found_deg: 0.0,
        max_hot_spot_ratio: 0.0,
        thin_walls: Vec::new(),
        hot_spots: Vec::new(),
        undercuts: Vec::new(),
        insufficient_draft: Vec::new(),
        issues,
    }
}

#[must_use]
pub fn prove_castability(
    walls: &[WallSample],
    pull_dir: V3,
    min_wall_mm: f64,
    min_draft_deg: f64,
) -> CastReport {
    let mut issues = Vec::new();
    if walls.is_empty() {
        push_unique(&mut issues, CastIssue::EmptyWalls);
        return empty_report(0, issues);
    }
    if !vec_finite(pull_dir) || !min_wall_mm.is_finite() || !min_draft_deg.is_finite() {
        push_unique(&mut issues, CastIssue::NonFiniteInput);
        return empty_report(walls.len(), issues);
    }
    let pull_len = pull_dir.size();
    if pull_len <= EPS {
        push_unique(&mut issues, CastIssue::InvalidPullDir);
        return empty_report(walls.len(), issues);
    }
    if min_wall_mm <= EPS {
        push_unique(&mut issues, CastIssue::InvalidWallSpec);
    }
    if !(0.0..90.0).contains(&min_draft_deg) {
        push_unique(&mut issues, CastIssue::InvalidDraftSpec);
    }
    let pull = pull_dir * (1.0 / pull_len);

    let mut min_wall_found_mm = f64::INFINITY;
    let mut max_wall_found_mm = 0.0_f64;
    for wall in walls {
        let j_ok = wall
            .junction_thickness_mm
            .is_none_or(|j| j.is_finite() && j > EPS);
        if !wall.thickness_mm.is_finite() || !vec_finite(wall.normal) || !j_ok {
            push_unique(&mut issues, CastIssue::NonFiniteInput);
            return empty_report(walls.len(), issues);
        }
        if wall.thickness_mm <= EPS {
            push_unique(&mut issues, CastIssue::ThinWall);
        }
        min_wall_found_mm = min_wall_found_mm.min(wall.thickness_mm);
        max_wall_found_mm = max_wall_found_mm.max(wall.thickness_mm);
    }

    let mut min_draft_found_deg = f64::INFINITY;
    let mut max_hot_spot_ratio = 0.0_f64;
    let mut thin_walls = Vec::new();
    let mut hot_spots = Vec::new();
    let mut undercuts = Vec::new();
    let mut insufficient_draft = Vec::new();

    for wall in walls {
        if wall.thickness_mm + EPS < min_wall_mm {
            thin_walls.push(wall.id.clone());
            push_unique(&mut issues, CastIssue::ThinWall);
        }

        let explicit_ratio = wall.junction_thickness_mm.map_or(1.0, |j| {
            if wall.thickness_mm > EPS {
                j / wall.thickness_mm
            } else {
                f64::INFINITY
            }
        });
        let relative_ratio = if min_wall_found_mm > EPS {
            wall.thickness_mm / min_wall_found_mm
        } else {
            f64::INFINITY
        };
        let ratio = explicit_ratio.max(relative_ratio);
        max_hot_spot_ratio = max_hot_spot_ratio.max(ratio);
        if ratio > DEFAULT_HOT_SPOT_RATIO + EPS {
            hot_spots.push(HotSpot {
                wall_id: wall.id.clone(),
                ratio,
            });
            push_unique(&mut issues, CastIssue::HotSpotJunction);
        }

        let n_len = wall.normal.size();
        if n_len <= EPS {
            push_unique(&mut issues, CastIssue::InvalidNormal);
            continue;
        }
        let unit_n = wall.normal * (1.0 / n_len);
        let dot = unit_n.dot(pull).clamp(-1.0, 1.0);
        let draft_deg = dot.asin().to_degrees();
        min_draft_found_deg = min_draft_found_deg.min(draft_deg);
        if draft_deg < -EPS {
            undercuts.push(wall.id.clone());
            push_unique(&mut issues, CastIssue::Undercut);
        } else if draft_deg + EPS < min_draft_deg {
            insufficient_draft.push(wall.id.clone());
            push_unique(&mut issues, CastIssue::InsufficientDraft);
        }
    }

    if !min_draft_found_deg.is_finite() {
        min_draft_found_deg = 0.0;
    }

    CastReport {
        passed: issues.is_empty(),
        wall_count: walls.len(),
        min_wall_found_mm,
        max_wall_found_mm,
        min_draft_found_deg,
        max_hot_spot_ratio,
        thin_walls,
        hot_spots,
        undercuts,
        insufficient_draft,
        issues,
    }
}
