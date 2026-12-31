use core::fmt::Write as _;

use arc_kernel::geom::Vec3;

use crate::cam::error::CamError;
use crate::cam::toolpath::{Move, Operation};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadSpec {
    pub label: &'static str,
    pub nominal_d_mm: f64,
    pub pitch_mm: f64,
    pub tap_drill_mm: f64,
    pub minor_d_mm: f64,
    pub is_pipe: bool,
}

const THREAD_TABLE: [ThreadSpec; 8] = [
    ThreadSpec { label: "M3x0.5", nominal_d_mm: 3.0, pitch_mm: 0.5, tap_drill_mm: 2.5, minor_d_mm: 2.459, is_pipe: false },
    ThreadSpec { label: "M4x0.7", nominal_d_mm: 4.0, pitch_mm: 0.7, tap_drill_mm: 3.3, minor_d_mm: 3.242, is_pipe: false },
    ThreadSpec { label: "M5x0.8", nominal_d_mm: 5.0, pitch_mm: 0.8, tap_drill_mm: 4.2, minor_d_mm: 4.134, is_pipe: false },
    ThreadSpec { label: "M6x1.0", nominal_d_mm: 6.0, pitch_mm: 1.0, tap_drill_mm: 5.0, minor_d_mm: 4.917, is_pipe: false },
    ThreadSpec { label: "M8x1.25", nominal_d_mm: 8.0, pitch_mm: 1.25, tap_drill_mm: 6.8, minor_d_mm: 6.647, is_pipe: false },
    ThreadSpec { label: "M10x1.5", nominal_d_mm: 10.0, pitch_mm: 1.5, tap_drill_mm: 8.5, minor_d_mm: 8.376, is_pipe: false },
    ThreadSpec { label: "M12x1.75", nominal_d_mm: 12.0, pitch_mm: 1.75, tap_drill_mm: 10.2, minor_d_mm: 10.106, is_pipe: false },
    ThreadSpec { label: "G1/4", nominal_d_mm: 13.157, pitch_mm: 1.337, tap_drill_mm: 11.8, minor_d_mm: 11.445, is_pipe: true },
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThreadCycle {
    RigidTap { rpm: f64, feed_mm_min: f64 },
    HelicalMill,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadMillSpec {
    pub center_xy: [f64; 2],
    pub nominal_d_mm: f64,
    pub tool_d_mm: f64,
    pub pitch_mm: f64,
    pub z_top: f64,
    pub z_bottom: f64,
    pub safe_z: f64,
    pub internal: bool,
    pub tool_number: u16,
    pub spindle_rpm: f64,
    pub edge_feed_mm_min: f64,
    pub spring_pass: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadMillOutcome {
    pub programmed_radius_mm: f64,
    pub lead_radius_mm: f64,
    pub center_feed_mm_min: f64,
    pub turns: u32,
    pub operation: Operation,
    pub gcode: String,
}

#[must_use]
pub fn match_tap_drill(diameter_mm: f64) -> Option<ThreadSpec> {
    THREAD_TABLE
        .iter()
        .copied()
        .find(|spec| (spec.tap_drill_mm - diameter_mm).abs() <= 0.08)
}

fn is_hard_alloy(material: &str) -> bool {
    let m = material.to_ascii_lowercase();
    ["304", "316", "440", "42cr", "4140", "stainless", "titanium", "ti6", "alloy steel", "100cr"]
        .iter()
        .any(|k| m.contains(k))
}

#[must_use]
pub fn select_thread_cycle(
    spec: ThreadSpec,
    material: &str,
    through_hole: bool,
    bottom_clearance_mm: f64,
) -> ThreadCycle {
    if spec.is_pipe {
        return ThreadCycle::HelicalMill;
    }
    if !through_hole && bottom_clearance_mm < 3.0 * spec.pitch_mm {
        return ThreadCycle::HelicalMill;
    }
    let hard = is_hard_alloy(material);
    if hard && spec.nominal_d_mm < 5.0 {
        return ThreadCycle::HelicalMill;
    }
    if through_hole && spec.nominal_d_mm >= 6.0 && !hard {
        let vc = if material.to_ascii_lowercase().contains("al")
            || material.to_ascii_lowercase().contains("brass")
        {
            20.0
        } else {
            9.0
        };
        let raw_rpm = (vc * 1000.0) / (core::f64::consts::PI * spec.nominal_d_mm);
        let rpm = raw_rpm.clamp(120.0, 1200.0);
        return ThreadCycle::RigidTap { rpm, feed_mm_min: rpm * spec.pitch_mm };
    }
    ThreadCycle::HelicalMill
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidTapSpec {
    pub xy: [f64; 2],
    pub r_plane_z: f64,
    pub depth_z: f64,
    pub safe_z: f64,
    pub pitch_mm: f64,
    pub spindle_rpm: f64,
    pub tool_number: u16,
}

pub fn plan_rigid_tap(
    name: impl Into<String>,
    spec: RigidTapSpec,
) -> Result<Operation, CamError> {
    let op_name = name.into();
    if !spec.pitch_mm.is_finite()
        || spec.pitch_mm <= 0.0
        || !spec.spindle_rpm.is_finite()
        || spec.spindle_rpm <= 0.0
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "pitch and spindle_rpm must be finite and > 0",
        });
    }
    if spec.depth_z >= spec.r_plane_z || spec.r_plane_z >= spec.safe_z {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "rigid tap must satisfy depth_z < r_plane_z < safe_z",
        });
    }
    let rpm = spec.spindle_rpm.min(1200.0);
    let feed_mm_min = rpm * spec.pitch_mm;
    Ok(Operation {
        name: op_name,
        tool_number: spec.tool_number,
        spindle_rpm: rpm,
        safe_z: spec.safe_z,
        moves: vec![Move::Tap {
            xy: spec.xy,
            r_plane_z: spec.r_plane_z,
            depth_z: spec.depth_z,
            pitch_mm: spec.pitch_mm,
            spindle_rpm: rpm,
            feed_mm_min,
        }],
    })
}

