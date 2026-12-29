pub mod flat_pattern;
pub mod nesting;
pub mod sheet_metal;
pub mod trochoidal;
mod error;
mod gcode;
mod model;
mod slice_pocket;
mod toolpath;
mod verify;

pub use error::CamError;
pub use gcode::{EmittedProgram, GCODE_DIGEST_DOMAIN, emit_gcode, write_program};
pub use model::{
    Allowance, CuttingParams, MaterialCuttingSpec, StockBox, Tool, ToolKind, solve_cutting_params,
};
pub use sheet_metal::{
    BendFlange, BendLine, FlangeLeg, FlatPattern, SheetMetalSpec, bend_allowance, bend_deduction,
    build_single_bend_mesh, extrude_profile_drafted, unfold_flange_chain,
};
pub use slice_pocket::{plan_rectangular_pocket, plan_z_level_contour, slice_mesh_profile_xy};
pub use toolpath::{
    BoltCircleSpec, ContourSliceSpec, FaceMillSpec, Move, Operation, PocketSpec, Toolpath,
    build_z_levels, plan_bolt_circle_drilling, plan_face_milling,
};
pub use verify::{VerifyOptions, VerifyReport, verify_toolpath};

#[cfg(test)]
mod tests;
