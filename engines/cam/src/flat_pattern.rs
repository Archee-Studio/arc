use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BendDirection {
    Up,
    Down,
}

impl BendDirection {
    #[must_use]
    pub const fn layer_name(self) -> &'static str {
        match self {
            Self::Up => "BEND_UP",
            Self::Down => "BEND_DOWN",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetLeg {
    pub name: String,
    pub length_mm: f64,
    pub width_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendSpec {
    pub name: String,
    pub angle_deg: f64,
    pub inner_radius_mm: f64,
    pub direction: BendDirection,
    pub k_factor: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub diameter_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetMetalPart {
    pub name: String,
    pub thickness_mm: f64,
    pub material: String,
    pub legs: Vec<SheetLeg>,
    pub bends: Vec<BendSpec>,
    pub holes: Vec<FlatHole>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendLine {
    pub name: String,
    pub order: usize,
    pub x_mm: f64,
    pub y_start_mm: f64,
    pub y_end_mm: f64,
    pub angle_deg: f64,
    pub inner_radius_mm: f64,
    pub k_factor: f64,
    pub direction: BendDirection,
    pub bend_allowance_mm: f64,
    pub bend_deduction_mm: f64,
    pub outside_setback_mm: f64,
    pub relief_notch_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlatWarning {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendsJson {
    pub part_name: String,
    pub material: String,
    pub thickness_mm: f64,
    pub flat_length_mm: f64,
    pub flat_width_mm: f64,
    pub bend_count: usize,
    pub bends: Vec<BendLine>,
    pub warnings: Vec<FlatWarning>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatPattern {
    pub bends_json: BendsJson,
    pub dxf: String,
    pub bends_json_text: String,
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum FlatPatternError {
    #[error("thickness_mm must be finite and positive, got {0}")]
    InvalidThickness(f64),
    #[error("sheet metal part must have at least one leg")]
    NoLegs,
    #[error("expected {expected} bends for {legs} legs, got {got}")]
    BendCountMismatch {
        legs: usize,
        expected: usize,
        got: usize,
    },
    #[error("leg '{name}' has invalid dimensions ({length_mm} x {width_mm})")]
    InvalidLeg {
        name: String,
        length_mm: f64,
        width_mm: f64,
    },
    #[error("bend '{name}' angle_deg must be in (0, 180), got {angle_deg}")]
    InvalidAngle { name: String, angle_deg: f64 },
    #[error("bend '{name}' inner_radius_mm must be finite and >= 0, got {radius}")]
    InvalidRadius { name: String, radius: f64 },
    #[error("bend '{name}' k_factor must be in [0, 1], got {k_factor}")]
    InvalidKFactor { name: String, k_factor: f64 },
    #[error("hole at ({x_mm}, {y_mm}) has invalid diameter {diameter_mm}")]
    InvalidHole {
        x_mm: f64,
        y_mm: f64,
        diameter_mm: f64,
    },
    #[error("failed to serialize bends.json: {0}")]
    Serialize(String),
}

#[must_use]
pub fn bend_allowance_mm(
    angle_deg: f64,
    inner_radius_mm: f64,
    k_factor: f64,
    thickness_mm: f64,
) -> f64 {
    (PI / 180.0) * angle_deg * (inner_radius_mm + k_factor * thickness_mm)
}

#[must_use]
pub fn outside_setback_mm(angle_deg: f64, inner_radius_mm: f64, thickness_mm: f64) -> f64 {
    let half_rad = (PI / 180.0) * (angle_deg * 0.5);
    (inner_radius_mm + thickness_mm) * half_rad.tan()
}

#[must_use]
pub fn bend_deduction_mm(
    angle_deg: f64,
    inner_radius_mm: f64,
    k_factor: f64,
    thickness_mm: f64,
) -> f64 {
    let ossb = outside_setback_mm(angle_deg, inner_radius_mm, thickness_mm);
    let ba = bend_allowance_mm(angle_deg, inner_radius_mm, k_factor, thickness_mm);
    2.0 * ossb - ba
}

pub fn unfold_sheet_metal(part: &SheetMetalPart) -> Result<FlatPattern, FlatPatternError> {
    validate_part(part)?;

    let flat_width_mm = part
        .legs
        .iter()
        .map(|leg| leg.width_mm)
        .fold(0.0_f64, f64::max);
    let center_y = flat_width_mm * 0.5;

    let mut bend_lines = Vec::with_capacity(part.bends.len());
    let mut warnings = Vec::new();
    let mut cursor_x = 0.0_f64;
    let mut prev_ossb = 0.0_f64;

    for (idx, bend) in part.bends.iter().enumerate() {
        let Some(left_leg) = part.legs.get(idx) else {
            return Err(FlatPatternError::NoLegs);
        };
        let Some(right_leg) = part.legs.get(idx.saturating_add(1)) else {
            return Err(FlatPatternError::BendCountMismatch {
                legs: part.legs.len(),
                expected: part.legs.len().saturating_sub(1),
                got: part.bends.len(),
            });
        };

        let ba = bend_allowance_mm(
            bend.angle_deg,
            bend.inner_radius_mm,
            bend.k_factor,
            part.thickness_mm,
        );
        let ossb = outside_setback_mm(bend.angle_deg, bend.inner_radius_mm, part.thickness_mm);
        let bd = 2.0 * ossb - ba;
        let seg_len = left_leg.length_mm - prev_ossb - ossb;
        if seg_len < -EPS {
            warnings.push(FlatWarning {
                code: "SHORT_LEG".to_owned(),
                message: format!(
                    "leg '{}' is too short for adjacent bend setbacks (flat segment {:.3} mm)",
                    left_leg.name, seg_len
                ),
            });
        }
        if bend.inner_radius_mm + EPS < part.thickness_mm {
            warnings.push(FlatWarning {
                code: "SMALL_BEND_RADIUS".to_owned(),
                message: format!(
                    "bend '{}' inner radius {:.2} mm is less than thickness {:.2} mm",
                    bend.name, bend.inner_radius_mm, part.thickness_mm
                ),
            });
        }

        cursor_x += seg_len;
        let bend_x = cursor_x + ba * 0.5;
        cursor_x += ba;
        prev_ossb = ossb;

        let span_width = left_leg.width_mm.min(right_leg.width_mm);
        let y_start = center_y - span_width * 0.5;
        let y_end = center_y + span_width * 0.5;

        let relief_notch_mm = if (left_leg.width_mm - right_leg.width_mm).abs() > EPS {
            let depth = (bend.inner_radius_mm + part.thickness_mm).max(part.thickness_mm);
            warnings.push(FlatWarning {
                code: "BEND_RELIEF_NEEDED".to_owned(),
                message: format!(
                    "width step at bend '{}' ({:.2} mm to {:.2} mm) requires {:.2} mm relief notch",
                    bend.name, left_leg.width_mm, right_leg.width_mm, depth
                ),
            });
            Some(depth)
        } else {
            None
        };

        bend_lines.push(BendLine {
            name: bend.name.clone(),
            order: idx.saturating_add(1),
            x_mm: bend_x,
            y_start_mm: y_start,
            y_end_mm: y_end,
            angle_deg: bend.angle_deg,
            inner_radius_mm: bend.inner_radius_mm,
            k_factor: bend.k_factor,
            direction: bend.direction,
            bend_allowance_mm: ba,
            bend_deduction_mm: bd,
            outside_setback_mm: ossb,
            relief_notch_mm,
        });
    }

    if let Some(last_leg) = part.legs.last() {
        let last_seg = last_leg.length_mm - prev_ossb;
        if last_seg < -EPS {
            warnings.push(FlatWarning {
                code: "SHORT_LEG".to_owned(),
                message: format!(
                    "leg '{}' is too short for adjacent bend setback (flat segment {:.3} mm)",
                    last_leg.name, last_seg
                ),
            });
        }
        cursor_x += last_seg;
    }

    let flat_length_mm = cursor_x.max(0.0);
    check_hole_clearances(part, &bend_lines, &mut warnings);

    let bends_json = BendsJson {
        part_name: part.name.clone(),
        material: part.material.clone(),
        thickness_mm: part.thickness_mm,
        flat_length_mm,
        flat_width_mm,
        bend_count: bend_lines.len(),
        bends: bend_lines,
        warnings,
    };

    let dxf = emit_flat_dxf(part, &bends_json);
    let bends_json_text = serde_json::to_string_pretty(&bends_json)
        .map_err(|err| FlatPatternError::Serialize(err.to_string()))?;

    Ok(FlatPattern {
        bends_json,
        dxf,
        bends_json_text,
    })
}

fn validate_part(part: &SheetMetalPart) -> Result<(), FlatPatternError> {
    if !part.thickness_mm.is_finite() || part.thickness_mm <= 0.0 {
        return Err(FlatPatternError::InvalidThickness(part.thickness_mm));
    }
    if part.legs.is_empty() {
        return Err(FlatPatternError::NoLegs);
    }
    let expected = part.legs.len().saturating_sub(1);
    if part.bends.len() != expected {
        return Err(FlatPatternError::BendCountMismatch {
            legs: part.legs.len(),
            expected,
            got: part.bends.len(),
        });
    }
    for leg in &part.legs {
        if !leg.length_mm.is_finite()
            || leg.length_mm <= 0.0
            || !leg.width_mm.is_finite()
            || leg.width_mm <= 0.0
        {
            return Err(FlatPatternError::InvalidLeg {
                name: leg.name.clone(),
                length_mm: leg.length_mm,
                width_mm: leg.width_mm,
            });
        }
    }
    for bend in &part.bends {
        if !bend.angle_deg.is_finite() || bend.angle_deg <= 0.0 || bend.angle_deg >= 180.0 {
            return Err(FlatPatternError::InvalidAngle {
                name: bend.name.clone(),
                angle_deg: bend.angle_deg,
            });
        }
        if !bend.inner_radius_mm.is_finite() || bend.inner_radius_mm < 0.0 {
            return Err(FlatPatternError::InvalidRadius {
                name: bend.name.clone(),
                radius: bend.inner_radius_mm,
            });
        }
        if !bend.k_factor.is_finite() || bend.k_factor < 0.0 || bend.k_factor > 1.0 {
            return Err(FlatPatternError::InvalidKFactor {
                name: bend.name.clone(),
                k_factor: bend.k_factor,
            });
        }
    }
    for hole in &part.holes {
        if !hole.x_mm.is_finite()
            || !hole.y_mm.is_finite()
            || !hole.diameter_mm.is_finite()
            || hole.diameter_mm <= 0.0
        {
            return Err(FlatPatternError::InvalidHole {
                x_mm: hole.x_mm,
                y_mm: hole.y_mm,
                diameter_mm: hole.diameter_mm,
            });
        }
    }
    Ok(())
}

fn check_hole_clearances(
    part: &SheetMetalPart,
    bend_lines: &[BendLine],
    warnings: &mut Vec<FlatWarning>,
) {
    for hole in &part.holes {
        let radius = hole.diameter_mm * 0.5;
        for bend in bend_lines {
            let overlaps_y = hole.y_mm + radius >= bend.y_start_mm - EPS
                && hole.y_mm - radius <= bend.y_end_mm + EPS;
            if !overlaps_y {
                continue;
            }
            let min_clearance = 2.0 * part.thickness_mm + bend.inner_radius_mm;
            let edge_dist = (hole.x_mm - bend.x_mm).abs() - radius;
            if edge_dist < min_clearance - EPS {
                warnings.push(FlatWarning {
                    code: "HOLE_NEAR_BEND".to_owned(),
                    message: format!(
                        "hole at ({:.2}, {:.2}) mm has {:.2} mm edge clearance to bend '{}' (min {:.2} mm)",
                        hole.x_mm, hole.y_mm, edge_dist, bend.name, min_clearance
                    ),
                });
            }
        }
    }
}

fn push_pair(lines: &mut Vec<String>, code: u32, value: &str) {
    lines.push(code.to_string());
    lines.push(value.to_owned());
}

fn push_line(
    lines: &mut Vec<String>,
    layer: &str,
    ltype: &str,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
) {
    push_pair(lines, 0, "LINE");
    push_pair(lines, 8, layer);
    push_pair(lines, 6, ltype);
    push_pair(lines, 10, &format!("{x1:.4}"));
    push_pair(lines, 20, &format!("{y1:.4}"));
    push_pair(lines, 30, "0.0000");
    push_pair(lines, 11, &format!("{x2:.4}"));
    push_pair(lines, 21, &format!("{y2:.4}"));
    push_pair(lines, 31, "0.0000");
}

fn push_circle(lines: &mut Vec<String>, layer: &str, cx: f64, cy: f64, radius: f64) {
    push_pair(lines, 0, "CIRCLE");
    push_pair(lines, 8, layer);
    push_pair(lines, 6, "CONTINUOUS");
    push_pair(lines, 10, &format!("{cx:.4}"));
    push_pair(lines, 20, &format!("{cy:.4}"));
    push_pair(lines, 30, "0.0000");
    push_pair(lines, 40, &format!("{radius:.4}"));
}

fn emit_ltype_table(lines: &mut Vec<String>) {
    push_pair(lines, 0, "TABLE");
    push_pair(lines, 2, "LTYPE");
    push_pair(lines, 70, "3");

    push_pair(lines, 0, "LTYPE");
    push_pair(lines, 2, "CONTINUOUS");
    push_pair(lines, 70, "0");
    push_pair(lines, 3, "Solid line");
    push_pair(lines, 72, "65");
    push_pair(lines, 73, "0");
    push_pair(lines, 40, "0.0");

    push_pair(lines, 0, "LTYPE");
    push_pair(lines, 2, "DASHED");
    push_pair(lines, 70, "0");
    push_pair(lines, 3, "Dashed __ __ __");
    push_pair(lines, 72, "65");
    push_pair(lines, 73, "2");
    push_pair(lines, 40, "9.0");
    push_pair(lines, 49, "6.0");
    push_pair(lines, 49, "-3.0");

    push_pair(lines, 0, "LTYPE");
    push_pair(lines, 2, "DASHDOT");
    push_pair(lines, 70, "0");
    push_pair(lines, 3, "Dash dot __ . __ .");
    push_pair(lines, 72, "65");
    push_pair(lines, 73, "4");
    push_pair(lines, 40, "12.0");
    push_pair(lines, 49, "6.0");
    push_pair(lines, 49, "-2.5");
    push_pair(lines, 49, "1.0");
    push_pair(lines, 49, "-2.5");

    push_pair(lines, 0, "ENDTAB");
}

fn emit_layer_table(lines: &mut Vec<String>) {
    let layers: [(&str, &str, &str); 4] = [
        ("OUTER_CONTOUR", "7", "CONTINUOUS"),
        ("CUTOUTS", "3", "CONTINUOUS"),
        ("BEND_UP", "1", "DASHED"),
        ("BEND_DOWN", "5", "DASHDOT"),
    ];
    push_pair(lines, 0, "TABLE");
    push_pair(lines, 2, "LAYER");
    push_pair(lines, 70, "4");
    for (name, color, ltype) in layers {
        push_pair(lines, 0, "LAYER");
        push_pair(lines, 2, name);
        push_pair(lines, 70, "0");
        push_pair(lines, 62, color);
        push_pair(lines, 6, ltype);
    }
    push_pair(lines, 0, "ENDTAB");
}

fn emit_outer_contour(lines: &mut Vec<String>, part: &SheetMetalPart, bends_json: &BendsJson) {
    let flat_w = bends_json.flat_width_mm;
    let flat_l = bends_json.flat_length_mm;
    let uniform = part
        .legs
        .iter()
        .all(|leg| (leg.width_mm - flat_w).abs() <= EPS);
    if uniform {
        push_line(lines, "OUTER_CONTOUR", "CONTINUOUS", 0.0, 0.0, flat_l, 0.0);
        push_line(
            lines,
            "OUTER_CONTOUR",
            "CONTINUOUS",
            flat_l,
            0.0,
            flat_l,
            flat_w,
        );
        push_line(
            lines,
            "OUTER_CONTOUR",
            "CONTINUOUS",
            flat_l,
            flat_w,
            0.0,
            flat_w,
        );
        push_line(lines, "OUTER_CONTOUR", "CONTINUOUS", 0.0, flat_w, 0.0, 0.0);
        return;
    }

    let center_y = flat_w * 0.5;
    let mut xs = Vec::with_capacity(part.legs.len().saturating_add(1));
    xs.push(0.0);
    for bend in &bends_json.bends {
        xs.push(bend.x_mm);
    }
    xs.push(flat_l);

    for (idx, leg) in part.legs.iter().enumerate() {
        let Some(&x1) = xs.get(idx) else { continue };
        let Some(&x2) = xs.get(idx.saturating_add(1)) else {
            continue;
        };
        let y_bot = center_y - leg.width_mm * 0.5;
        push_line(lines, "OUTER_CONTOUR", "CONTINUOUS", x1, y_bot, x2, y_bot);
        if let Some(next_leg) = part.legs.get(idx.saturating_add(1)) {
            let next_bot = center_y - next_leg.width_mm * 0.5;
            if (next_bot - y_bot).abs() > EPS {
                push_line(
                    lines,
                    "OUTER_CONTOUR",
                    "CONTINUOUS",
                    x2,
                    y_bot,
                    x2,
                    next_bot,
                );
            }
        }
    }
    if let Some(last) = part.legs.last() {
        push_line(
            lines,
            "OUTER_CONTOUR",
            "CONTINUOUS",
            flat_l,
            center_y - last.width_mm * 0.5,
            flat_l,
            center_y + last.width_mm * 0.5,
        );
    }
    for (idx, leg) in part.legs.iter().enumerate().rev() {
        let Some(&x1) = xs.get(idx) else { continue };
        let Some(&x2) = xs.get(idx.saturating_add(1)) else {
            continue;
        };
        let y_top = center_y + leg.width_mm * 0.5;
        push_line(lines, "OUTER_CONTOUR", "CONTINUOUS", x2, y_top, x1, y_top);
        if idx > 0
            && let Some(prev_leg) = part.legs.get(idx.saturating_sub(1))
        {
            let prev_top = center_y + prev_leg.width_mm * 0.5;
            if (prev_top - y_top).abs() > EPS {
                push_line(
                    lines,
                    "OUTER_CONTOUR",
                    "CONTINUOUS",
                    x1,
                    y_top,
                    x1,
                    prev_top,
                );
            }
        }
    }
    if let Some(first) = part.legs.first() {
        push_line(
            lines,
            "OUTER_CONTOUR",
            "CONTINUOUS",
            0.0,
            center_y + first.width_mm * 0.5,
            0.0,
            center_y - first.width_mm * 0.5,
        );
    }
}

fn emit_flat_dxf(part: &SheetMetalPart, bends_json: &BendsJson) -> String {
    let mut lines = Vec::new();
    push_pair(&mut lines, 0, "SECTION");
    push_pair(&mut lines, 2, "HEADER");
    push_pair(&mut lines, 9, "$ACADVER");
    push_pair(&mut lines, 1, "AC1009");
    push_pair(&mut lines, 0, "ENDSEC");

    push_pair(&mut lines, 0, "SECTION");
    push_pair(&mut lines, 2, "TABLES");
    emit_ltype_table(&mut lines);
    emit_layer_table(&mut lines);
    push_pair(&mut lines, 0, "ENDSEC");

    push_pair(&mut lines, 0, "SECTION");
    push_pair(&mut lines, 2, "ENTITIES");
    emit_outer_contour(&mut lines, part, bends_json);

    for hole in &part.holes {
        push_circle(
            &mut lines,
            "CUTOUTS",
            hole.x_mm,
            hole.y_mm,
            hole.diameter_mm * 0.5,
        );
    }

    for bend in &bends_json.bends {
        let ltype = match bend.direction {
            BendDirection::Up => "DASHED",
            BendDirection::Down => "DASHDOT",
        };
        push_line(
            &mut lines,
            bend.direction.layer_name(),
            ltype,
            bend.x_mm,
            bend.y_start_mm,
            bend.x_mm,
            bend.y_end_mm,
        );
    }

    push_pair(&mut lines, 0, "ENDSEC");
    push_pair(&mut lines, 0, "EOF");
    lines.join("\n")
}
