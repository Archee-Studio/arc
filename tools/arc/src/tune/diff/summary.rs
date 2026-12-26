use arc_solid::{Body, Box3};
use serde::Serialize;

use super::MachineDiff;
use super::POSE_EPS_MM;
use super::PartDelta;
use super::clean_zero;

pub(crate) const VIEW_AXIS_EPS_MM: f64 = 0.05;
const NO_GEOMETRY_REASON: &str = "no geometry/envelope change";

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BboxDelta {
    pub old_size_mm: [f64; 3],
    pub new_size_mm: [f64; 3],
    pub delta_mm: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ViewImpact {
    pub affected_views: Vec<String>,
    pub relook: bool,
    pub reason: String,
}

fn box_size(bounds: [[f64; 3]; 2]) -> [f64; 3] {
    [
        bounds[1][0] - bounds[0][0],
        bounds[1][1] - bounds[0][1],
        bounds[1][2] - bounds[0][2],
    ]
}

pub(crate) fn compute_bbox(bodies: &[Body]) -> Option<[[f64; 3]; 2]> {
    let bounds = Box3::around(
        bodies
            .iter()
            .filter_map(Body::bounds)
            .flat_map(|box3| [box3.low, box3.high]),
    )?;
    Some([
        [bounds.low.x, bounds.low.y, bounds.low.z],
        [bounds.high.x, bounds.high.y, bounds.high.z],
    ])
}

pub(crate) fn bbox_delta(
    old: Option<[[f64; 3]; 2]>,
    new: Option<[[f64; 3]; 2]>,
) -> Option<BboxDelta> {
    if old.is_none() && new.is_none() {
        return None;
    }
    let old_size_mm = old.map_or([0.0; 3], box_size);
    let new_size_mm = new.map_or([0.0; 3], box_size);
    let delta_mm = [
        clean_zero(new_size_mm[0] - old_size_mm[0], POSE_EPS_MM),
        clean_zero(new_size_mm[1] - old_size_mm[1], POSE_EPS_MM),
        clean_zero(new_size_mm[2] - old_size_mm[2], POSE_EPS_MM),
    ];
    Some(BboxDelta {
        old_size_mm,
        new_size_mm,
        delta_mm,
    })
}

fn fmt_axis_delta(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0 + 0.0;
    let abs = rounded.abs();
    let mag = if (abs - abs.round()).abs() < 1e-6 {
        format!("{abs:.0}")
    } else {
        format!("{abs:.1}")
    };
    if rounded >= 0.0 {
        format!("+{mag}")
    } else {
        format!("-{mag}")
    }
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

enum ViewScope {
    Axes([bool; 3]),
    All,
}

fn views_for(scope: ViewScope) -> Vec<String> {
    let (all_views, [dx, dy, dz]) = match scope {
        ViewScope::All => (true, [false; 3]),
        ViewScope::Axes(axes) => (false, axes),
    };
    let mut out = Vec::new();
    if all_views || dx || dz {
        out.push("front".to_owned());
    }
    if all_views || dx || dy {
        out.push("top".to_owned());
    }
    if all_views || dy || dz {
        out.push("left".to_owned());
    }
    out
}

pub(crate) fn compute_view_impact(diff: &MachineDiff) -> ViewImpact {
    let mut axis_changed = [false; 3];
    let mut all_views = false;
    let mut reasons = Vec::new();

    if let Some(bbox) = diff.bbox {
        let mut bbox_notes = Vec::new();
        for ((delta, changed), axis) in bbox
            .delta_mm
            .iter()
            .zip(&mut axis_changed)
            .zip(["X", "Y", "Z"])
        {
            if delta.abs() > VIEW_AXIS_EPS_MM {
                *changed = true;
                bbox_notes.push(format!("{}mm {axis}", fmt_axis_delta(*delta)));
            }
        }
        if !bbox_notes.is_empty() {
            reasons.push(format!("bbox {}", bbox_notes.join("/")));
        }
    }

    let mut added = 0usize;
    let mut removed = 0usize;
    let mut moved = 0usize;
    for part in &diff.parts {
        match part {
            PartDelta::Added { .. } => added += 1,
            PartDelta::Removed { .. } => removed += 1,
            PartDelta::Modified { pose_shift_mm, .. } => {
                let mut shifted = false;
                for (shift, changed) in pose_shift_mm.iter().zip(&mut axis_changed) {
                    if shift.abs() > VIEW_AXIS_EPS_MM {
                        *changed = true;
                        shifted = true;
                    }
                }
                if shifted {
                    moved += 1;
                }
            }
        }
    }

    if added > 0 {
        all_views = true;
        reasons.push(format!("{} added", plural(added, "part")));
    }
    if removed > 0 {
        all_views = true;
        reasons.push(format!("{} removed", plural(removed, "part")));
    }
    if moved > 0 {
        reasons.push(format!("{} moved", plural(moved, "part")));
    }

    let has_axis = axis_changed.iter().any(|&changed| changed);
    if !diff.sizes.is_empty() {
        if !has_axis {
            all_views = true;
        }
        reasons.push(format!("{} changed", plural(diff.sizes.len(), "size")));
    }
    if !diff.fits.is_empty() {
        if !has_axis {
            all_views = true;
        }
        reasons.push(format!("{} changed", plural(diff.fits.len(), "fit")));
    }
    if diff.checks.old_clashes != diff.checks.new_clashes {
        if !has_axis {
            all_views = true;
        }
        reasons.push(format!(
            "clashes {}->{}",
            diff.checks.old_clashes, diff.checks.new_clashes
        ));
    }

    if reasons.is_empty() {
        return ViewImpact {
            affected_views: Vec::new(),
            relook: false,
            reason: NO_GEOMETRY_REASON.to_owned(),
        };
    }

    let scope = if all_views {
        ViewScope::All
    } else {
        ViewScope::Axes(axis_changed)
    };
    ViewImpact {
        affected_views: views_for(scope),
        relook: true,
        reason: reasons.join(", "),
    }
}
