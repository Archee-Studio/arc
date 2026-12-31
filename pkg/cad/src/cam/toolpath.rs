use core::f64::consts::PI;

use arc_kernel::geom::{Aabb3, Vec3};

use crate::cam::error::CamError;
use crate::cam::model::{CuttingParams, StockBox, Tool};

pub(crate) const MAX_PLAN_STEPS: usize = 50_000;
pub(crate) const COORD_EPS: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    Rapid {
        to: Vec3,
    },
    Linear {
        to: Vec3,
        feed_mm_min: f64,
    },
    ArcCw {
        to: Vec3,
        center_offset_xy: [f64; 2],
        feed_mm_min: f64,
    },
    ArcCcw {
        to: Vec3,
        center_offset_xy: [f64; 2],
        feed_mm_min: f64,
    },
    Drill {
        xy: [f64; 2],
        r_plane_z: f64,
        depth_z: f64,
        peck_depth_mm: Option<f64>,
        feed_mm_min: f64,
    },
    Tap {
        xy: [f64; 2],
        r_plane_z: f64,
        depth_z: f64,
        pitch_mm: f64,
        spindle_rpm: f64,
        feed_mm_min: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub name: String,
    pub tool_number: u16,
    pub spindle_rpm: f64,
    pub safe_z: f64,
    pub moves: Vec<Move>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toolpath {
    pub program_name: String,
    pub version: String,
    pub safe_z: f64,
    pub operations: Vec<Operation>,
}

impl Toolpath {
    pub fn new(
        program_name: impl Into<String>,
        safe_z: f64,
        operations: Vec<Operation>,
    ) -> Result<Self, CamError> {
        let name = program_name.into();
        if name.is_empty() {
            return Err(CamError::InvalidToolpath { reason: "program_name must not be empty" });
        }
        if !safe_z.is_finite() {
            return Err(CamError::InvalidToolpath { reason: "safe_z must be finite" });
        }
        if operations.is_empty() {
            return Err(CamError::EmptyToolpath);
        }
        Ok(Self {
            program_name: name,
            version: "0.1.0".to_owned(),
            safe_z,
            operations,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceMillSpec {
    pub stock: StockBox,
    pub tool: Tool,
    pub params: CuttingParams,
    pub stepover_mm: f64,
    pub stepdown_mm: f64,
    pub safe_z: f64,
    pub lead_in_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContourSliceSpec {
    pub z_top: f64,
    pub z_bottom: f64,
    pub stepdown_mm: f64,
    pub stock_offset_mm: f64,
    pub corner_radius_mm: f64,
    pub safe_z: f64,
    pub tool: Tool,
    pub params: CuttingParams,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PocketSpec {
    pub bounds: Aabb3,
    pub z_top: f64,
    pub z_bottom: f64,
    pub stepover_mm: f64,
    pub stepdown_mm: f64,
    pub safe_z: f64,
    pub tool: Tool,
    pub params: CuttingParams,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltCircleSpec {
    pub center_xy: [f64; 2],
    pub pcd_mm: f64,
    pub hole_count: u16,
    pub start_angle_rad: f64,
    pub r_plane_z: f64,
    pub depth_z: f64,
    pub peck_depth_mm: Option<f64>,
    pub safe_z: f64,
    pub tool: Tool,
    pub params: CuttingParams,
}

pub fn build_z_levels(z_top: f64, z_bottom: f64, stepdown_mm: f64, op_name: &str) -> Result<Vec<f64>, CamError> {
    if !z_top.is_finite() || !z_bottom.is_finite() || z_top <= z_bottom {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason: "z_top must be strictly greater than z_bottom",
        });
    }
    if !stepdown_mm.is_finite() || stepdown_mm <= 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason: "stepdown_mm must be finite and > 0",
        });
    }
    let mut levels = Vec::new();
    let mut z = z_top;
    loop {
        if levels.len() >= MAX_PLAN_STEPS {
            return Err(CamError::TooManySteps { count: levels.len(), limit: MAX_PLAN_STEPS });
        }
        let next = z - stepdown_mm;
        if next <= z_bottom + COORD_EPS {
            levels.push(z_bottom);
            break;
        }
        levels.push(next);
        z = next;
    }
    Ok(levels)
}

pub fn plan_face_milling(name: impl Into<String>, spec: FaceMillSpec) -> Result<Operation, CamError> {
    let op_name = name.into();
    let top_z = spec.stock.stock_top_z();
    let target_z = spec.stock.part_top_z();
    if !spec.safe_z.is_finite() || spec.safe_z <= top_z {
        return Err(CamError::ClearanceViolation {
            operation: op_name,
            safe_z: spec.safe_z,
            stock_top_z: top_z,
        });
    }
    if !spec.stepover_mm.is_finite()
        || spec.stepover_mm <= 0.0
        || spec.stepover_mm > spec.tool.diameter_mm
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepover_mm must be in (0, tool.diameter_mm]",
        });
    }
    if !spec.stepdown_mm.is_finite()
        || spec.stepdown_mm <= 0.0
        || spec.stepdown_mm > spec.tool.flute_length_mm
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepdown_mm must be in (0, tool.flute_length_mm]",
        });
    }
    if !spec.lead_in_mm.is_finite() || spec.lead_in_mm < 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "lead_in_mm must be finite and >= 0",
        });
    }

    let z_levels = build_z_levels(top_z, target_z, spec.stepdown_mm, &op_name)?;
    let tool_r = spec.tool.radius_mm();
    let x_start = spec.stock.stock_bounds.min.x - tool_r - spec.lead_in_mm;
    let x_end = spec.stock.stock_bounds.max.x + tool_r + spec.lead_in_mm;
    let y_min = spec.stock.stock_bounds.min.y;
    let y_max = spec.stock.stock_bounds.max.y;

    let mut y_passes = Vec::new();
    let mut y = y_min + (0.5 * spec.stepover_mm).min(y_max - y_min);
    while y < y_max - COORD_EPS {
        if y_passes.len() >= MAX_PLAN_STEPS {
            return Err(CamError::TooManySteps { count: y_passes.len(), limit: MAX_PLAN_STEPS });
        }
        y_passes.push(y);
        y += spec.stepover_mm;
    }
    y_passes.push(y_max);

    let mut moves = Vec::new();
    for z in z_levels {
        let Some(&first_y) = y_passes.first() else {
            break;
        };
        moves.push(Move::Rapid { to: Vec3::new(x_start, first_y, spec.safe_z) });
        moves.push(Move::Linear {
            to: Vec3::new(x_start, first_y, z),
            feed_mm_min: spec.params.plunge_feed_mm_min,
        });
        for (idx, &py) in y_passes.iter().enumerate() {
            let forward = idx % 2 == 0;
            let (xs, xe) = if forward { (x_start, x_end) } else { (x_end, x_start) };
            if idx > 0 {
                moves.push(Move::Linear {
                    to: Vec3::new(xs, py, z),
                    feed_mm_min: spec.params.feed_mm_min,
                });
            }
            moves.push(Move::Linear {
                to: Vec3::new(xe, py, z),
                feed_mm_min: spec.params.feed_mm_min,
            });
        }
        if let Some(last_move) = moves.last().copied() {
            let end_pt = move_end_xy(last_move);
            moves.push(Move::Rapid { to: Vec3::new(end_pt[0], end_pt[1], spec.safe_z) });
        }
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}

