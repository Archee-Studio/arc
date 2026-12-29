use crate::cam::sheet_metal::{BendLine, FlatPattern};

use crate::cam::error::CamError;
use crate::cam::toolpath::COORD_EPS;

pub const FLAT_PATTERN_DIGEST_DOMAIN: &str = "arc.cam.flat_pattern.0.1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlatLayer {
    CutContour,
    EtchBendLine,
    ReliefNotch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlatEntity2D {
    pub layer: FlatLayer,
    pub start_mm: [f64; 2],
    pub end_mm: [f64; 2],
    pub bend_angle_deg: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlatCamParams {
    pub part_width_mm: f64,
    pub cut_feed_mm_min: f64,
    pub etch_feed_mm_min: f64,
    pub cut_power: u16,
    pub etch_power: u16,
    pub origin_mm: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlatPatternCam {
    pub width_mm: f64,
    pub height_mm: f64,
    pub entities: Vec<FlatEntity2D>,
    pub gcode: String,
    pub line_count: usize,
    pub digest_hex: String,
}

fn push_line(out: &mut String, count: &mut usize, line: &str) {
    out.push_str(line);
    out.push('\n');
    *count = count.saturating_add(1);
}

fn emit_layer_gcode(
    out: &mut String,
    line_count: &mut usize,
    entities: &[FlatEntity2D],
    target_layer: FlatLayer,
    label: &str,
    power: u16,
    feed_mm_min: f64,
) {
    let mut emitted_header = false;
    let mut prev_end: Option<[f64; 2]> = None;

    for ent in entities {
        if ent.layer != target_layer {
            continue;
        }
        if !emitted_header {
            push_line(out, line_count, &format!("(LAYER: {label})"));
            push_line(out, line_count, &format!("M03 S{power}"));
            emitted_header = true;
        }
        let continuous = match prev_end {
            Some(p) => (p[0] - ent.start_mm[0]).hypot(p[1] - ent.start_mm[1]) <= COORD_EPS,
            None => false,
        };
        if !continuous {
            let rapid = format!("G00 X{:.3} Y{:.3}", ent.start_mm[0], ent.start_mm[1]);
            push_line(out, line_count, &rapid);
        }
        let cut = format!(
            "G01 X{:.3} Y{:.3} F{:.1}",
            ent.end_mm[0], ent.end_mm[1], feed_mm_min
        );
        push_line(out, line_count, &cut);
        prev_end = Some(ent.end_mm);
    }

    if emitted_header {
        push_line(out, line_count, "M05");
    }
}

pub fn build_flat_pattern_cam(
    pattern: &FlatPattern,
    params: &FlatCamParams,
) -> Result<FlatPatternCam, CamError> {
    let length_mm = pattern.flat_length_m * 1_000.0;
    if !length_mm.is_finite() || length_mm <= 0.0 {
        return Err(CamError::InvalidToolpath {
            reason: "flat_length_m must be finite and > 0",
        });
    }
    if !params.part_width_mm.is_finite() || params.part_width_mm <= 0.0 {
        return Err(CamError::InvalidStock {
            field: "part_width_mm",
            reason: "must be finite and > 0",
        });
    }
    if !params.cut_feed_mm_min.is_finite() || params.cut_feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "cut_feed_mm_min",
            reason: "must be finite and > 0",
        });
    }
    if !params.etch_feed_mm_min.is_finite() || params.etch_feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "etch_feed_mm_min",
            reason: "must be finite and > 0",
        });
    }
    if !params.origin_mm[0].is_finite() || !params.origin_mm[1].is_finite() {
        return Err(CamError::InvalidToolpath { reason: "origin_mm must be finite" });
    }

    let ox = params.origin_mm[0];
    let oy = params.origin_mm[1];
    let width_mm = length_mm;
    let height_mm = params.part_width_mm;

    let mut entities = Vec::with_capacity(4 + pattern.bend_lines.len().saturating_mul(7));
    for bend in &pattern.bend_lines {
        let sx = bend.station_m * 1_000.0;
        if !sx.is_finite() || sx <= 0.0 || sx >= width_mm {
            return Err(CamError::InvalidToolpath {
                reason: "bend station must lie strictly within flat pattern length",
            });
        }
        if !bend.relief_width_m.is_finite()
            || !bend.relief_depth_m.is_finite()
            || !bend.angle_rad.is_finite()
        {
            return Err(CamError::InvalidToolpath {
                reason: "bend relief dimensions and angle must be finite",
            });
        }
        let rw = (bend.relief_width_m * 1_000.0).max(0.0);
        let rd = (bend.relief_depth_m * 1_000.0).max(0.0).min(0.45 * height_mm);
        let bx = ox + sx;

        if rw > COORD_EPS && rd > COORD_EPS {
            let half_w = 0.5 * rw;
            let x_left = (bx - half_w).max(ox);
            let x_right = (bx + half_w).min(ox + width_mm);
            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_left, oy],
                end_mm: [x_left, oy + rd],
                bend_angle_deg: None,
            });
            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_left, oy + rd],
                end_mm: [x_right, oy + rd],
                bend_angle_deg: None,
            });
            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_right, oy + rd],
                end_mm: [x_right, oy],
                bend_angle_deg: None,
            });

            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_left, oy + height_mm],
                end_mm: [x_left, oy + height_mm - rd],
                bend_angle_deg: None,
            });
            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_left, oy + height_mm - rd],
                end_mm: [x_right, oy + height_mm - rd],
                bend_angle_deg: None,
            });
            entities.push(FlatEntity2D {
                layer: FlatLayer::ReliefNotch,
                start_mm: [x_right, oy + height_mm - rd],
                end_mm: [x_right, oy + height_mm],
                bend_angle_deg: None,
            });
        }

        entities.push(FlatEntity2D {
            layer: FlatLayer::EtchBendLine,
            start_mm: [bx, oy + rd],
            end_mm: [bx, oy + height_mm - rd],
            bend_angle_deg: Some(bend.angle_rad.to_degrees()),
        });
    }

    let corners: [[f64; 2]; 4] = [
        [ox, oy],
        [ox + width_mm, oy],
        [ox + width_mm, oy + height_mm],
        [ox, oy + height_mm],
    ];
    for idx in 0..4usize {
        if let (Some(&s), Some(&e)) = (corners.get(idx), corners.get((idx + 1) % 4)) {
            entities.push(FlatEntity2D {
                layer: FlatLayer::CutContour,
                start_mm: s,
                end_mm: e,
                bend_angle_deg: None,
            });
        }
    }

    let mut gcode = String::new();
    let mut line_count = 0usize;
    push_line(&mut gcode, &mut line_count, "%");
    push_line(&mut gcode, &mut line_count, "(FLAT PATTERN 2D CAM)");
    push_line(&mut gcode, &mut line_count, "G21 G90 G17");
    emit_layer_gcode(
        &mut gcode,
        &mut line_count,
        &entities,
        FlatLayer::EtchBendLine,
        "ETCH_BEND_LINE",
        params.etch_power,
        params.etch_feed_mm_min,
    );
    emit_layer_gcode(
        &mut gcode,
        &mut line_count,
        &entities,
        FlatLayer::ReliefNotch,
        "RELIEF_NOTCH",
        params.cut_power,
        params.cut_feed_mm_min,
    );
    emit_layer_gcode(
        &mut gcode,
        &mut line_count,
        &entities,
        FlatLayer::CutContour,
        "CUT_CONTOUR",
        params.cut_power,
        params.cut_feed_mm_min,
    );
    push_line(&mut gcode, &mut line_count, "M30");
    push_line(&mut gcode, &mut line_count, "%");

    let mut hasher = blake3::Hasher::new();
    hasher.update(FLAT_PATTERN_DIGEST_DOMAIN.as_bytes());
    hasher.update(&[0u8]);
    hasher.update(gcode.as_bytes());
    let digest_hex = hasher.finalize().to_hex().to_string();

    Ok(FlatPatternCam {
        width_mm,
        height_mm,
        entities,
        gcode,
        line_count,
        digest_hex,
    })
}

