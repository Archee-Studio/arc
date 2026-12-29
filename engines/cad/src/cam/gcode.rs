use core::f64::consts::PI;
use core::fmt::Write as _;

use arc_kernel::geom::Vec3;
use arc_sys::fs::Fs;

use crate::cam::error::CamError;
use crate::cam::toolpath::{Move, Toolpath};

pub const GCODE_DIGEST_DOMAIN: &str = "arc.cam.gcode.0.1.0";

const ZERO_EPS: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq)]
pub struct EmittedProgram {
    pub gcode: String,
    pub digest: [u8; 32],
    pub digest_hex: String,
    pub line_count: usize,
    pub cut_distance_mm: f64,
    pub rapid_distance_mm: f64,
    pub estimated_cycle_time_sec: f64,
}

fn norm_zero(v: f64) -> f64 {
    if v.abs() <= ZERO_EPS { 0.0 } else { v }
}

fn sanitize_comment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '(' => out.push('['),
            ')' => out.push(']'),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn check_finite_val(v: f64, op_name: &str, reason: &'static str) -> Result<(), CamError> {
    if !v.is_finite() {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason,
        });
    }
    Ok(())
}

fn check_positive_feed(feed: f64, op_name: &str) -> Result<(), CamError> {
    if !feed.is_finite() || feed <= 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason: "feed_mm_min must be finite and > 0",
        });
    }
    Ok(())
}

fn push_line(out: &mut String, line_count: &mut usize, text: &str) {
    out.push_str(text);
    out.push('\n');
    *line_count = line_count.saturating_add(1);
}

fn arc_length(start: Vec3, end: Vec3, offset: [f64; 2], cw: bool) -> f64 {
    let cx = start.x + offset[0];
    let cy = start.y + offset[1];
    let r = offset[0].hypot(offset[1]);
    let a0 = (start.y - cy).atan2(start.x - cx);
    let a1 = (end.y - cy).atan2(end.x - cx);
    let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
    if sweep <= ZERO_EPS {
        sweep += 2.0 * PI;
    }
    let xy_len = r * sweep;
    xy_len.hypot(end.z - start.z)
}

