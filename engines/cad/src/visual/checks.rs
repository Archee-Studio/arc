use std::f64::consts::PI;
use std::time::Instant;

use arc_design::{Design, Value};
use arc_solid::{Body, Box3, V3};
use serde::Serialize;

use super::rules::{
    VISUAL_RULES, has_iso_fit_pair, has_stage_pair, is_wet_assembly, node_fit_feature,
};
use super::{
    box_overlap_area, box_overlap_dims, item_bounds, rect_from_box, reserved_frame_boxes, round2,
    round3, sheet_inner_box,
};
use crate::camera::Camera;
use crate::check::{M6Report, audit_m6, prove_hatch_alternation, prove_views};
use crate::flat::{Box2, P2};
use crate::paper::{Item, Sheet};
use crate::sheet::Inputs;

const BORDER_TOL_MM: f64 = 0.5;
const COLLISION_TOL_MM: f64 = 0.5;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OpenBoundIssue {
    pub target: String,
    pub reason: String,
    pub outline_area_mm2: f64,
    pub detail: String,
}

fn clean_path(path: &str) -> String {
    path.trim()
        .split('.')
        .filter(|seg| !seg.is_empty())
        .map(|seg| seg.split('#').next().unwrap_or(seg))
        .collect::<Vec<_>>()
        .join(".")
}

fn matches_target_path(full: &str, target: &str) -> bool {
    let f = clean_path(full);
    let t = clean_path(target);
    if t.is_empty() {
        return false;
    }
    f == t
        || f.ends_with(&format!(".{t}"))
        || f.strip_prefix(&t).is_some_and(|r| r.starts_with('.'))
}

fn target_bounds_3d(bodies: &[Body], target: &str) -> Option<Box3> {
    let mut pts = Vec::new();
    for body in bodies {
        if matches_target_path(&body.path, target)
            && let Some(b) = body.bounds()
        {
            pts.extend([b.low, b.high]);
            continue;
        }
        for leaf in &body.leaves {
            if !leaf.cut && matches_target_path(&leaf.path, target) {
                pts.extend([leaf.bounds.low, leaf.bounds.high]);
            }
        }
    }
    Box3::around(pts)
}

fn project_box3(bounds: Box3, camera: &Camera) -> Box2 {
    let xs = [bounds.low.x, bounds.high.x];
    let ys = [bounds.low.y, bounds.high.y];
    let zs = [bounds.low.z, bounds.high.z];
    let mut pts = Vec::with_capacity(8);
    for x in xs {
        for y in ys {
            for z in zs {
                pts.push(camera.flat(V3::new(x, y, z)));
            }
        }
    }
    Box2::around(pts).unwrap_or(Box2 {
        low: P2::default(),
        high: P2::default(),
    })
}

fn polygon_area(pts: &[P2]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for (i, &a) in pts.iter().enumerate() {
        let next = pts.get((i + 1) % pts.len()).copied().unwrap_or(a);
        sum += a.x.mul_add(next.y, -(next.x * a.y));
    }
    sum.abs() * 0.5
}

fn parse_outline(value: &Value) -> Option<Vec<P2>> {
    let Value::List(items) = value.field("outline")? else {
        return None;
    };
    items
        .iter()
        .map(|entry| {
            let Value::List(pair) = entry else {
                return None;
            };
            match pair.as_slice() {
                [x, y] => {
                    let xv = x.number()?.base;
                    let yv = y.number()?.base;
                    (xv.is_finite() && yv.is_finite()).then_some(P2::new(xv, yv))
                }
                _ => None,
            }
        })
        .collect()
}

fn open_issue(target: &str, reason: &str, area: f64, detail: String) -> OpenBoundIssue {
    OpenBoundIssue {
        target: target.to_owned(),
        reason: reason.to_owned(),
        outline_area_mm2: area,
        detail,
    }
}