pub fn plan_helical_thread_mill(
    name: impl Into<String>,
    spec: ThreadMillSpec,
) -> Result<ThreadMillOutcome, CamError> {
    let op_name = name.into();
    if !spec.nominal_d_mm.is_finite()
        || !spec.tool_d_mm.is_finite()
        || !spec.pitch_mm.is_finite()
        || !spec.edge_feed_mm_min.is_finite()
        || spec.nominal_d_mm <= 0.0
        || spec.tool_d_mm <= 0.0
        || spec.pitch_mm <= 0.0
        || spec.edge_feed_mm_min <= 0.0
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "thread mill diameters, pitch, and feed must be finite and > 0",
        });
    }
    if spec.internal && spec.tool_d_mm >= spec.nominal_d_mm {
        return Err(CamError::InvalidTool {
            field: "tool_d_mm",
            reason: "internal thread mill must be smaller than nominal diameter",
        });
    }
    if spec.z_top <= spec.z_bottom || spec.safe_z <= spec.z_top {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "must satisfy z_bottom < z_top < safe_z",
        });
    }
    let r_prog = if spec.internal {
        0.5 * (spec.nominal_d_mm - spec.tool_d_mm)
    } else {
        0.5 * (spec.nominal_d_mm + spec.tool_d_mm)
    };
    let r_lead = 0.5 * r_prog;
    let feed_ratio = if spec.internal {
        (spec.nominal_d_mm - spec.tool_d_mm) / spec.nominal_d_mm
    } else {
        (spec.nominal_d_mm + spec.tool_d_mm) / spec.nominal_d_mm
    };
    let f_center = (spec.edge_feed_mm_min * feed_ratio).max(1.0);
    let raw_turns = ((spec.z_top - spec.z_bottom) / spec.pitch_mm).ceil().clamp(1.0, 200.0);
    let mut turns = 1_u32;
    while turns < 200 && f64::from(turns) < raw_turns {
        turns = turns.saturating_add(1);
    }
    let xc = spec.center_xy[0];
    let yc = spec.center_xy[1];
    let mut moves = Vec::new();
    let mut gcode = String::new();
    let _w = writeln!(
        gcode,
        "(OP: {op_name} THREAD MILL D{:.2} P{:.2} RPROG={:.3} FCTR={:.1})\nT{:02} M06\nS{:.0} M03\nG00 X{xc:.3} Y{yc:.3} Z{:.3}\nG01 Z{:.3} F{:.1}",
        spec.nominal_d_mm,
        spec.pitch_mm,
        r_prog,
        f_center,
        spec.tool_number,
        spec.spindle_rpm,
        spec.safe_z,
        spec.z_bottom,
        f_center * 0.5
    );
    moves.push(Move::Rapid { to: Vec3::new(xc, yc, spec.safe_z) });
    moves.push(Move::Linear { to: Vec3::new(xc, yc, spec.z_bottom), feed_mm_min: f_center * 0.5 });
    let entry_x = xc - r_prog;
    let _w = writeln!(
        gcode,
        "G41 D{:02} G03 X{entry_x:.3} Y{yc:.3} I-{r_lead:.3} J0.000 F{f_center:.1}",
        spec.tool_number
    );
    moves.push(Move::ArcCcw {
        to: Vec3::new(entry_x, yc, spec.z_bottom),
        center_offset_xy: [-r_lead, 0.0],
        feed_mm_min: f_center,
    });
    let mut z = spec.z_bottom;
    for _ in 0..turns {
        z += spec.pitch_mm;
        let _w = writeln!(
            gcode,
            "G03 X{entry_x:.3} Y{yc:.3} Z{z:.3} I{r_prog:.3} J0.000 F{f_center:.1}"
        );
        moves.push(Move::ArcCcw {
            to: Vec3::new(entry_x, yc, z),
            center_offset_xy: [r_prog, 0.0],
            feed_mm_min: f_center,
        });
    }
    if spec.spring_pass {
        let _w = writeln!(
            gcode,
            "(SPRING PASS)\nG03 X{entry_x:.3} Y{yc:.3} Z{z:.3} I{r_prog:.3} J0.000 F{f_center:.1}"
        );
        moves.push(Move::ArcCcw {
            to: Vec3::new(entry_x, yc, z),
            center_offset_xy: [r_prog, 0.0],
            feed_mm_min: f_center,
        });
    }
    let _w = writeln!(
        gcode,
        "G40 G03 X{xc:.3} Y{yc:.3} I{r_lead:.3} J0.000 F{f_center:.1}\nG00 Z{:.3}",
        spec.safe_z
    );
    moves.push(Move::ArcCcw {
        to: Vec3::new(xc, yc, z),
        center_offset_xy: [r_lead, 0.0],
        feed_mm_min: f_center,
    });
    moves.push(Move::Rapid { to: Vec3::new(xc, yc, spec.safe_z) });
    Ok(ThreadMillOutcome {
        programmed_radius_mm: r_prog,
        lead_radius_mm: r_lead,
        center_feed_mm_min: f_center,
        turns,
        operation: Operation {
            name: op_name,
            tool_number: spec.tool_number,
            spindle_rpm: spec.spindle_rpm,
            safe_z: spec.safe_z,
            moves,
        },
        gcode,
    })
}