pub fn emit_gcode(toolpath: &Toolpath, rapid_feed_mm_min: f64) -> Result<EmittedProgram, CamError> {
    if toolpath.operations.is_empty() {
        return Err(CamError::EmptyToolpath);
    }
    if !rapid_feed_mm_min.is_finite() || rapid_feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "rapid_feed_mm_min",
            reason: "must be finite and > 0",
        });
    }

    let mut out = String::new();
    let mut line_count = 0usize;
    let mut cut_distance_mm = 0.0_f64;
    let mut rapid_distance_mm = 0.0_f64;
    let mut time_min = 0.0_f64;

    push_line(&mut out, &mut line_count, "%");
    let prog = sanitize_comment(&toolpath.program_name);
    let ver = sanitize_comment(&toolpath.version);
    let header = format!("O0001 ({prog} ARC-CAM {ver})");
    push_line(&mut out, &mut line_count, &header);
    push_line(&mut out, &mut line_count, "G21 G90 G17");

    for op in &toolpath.operations {
        if !op.spindle_rpm.is_finite() || op.spindle_rpm < 0.0 {
            return Err(CamError::InvalidOperation {
                name: op.name.clone(),
                reason: "spindle_rpm must be finite and >= 0",
            });
        }
        check_finite_val(op.safe_z, &op.name, "safe_z must be finite")?;
        let mut buf = String::new();
        let safe_op = sanitize_comment(&op.name);
        let _w = write!(&mut buf, "(OP: {safe_op})");
        push_line(&mut out, &mut line_count, &buf);
        let t_line = format!("T{:02} M06", op.tool_number);
        push_line(&mut out, &mut line_count, &t_line);
        let s_line = format!("S{:.0} M03", norm_zero(op.spindle_rpm));
        push_line(&mut out, &mut line_count, &s_line);
        let z_line = format!("G00 Z{:.3}", norm_zero(op.safe_z));
        push_line(&mut out, &mut line_count, &z_line);

        let mut cur: Option<Vec3> = None;
        let mut drill_active = false;
        for mv in op.moves.iter().copied() {
            if !matches!(mv, Move::Drill { .. }) && drill_active {
                push_line(&mut out, &mut line_count, "G80");
                drill_active = false;
            }
            match mv {
                Move::Rapid { to } => {
                    if !to.is_finite() {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "non-finite rapid coordinate",
                        });
                    }
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let dist = start.distance(to);
                    rapid_distance_mm += dist;
                    time_min += dist / rapid_feed_mm_min;
                    let line = format!(
                        "G00 X{:.3} Y{:.3} Z{:.3}",
                        norm_zero(to.x),
                        norm_zero(to.y),
                        norm_zero(to.z)
                    );
                    push_line(&mut out, &mut line_count, &line);
                    cur = Some(to);
                }
                Move::Linear { to, feed_mm_min } => {
                    if !to.is_finite() {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "non-finite linear coordinate",
                        });
                    }
                    check_positive_feed(feed_mm_min, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let dist = start.distance(to);
                    cut_distance_mm += dist;
                    time_min += dist / feed_mm_min;
                    let line = format!(
                        "G01 X{:.3} Y{:.3} Z{:.3} F{:.1}",
                        norm_zero(to.x),
                        norm_zero(to.y),
                        norm_zero(to.z),
                        norm_zero(feed_mm_min)
                    );
                    push_line(&mut out, &mut line_count, &line);
                    cur = Some(to);
                }
                Move::ArcCw { to, center_offset_xy, feed_mm_min } => {
                    if !to.is_finite() {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "non-finite arc coordinate",
                        });
                    }
                    check_finite_val(center_offset_xy[0], &op.name, "non-finite arc offset")?;
                    check_finite_val(center_offset_xy[1], &op.name, "non-finite arc offset")?;
                    check_positive_feed(feed_mm_min, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let dist = arc_length(start, to, center_offset_xy, true);
                    cut_distance_mm += dist;
                    time_min += dist / feed_mm_min;
                    let line = format!(
                        "G02 X{:.3} Y{:.3} Z{:.3} I{:.3} J{:.3} F{:.1}",
                        norm_zero(to.x),
                        norm_zero(to.y),
                        norm_zero(to.z),
                        norm_zero(center_offset_xy[0]),
                        norm_zero(center_offset_xy[1]),
                        norm_zero(feed_mm_min)
                    );
                    push_line(&mut out, &mut line_count, &line);
                    cur = Some(to);
                }
                Move::ArcCcw { to, center_offset_xy, feed_mm_min } => {
                    if !to.is_finite() {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "non-finite arc coordinate",
                        });
                    }
                    check_finite_val(center_offset_xy[0], &op.name, "non-finite arc offset")?;
                    check_finite_val(center_offset_xy[1], &op.name, "non-finite arc offset")?;
                    check_positive_feed(feed_mm_min, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let dist = arc_length(start, to, center_offset_xy, false);
                    cut_distance_mm += dist;
                    time_min += dist / feed_mm_min;
                    let line = format!(
                        "G03 X{:.3} Y{:.3} Z{:.3} I{:.3} J{:.3} F{:.1}",
                        norm_zero(to.x),
                        norm_zero(to.y),
                        norm_zero(to.z),
                        norm_zero(center_offset_xy[0]),
                        norm_zero(center_offset_xy[1]),
                        norm_zero(feed_mm_min)
                    );
                    push_line(&mut out, &mut line_count, &line);
                    cur = Some(to);
                }
                Move::Drill { xy, r_plane_z, depth_z, peck_depth_mm, feed_mm_min } => {
                    check_finite_val(xy[0], &op.name, "non-finite drill coordinate")?;
                    check_finite_val(xy[1], &op.name, "non-finite drill coordinate")?;
                    check_finite_val(r_plane_z, &op.name, "non-finite drill r_plane_z")?;
                    check_finite_val(depth_z, &op.name, "non-finite drill depth_z")?;
                    if let Some(q) = peck_depth_mm {
                        check_finite_val(q, &op.name, "non-finite drill peck_depth_mm")?;
                    }
                    check_positive_feed(feed_mm_min, &op.name)?;
                    let top = Vec3::new(xy[0], xy[1], op.safe_z);
                    let start = cur.unwrap_or(top);
                    let rapid_d = start.distance(top) + (op.safe_z - r_plane_z).abs();
                    let cut_d = (r_plane_z - depth_z).abs();
                    rapid_distance_mm += rapid_d + cut_d;
                    cut_distance_mm += cut_d;
                    time_min += (rapid_d + cut_d) / rapid_feed_mm_min + cut_d / feed_mm_min;
                    let line = match peck_depth_mm {
                        Some(q) => format!(
                            "G83 X{:.3} Y{:.3} Z{:.3} R{:.3} Q{:.3} F{:.1}",
                            norm_zero(xy[0]),
                            norm_zero(xy[1]),
                            norm_zero(depth_z),
                            norm_zero(r_plane_z),
                            norm_zero(q),
                            norm_zero(feed_mm_min)
                        ),
                        None => format!(
                            "G81 X{:.3} Y{:.3} Z{:.3} R{:.3} F{:.1}",
                            norm_zero(xy[0]),
                            norm_zero(xy[1]),
                            norm_zero(depth_z),
                            norm_zero(r_plane_z),
                            norm_zero(feed_mm_min)
                        ),
                    };
                    push_line(&mut out, &mut line_count, &line);
                    drill_active = true;
                    cur = Some(top);
                }
            }
        }
        if drill_active {
            push_line(&mut out, &mut line_count, "G80");
        }
        let retract = format!("G00 Z{:.3}", norm_zero(op.safe_z));
        push_line(&mut out, &mut line_count, &retract);
    }

    push_line(&mut out, &mut line_count, "M05");
    push_line(&mut out, &mut line_count, "M30");
    push_line(&mut out, &mut line_count, "%");

    let mut hasher = blake3::Hasher::new();
    hasher.update(GCODE_DIGEST_DOMAIN.as_bytes());
    hasher.update(&[0u8]);
    hasher.update(out.as_bytes());
    let hash = hasher.finalize();
    let digest = *hash.as_bytes();
    let digest_hex = hash.to_hex().to_string();

    Ok(EmittedProgram {
        gcode: out,
        digest,
        digest_hex,
        line_count,
        cut_distance_mm,
        rapid_distance_mm,
        estimated_cycle_time_sec: time_min * 60.0,
    })
}

