pub mod analysis;
pub mod error;
pub mod gcode;
pub mod geom;
pub mod grbl;
pub mod pocket;
mod post;

pub use self::analysis::{
    Analysis, AnalyzeParams, Coverage, Engagement, Slot, UncutPatch, analyze,
};
pub use self::error::CncError;
pub use self::gcode::{
    Gouge, GougeKind, LevelReport, StockViolation, VerifyProgram, VerifyReport, read_moves,
    verify_gcode,
};
pub use self::geom::{
    Circle, Hole, PassRing, Region, Ring, distance_to_ring, offset_ring, point_in_ring, signed_area,
};
pub use self::grbl::{GrblPost, post_grbl};
pub use self::pocket::{
    PocketParams, PocketPass, cleanup_runs, finish_step, pocket_passes, pocket_toolpath,
    rough_toolpath,
};
pub use self::post::fanuc::{FanucPost, post_fanuc};
pub use self::post::iso::{IsoPost, post_iso};
