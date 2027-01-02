pub mod cast_proof;
pub mod chamfer;
pub mod chatter;
pub mod classify;
pub mod dexel;
pub mod dexel_eval;
pub mod flat_pattern;
pub mod holder;
pub mod mill;
pub mod physics;
pub mod sheet_metal;
pub mod thread_mill;
pub mod turn;
mod check;
mod error;
mod gcode;
mod model;
mod slice_pocket;
mod toolpath;

pub use error::CamError;
pub use gcode::{
    EmittedProgram, GCODE_DIGEST_DOMAIN, emit_gcode, emit_gcode_with_notes, write_program,
};
pub use model::{
    Allowance, CuttingParams, MaterialCuttingSpec, StockBox, Tool, ToolKind, solve_cutting_params,
    solve_cutting_params_kienzle,
};
pub use sheet_metal::{
    BendFlange, BendLine, FlangeLeg, FlatPattern, SheetMetalSpec, bend_allowance, bend_deduction,
    build_single_bend_mesh, extrude_profile_drafted, flat_flange_chain,
};
pub use slice_pocket::{
    plan_rectangular_pocket, plan_z_level_contour, slice_mesh_contours_xy, slice_mesh_profile_xy,
};
pub use toolpath::{
    BoltCircleSpec, ContourSliceSpec, FaceMillSpec, Move, Operation, PocketSpec, Toolpath,
    build_z_levels, plan_bolt_circle_drilling, plan_face_milling,
};
pub use check::{CheckOptions, CheckReport, check_toolpath};

#[cfg(test)]
mod tests;