pub fn write_program(
    fs: &mut dyn Fs,
    path: &str,
    program: &EmittedProgram,
) -> Result<(), CamError> {
    fs.write_atomic(path, program.gcode.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use arc_kernel::geom::Vec3;

    use super::emit_gcode;
    use crate::cam::toolpath::{Move, Operation, Toolpath};

    #[test]
    fn sanitizes_comment_injection_and_rejects_bad_feeds() {
        let tp = Toolpath {
            program_name: "part)\nM05\nG00 Z-50\n(".to_owned(),
            version: "0.1)\n(".to_owned(),
            safe_z: 10.0,
            operations: vec![Operation {
                name: "face)\r\nG00 Z-99\r\n(".to_owned(),
                tool_number: 1,
                spindle_rpm: 1000.0,
                safe_z: 10.0,
                moves: vec![Move::Linear { to: Vec3::new(1.0, 2.0, 0.0), feed_mm_min: 100.0 }],
            }],
        };
        let emitted = emit_gcode(&tp, 3000.0);
        assert!(emitted.is_ok());
        if let Ok(prog) = emitted {
            assert!(!prog.gcode.lines().any(|l| {
                let t = l.trim_start();
                t.starts_with("G00 Z-50") || t.starts_with("G00 Z-99")
            }));
            assert!(!prog.gcode.contains('\r'));
            for line in prog.gcode.lines() {
                if line.starts_with("O0001 ") || line.starts_with("(OP:") {
                    assert_eq!(line.matches('(').count(), 1);
                    assert_eq!(line.matches(')').count(), 1);
                }
            }
        }

        let bad_feed = Toolpath {
            program_name: "p".to_owned(),
            version: "0.1.0".to_owned(),
            safe_z: 10.0,
            operations: vec![Operation {
                name: "op".to_owned(),
                tool_number: 1,
                spindle_rpm: 1000.0,
                safe_z: 10.0,
                moves: vec![Move::Linear { to: Vec3::new(1.0, 2.0, 0.0), feed_mm_min: 0.0 }],
            }],
        };
        assert!(emit_gcode(&bad_feed, 3000.0).is_err());

        let nan_coord = Toolpath {
            program_name: "p".to_owned(),
            version: "0.1.0".to_owned(),
            safe_z: 10.0,
            operations: vec![Operation {
                name: "op".to_owned(),
                tool_number: 1,
                spindle_rpm: 1000.0,
                safe_z: 10.0,
                moves: vec![Move::Rapid { to: Vec3::new(f64::NAN, 0.0, 10.0) }],
            }],
        };
        assert!(emit_gcode(&nan_coord, 3000.0).is_err());
    }
}