#[must_use]
pub fn validate_open_bounds(design: &Design, bodies: &[Body]) -> Vec<OpenBoundIssue> {
    let entries = match design.root.hint("cad", "open") {
        Some(Value::List(items)) => items.as_slice(),
        None | Some(Value::Flag(_)) => return Vec::new(),
        Some(one) => std::slice::from_ref(one),
    };
    let mut issues = Vec::new();
    for entry in entries {
        let target = entry
            .text()
            .or_else(|| entry.field("of").and_then(Value::text))
            .unwrap_or("");
        if target.is_empty() {
            issues.push(open_issue(
                "",
                "missing_target",
                0.0,
                "cad.open entry is missing target solid name".to_owned(),
            ));
            continue;
        }
        let view = entry.field("view").and_then(Value::text).unwrap_or("front");
        let camera = Camera::named(view).unwrap_or(Camera {
            right: V3::X,
            up: V3::Z,
            toward: V3::new(0.0, -1.0, 0.0),
        });
        let Some(bounds_3d) = target_bounds_3d(bodies, target) else {
            issues.push(open_issue(
                target,
                "missing_solid",
                0.0,
                format!("cad.open target \"{target}\" has no matching solid body"),
            ));
            continue;
        };
        let target_2d = project_box3(bounds_3d, &camera);
        let center = P2::new(
            f64::midpoint(target_2d.low.x, target_2d.high.x),
            f64::midpoint(target_2d.low.y, target_2d.high.y),
        );
        if let Some(rv) = entry.field("r").and_then(Value::number)
            && (!rv.base.is_finite() || rv.base <= 0.0)
        {
            issues.push(open_issue(
                target,
                "invalid_radius",
                0.0,
                format!("cad.open \"{target}\" has non-positive radius"),
            ));
        }
        if entry.field("outline").is_none() {
            continue;
        }
        let Some(outline) = parse_outline(entry) else {
            issues.push(open_issue(
                target,
                "invalid_outline",
                0.0,
                format!("cad.open \"{target}\" outline must be finite [x, y] points"),
            ));
            continue;
        };
        if outline.len() < 3 {
            issues.push(open_issue(
                target,
                "too_few_points",
                0.0,
                format!("cad.open \"{target}\" outline requires at least 3 points"),
            ));
            continue;
        }
        let world_pts: Vec<P2> = outline
            .iter()
            .map(|p| p.shift(center.x, center.y))
            .collect();
        let area = polygon_area(&world_pts);
        if area < 1e-3 {
            issues.push(open_issue(
                target,
                "zero_area",
                round3(area),
                format!("cad.open \"{target}\" outline has zero area ({area:.4} mm2)"),
            ));
            continue;
        }
        if let Some(ob) = Box2::around(world_pts)
            && !ob.meets(target_2d)
        {
            issues.push(open_issue(
                target,
                "disjoint_from_target",
                round2(area),
                format!("cad.open \"{target}\" outline misses target on view \"{view}\""),
            ));
        }
    }
    issues
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HatchFix {
    pub first: usize,
    pub second: usize,
    pub at_mm: [f64; 2],
    pub current_angle_deg: f64,
    pub current_gap_mm: f64,
    pub suggested_angle_deg: f64,
    pub suggested_gap_mm: f64,
    pub detail: String,
}

#[must_use]
pub fn validate_hatch_alternation(sheet: &Sheet) -> Vec<HatchFix> {
    let report = prove_hatch_alternation(sheet);
    report
        .conflicts
        .into_iter()
        .map(|hit| {
            let cur_angle = hit.angle_a_deg.rem_euclid(180.0);
            let suggested_angle = if (cur_angle - 45.0).abs() <= 10.0 {
                135.0
            } else if (cur_angle - 135.0).abs() <= 10.0 {
                45.0
            } else {
                (cur_angle + 90.0).rem_euclid(180.0)
            };
            let suggested_gap = if hit.gap_a >= 2.5 {
                round2(hit.gap_a * 0.7)
            } else {
                round2((hit.gap_a * 1.35).max(1.0))
            };
            HatchFix {
                first: hit.first,
                second: hit.second,
                at_mm: [round2(hit.at[0]), round2(hit.at[1])],
                current_angle_deg: round2(cur_angle),
                current_gap_mm: round2(hit.gap_a),
                suggested_angle_deg: round2(suggested_angle),
                suggested_gap_mm: suggested_gap,
                detail: format!(
                    "adjacent hatched regions {} and {} share {:.0} deg / {:.2} mm pitch; set region {} to {:.0} deg / {:.2} mm",
                    hit.first,
                    hit.second,
                    cur_angle.rem_euclid(PI.to_degrees()),
                    hit.gap_a,
                    hit.second,
                    suggested_angle,
                    suggested_gap
                ),
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FitCalloutIssue {
    pub part: String,
    pub feature: String,
    pub expected_fits: Vec<String>,
    pub detail: String,
}

fn collect_sheet_text(sheet: &Sheet) -> String {
    let mut parts = Vec::new();
    for item in &sheet.items {
        match item {
            Item::Words(words) => parts.push(words.text.as_str()),
            Item::Dim(dim) => parts.push(dim.label.as_str()),
            Item::Radius(radius) => parts.push(radius.label.as_str()),
            Item::Angle(angle) => parts.push(angle.label.as_str()),
            Item::Sign(sign) => {
                for tag in &sign.tags {
                    parts.push(tag.words.text.as_str());
                }
            }
            _ => {}
        }
    }
    parts.join(" ")
}

#[must_use]
pub fn validate_fit_callouts(design: &Design, sheet: &Sheet) -> Vec<FitCalloutIssue> {
    let drawn = collect_sheet_text(sheet);
    let any_fit = has_iso_fit_pair(&drawn);
    let mut issues = Vec::new();
    for node in design.root.walk() {
        let Some((feature, expected)) = node_fit_feature(node) else {
            continue;
        };
        let found = if feature == "fit" {
            expected.iter().any(|fit| drawn.contains(fit.as_str()))
        } else {
            any_fit || expected.iter().any(|fit| drawn.contains(fit.as_str()))
        };
        if !found {
            let short = node
                .path
                .strip_prefix(&design.root.name)
                .and_then(|s| s.strip_prefix('.'))
                .unwrap_or(&node.path);
            issues.push(FitCalloutIssue {
                part: short.to_owned(),
                feature: feature.to_owned(),
                detail: format!(
                    "{feature} on \"{short}\" lacks drawn fit callout (expected one of: {})",
                    expected.join(", ")
                ),
                expected_fits: expected,
            });
        }
    }
    issues
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StageCheckIssue {
    pub kind: &'static str,
    pub detail: String,
}

fn has_oil_level_markers(drawn: &str) -> bool {
    let lower = drawn.to_ascii_lowercase();
    let has_oil = lower.contains("oil") || lower.contains("dầu") || lower.contains("level");
    let has_high = lower.contains("max") || lower.contains("high") || lower.contains("hi ");
    let has_low = lower.contains("min") || lower.contains("low") || lower.contains("lo ");
    has_oil && (has_high || has_low)
}

fn expected_center_distances(design: &Design) -> Vec<f64> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        for key in ["centre_distance", "center_distance", "cd"] {
            if let Some(q) = node.fact(key).and_then(Value::number)
                && q.base.is_finite()
                && q.base > 0.0
            {
                let mm = q.base;
                if out.iter().all(|prev: &f64| (prev - mm).abs() > 0.5) {
                    out.push(mm);
                }
            }
        }
    }
    out
}

#[must_use]
pub fn validate_oil_and_center_distance(design: &Design, sheet: &Sheet) -> Vec<StageCheckIssue> {
    let drawn = collect_sheet_text(sheet);
    let mut issues = Vec::new();
    if is_wet_assembly(design) && !has_oil_level_markers(&drawn) {
        issues.push(StageCheckIssue {
            kind: "missing_oil_level",
            detail: "wet assembly is missing high/low oil level callout (e.g. OIL MAX / MIN)"
                .to_owned(),
        });
    }
    let expected_cds = expected_center_distances(design);
    let dim_values: Vec<f64> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.value.abs()),
            _ => None,
        })
        .collect();
    if !expected_cds.is_empty() {
        for cd in expected_cds {
            let found = dim_values.iter().any(|v| {
                let tol = (cd * 0.01).max(0.5);
                (*v - cd).abs() <= tol
            });
            if !found {
                issues.push(StageCheckIssue {
                    kind: "missing_center_distance",
                    detail: format!(
                        "{} stage centre distance {cd:.1} mm is not dimensioned",
                        VISUAL_RULES.stage_label
                    ),
                });
            }
        }
    } else if has_stage_pair(design) {
        let lower = drawn.to_ascii_lowercase();
        let labelled = lower.contains("c.d")
            || lower.contains("centre distance")
            || lower.contains("center distance")
            || dim_values.len() >= 2;
        if !labelled {
            issues.push(StageCheckIssue {
                kind: "missing_center_distance",
                detail: format!(
                    "{} stage is missing a centre distance dimension",
                    VISUAL_RULES.stage_label
                ),
            });
        }
    }
    issues
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayoutCollision {
    pub a: String,
    pub b: String,
    pub overlap_area_mm2: f64,
    pub rect_a_mm: [f64; 4],
    pub rect_b_mm: [f64; 4],
    pub detail: String,
}

fn note_boxes(sheet: &Sheet) -> Vec<(String, Box2)> {
    let mut out = Vec::new();
    for (idx, item) in sheet.frame.iter().enumerate() {
        if let Item::Words(words) = item
            && !words.text.trim().is_empty()
            && let Some(area) = item_bounds(item)
        {
            out.push((format!("note_{idx}"), area));
        }
    }
    out
}

#[must_use]
pub fn validate_sheet_layout(sheet: &Sheet) -> Vec<LayoutCollision> {
    let outer = sheet_inner_box(sheet);
    let mut boxes: Vec<(String, Box2)> = reserved_frame_boxes(sheet);
    boxes.extend(note_boxes(sheet));
    for view in prove_views(sheet).views {
        let [x0, y0, x1, y1] = view.bounds;
        boxes.push((
            format!("view:{}", view.name),
            Box2 {
                low: P2::new(x0.min(x1), y0.min(y1)),
                high: P2::new(x0.max(x1), y0.max(y1)),
            },
        ));
    }

    let mut collisions = Vec::new();
    for (name, area) in &boxes {
        if area.low.x < outer.low.x - BORDER_TOL_MM
            || area.low.y < outer.low.y - BORDER_TOL_MM
            || area.high.x > outer.high.x + BORDER_TOL_MM
            || area.high.y > outer.high.y + BORDER_TOL_MM
        {
            collisions.push(LayoutCollision {
                a: name.clone(),
                b: "border".to_owned(),
                overlap_area_mm2: 0.0,
                rect_a_mm: rect_from_box(*area),
                rect_b_mm: rect_from_box(outer),
                detail: format!("{name} extends outside the sheet printable border"),
            });
        }
    }

    for (i, (na, ba)) in boxes.iter().enumerate() {
        for (nb, bb) in boxes.iter().skip(i + 1) {
            let (dx, dy) = box_overlap_dims(*ba, *bb);
            if dx > COLLISION_TOL_MM && dy > COLLISION_TOL_MM {
                let ovl = box_overlap_area(*ba, *bb);
                collisions.push(LayoutCollision {
                    a: na.clone(),
                    b: nb.clone(),
                    overlap_area_mm2: round2(ovl),
                    rect_a_mm: rect_from_box(*ba),
                    rect_b_mm: rect_from_box(*bb),
                    detail: format!("{na} overlaps {nb} by {ovl:.1} mm2"),
                });
            }
        }
    }
    collisions
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FastCheckReport {
    pub elapsed_ms: f64,
    pub entity_count: usize,
    pub m6: M6Report,
    pub open_issues: Vec<OpenBoundIssue>,
    pub hatch_fixes: Vec<HatchFix>,
    pub fit_issues: Vec<FitCalloutIssue>,
    pub stage_issues: Vec<StageCheckIssue>,
    pub layout_collisions: Vec<LayoutCollision>,
    pub passed: bool,
}

#[must_use]
pub fn fast_check(design: &Design, bodies: &[Body], sheet: &Sheet) -> FastCheckReport {
    let start = Instant::now();
    let m6 = audit_m6(sheet);
    let open_issues = validate_open_bounds(design, bodies);
    let hatch_fixes = validate_hatch_alternation(sheet);
    let fit_issues = validate_fit_callouts(design, sheet);
    let stage_issues = validate_oil_and_center_distance(design, sheet);
    let layout_collisions = validate_sheet_layout(sheet);
    let passed = m6.is_clean()
        && open_issues.is_empty()
        && hatch_fixes.is_empty()
        && fit_issues.is_empty()
        && stage_issues.is_empty()
        && layout_collisions.is_empty();
    let elapsed_ms = round2(start.elapsed().as_secs_f64() * 1000.0);
    FastCheckReport {
        elapsed_ms,
        entity_count: sheet.items.len() + sheet.frame.len(),
        m6,
        open_issues,
        hatch_fixes,
        fit_issues,
        stage_issues,
        layout_collisions,
        passed,
    }
}

#[must_use]
pub fn fast_check_design(design: &Design, bodies: &[Body], inputs: Inputs<'_>) -> FastCheckReport {
    let (sheet, _) = crate::sheet::compose(design, bodies, inputs);
    fast_check(design, bodies, &sheet)
}