fn move_end_xy(m: Move) -> [f64; 2] {
    match m {
        Move::Rapid { to }
        | Move::Linear { to, .. }
        | Move::ArcCw { to, .. }
        | Move::ArcCcw { to, .. } => [to.x, to.y],
        Move::Drill { xy, .. } | Move::Tap { xy, .. } => xy,
    }
}

pub fn plan_bolt_circle_drilling(
    name: impl Into<String>,
    spec: BoltCircleSpec,
) -> Result<Operation, CamError> {
    let op_name = name.into();
    if spec.hole_count == 0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "hole_count must be >= 1",
        });
    }
    if !spec.center_xy[0].is_finite() || !spec.center_xy[1].is_finite() {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "center_xy must be finite",
        });
    }
    if !spec.pcd_mm.is_finite() || spec.pcd_mm <= 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "pcd_mm must be finite and > 0",
        });
    }
    if !spec.start_angle_rad.is_finite() {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "start_angle_rad must be finite",
        });
    }
    if !spec.r_plane_z.is_finite()
        || !spec.depth_z.is_finite()
        || !spec.safe_z.is_finite()
        || spec.depth_z >= spec.r_plane_z
        || spec.r_plane_z >= spec.safe_z
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "must satisfy depth_z < r_plane_z < safe_z",
        });
    }
    let hole_depth = spec.r_plane_z - spec.depth_z;
    if hole_depth > spec.tool.flute_length_mm {
        return Err(CamError::FluteDepthExceeded {
            operation: op_name,
            move_index: 0,
            depth_mm: hole_depth,
            flute_length_mm: spec.tool.flute_length_mm,
        });
    }
    if let Some(q) = spec.peck_depth_mm
        && (!q.is_finite() || q <= 0.0)
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "peck_depth_mm must be finite and > 0",
        });
    }

    let radius = 0.5 * spec.pcd_mm;
    let count_f64 = f64::from(spec.hole_count);
    let mut moves = Vec::with_capacity(usize::from(spec.hole_count));
    for idx in 0..spec.hole_count {
        let angle = spec.start_angle_rad + (2.0 * PI * f64::from(idx)) / count_f64;
        let (sin_a, cos_a) = angle.sin_cos();
        let x = spec.center_xy[0] + radius * cos_a;
        let y = spec.center_xy[1] + radius * sin_a;
        moves.push(Move::Drill {
            xy: [x, y],
            r_plane_z: spec.r_plane_z,
            depth_z: spec.depth_z,
            peck_depth_mm: spec.peck_depth_mm,
            feed_mm_min: spec.params.plunge_feed_mm_min,
        });
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}
