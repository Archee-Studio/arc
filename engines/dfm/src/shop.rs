use serde::Deserialize;

use crate::finding::RuleId;
use crate::limits::{Limit, LimitTable, Limits};
use crate::part::Part;
use crate::profile::{Process, Thresholds};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shop {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub process: Option<Process>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub size: Option<[f64; 3]>,
    #[serde(default)]
    pub tool_radius: Option<f64>,
    #[serde(default)]
    pub depth_ratio: Option<f64>,
    #[serde(default)]
    pub tolerance: Option<f64>,
}

impl Shop {
    pub(crate) fn wrong(&self) -> Option<&'static str> {
        let usable = |size: f64| size.is_finite() && size > 0.0;
        let non_neg = |size: f64| size.is_finite() && size >= 0.0;
        if self.size.is_some_and(|size| !size.into_iter().all(usable)) {
            return Some("size needs three lengths above zero");
        }
        if self.tolerance.is_some_and(|held| !usable(held)) {
            return Some("tolerance needs a length above zero");
        }
        if self.tool_radius.is_some_and(|radius| !non_neg(radius)) {
            return Some("tool_radius must be finite and non-negative");
        }
        if self.depth_ratio.is_some_and(|ratio| !usable(ratio)) {
            return Some("depth_ratio must be finite and above zero");
        }
        None
    }

    pub(crate) fn called(&self) -> &str {
        self.name.as_deref().unwrap_or("the shop")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Known {
    pub(crate) thresholds: Thresholds,
    pub(crate) left: Vec<(RuleId, String)>,
}

impl Known {
    fn new() -> Self {
        Self {
            thresholds: Thresholds {
                min_wall_mm: 0.0,
                min_internal_fillet_mm: 0.0,
                max_hole_depth_ratio: 0.0,
                min_draft_deg: 0.0,
                max_undercut_area_mm2: 0.0,
                min_bend_radius_ratio: 0.0,
            },
            left: Vec::new(),
        }
    }

    fn leave(&mut self, rule: RuleId, why: impl Into<String>) -> f64 {
        self.left.push((rule, why.into()));
        0.0
    }

    fn take(&mut self, rule: RuleId, found: Result<f64, String>) -> f64 {
        found.unwrap_or_else(|why| self.leave(rule, why))
    }
}

fn row(table: &LimitTable, column: &str, matches: &[(&str, &str)]) -> Result<f64, String> {
    match table.limit(column, matches) {
        Limit::Value { value, .. } => Ok(value),
        Limit::Missing { detail, .. } | Limit::Pending { detail, .. } => {
            Err(format!("no limit on file: {detail}"))
        }
    }
}

fn bend(shop: &Shop, limits: &Limits, part: &Part) -> Result<f64, String> {
    let material = shop.material.as_deref().and_then(|material| {
        row(
            &limits.bend,
            "inside_radius_over_t",
            &[("material", material)],
        )
        .ok()
    });
    let thinnest = part.bends.iter().map(|bend| bend.thickness_mm);
    let thinnest = thinnest.fold(f64::INFINITY, f64::min);
    let punch = if thinnest.is_finite() && thinnest > 0.0 {
        shop.tool_radius.map(|radius| radius / thinnest)
    } else {
        None
    };
    material
        .into_iter()
        .chain(punch)
        .reduce(f64::max)
        .ok_or_else(|| "no limit on file for this material and no tool_radius".to_owned())
}

pub(crate) fn thresholds(shop: &Shop, process: Process, limits: &Limits, part: &Part) -> Known {
    let mut known = Known::new();
    let no_material = || "the shop names no material".to_owned();
    let material = shop.material.as_deref().ok_or_else(no_material);
    let printed = process == Process::Printing;
    if !part.walls.is_empty() {
        let found = if printed {
            shop.tool_radius
                .map(|radius| radius * 2.0)
                .ok_or_else(|| "the shop has no tool_radius for its nozzle".to_owned())
        } else {
            material.clone().and_then(|material| {
                let matches = [("material", material), ("process", process.id())];
                row(&limits.wall, "min_wall_mm", &matches)
            })
        };
        known.thresholds.min_wall_mm = known.take(RuleId::WallThickness, found);
    }
    if printed {
        for rule in [
            RuleId::InternalFillet,
            RuleId::HoleDepthRatio,
            RuleId::DraftAngle,
            RuleId::SheetBendRadius,
        ] {
            known.leave(rule, "");
        }
        known.leave(RuleId::Undercut, "overhangs and supports are not judged");
        return known;
    }
    if !part.internal_edges.is_empty() {
        let found = shop.tool_radius.ok_or("the shop has no tool_radius");
        known.thresholds.min_internal_fillet_mm =
            known.take(RuleId::InternalFillet, found.map_err(str::to_owned));
    }
    if !part.holes.is_empty() {
        let found = shop.depth_ratio.ok_or("the shop has no depth_ratio");
        known.thresholds.max_hole_depth_ratio =
            known.take(RuleId::HoleDepthRatio, found.map_err(str::to_owned));
    }
    let moulded = matches!(process, Process::InjectionMoulding | Process::DieCasting);
    if moulded && !part.draft_faces.is_empty() {
        let found = material.and_then(|material| {
            let matches = [("process", process.id()), ("material", material)];
            row(&limits.draft, "min_draft_deg", &matches)
        });
        known.thresholds.min_draft_deg = known.take(RuleId::DraftAngle, found);
    }
    if moulded && !part.undercut_faces.is_empty() {
        let matches = [("process", process.id())];
        let found = row(&limits.undercut, "max_undercut_mm2", &matches);
        known.thresholds.max_undercut_area_mm2 = known.take(RuleId::Undercut, found);
    }
    if process == Process::SheetMetal && !part.bends.is_empty() {
        let found = bend(shop, limits, part);
        known.thresholds.min_bend_radius_ratio = known.take(RuleId::SheetBendRadius, found);
    }
    known
}