pub fn build_flat_pattern_cam_from_stations(
    flat_length_mm: f64,
    bend_stations_mm: &[f64],
    bend_angles_deg: &[f64],
    relief_width_mm: f64,
    relief_depth_mm: f64,
    params: &FlatCamParams,
) -> Result<FlatPatternCam, CamError> {
    if bend_stations_mm.len() != bend_angles_deg.len() {
        return Err(CamError::InvalidToolpath {
            reason: "bend_stations_mm and bend_angles_deg must have equal length",
        });
    }
    let mut bend_lines = Vec::with_capacity(bend_stations_mm.len());
    for (&station_mm, &angle_deg) in bend_stations_mm.iter().zip(bend_angles_deg.iter()) {
        bend_lines.push(BendLine {
            station_m: station_mm * 1.0e-3,
            angle_rad: angle_deg.to_radians(),
            inner_radius_m: relief_depth_mm * 1.0e-3,
            allowance_m: 0.0,
            deduction_m: 0.0,
            relief_width_m: relief_width_mm * 1.0e-3,
            relief_depth_m: relief_depth_mm * 1.0e-3,
        });
    }
    let pattern = FlatPattern {
        flat_length_m: flat_length_mm * 1.0e-3,
        total_allowance_m: 0.0,
        total_deduction_m: 0.0,
        bend_lines,
    };
    build_flat_pattern_cam(&pattern, params)
}
