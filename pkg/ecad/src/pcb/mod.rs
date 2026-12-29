mod bundle;
mod drc;
mod drc_net;
mod error;
mod excellon;
mod geom2d;
mod gerber;
mod ipc2221;
mod ir;
mod kicad;
mod stackup;
mod units;

pub use bundle::{FabBundleManifest, FabFileEntry, emit_fab_bundle};
pub use drc::{DrcReport, DrcViolation, ViolationKind, check_drc};
pub use error::PcbError;
pub use excellon::emit_excellon;
pub use geom2d::{
    dist_point_to_polygon_edge, dist_point_to_segment, dist_segment_to_segment, point_in_polygon,
    round_scaled_i64, segments_intersect,
};
pub use gerber::{emit_copper_gerber, emit_outline_gerber};
pub use ipc2221::{
    IPC2221_EXPONENT_B, IPC2221_EXPONENT_C, IPC2221_K_EXTERNAL, IPC2221_K_INTERNAL,
    MILS_PER_OZ_COPPER, MM_PER_MIL, UM_PER_OZ_COPPER, copper_oz_to_mm, copper_oz_to_mils,
    copper_oz_to_um, ipc2221_max_current_a, ipc2221_min_clearance_mm, ipc2221_min_trace_width_mm,
    ipc2221_trace_area_sq_mils, microstrip_z0_ohm, microstrip_zdiff_ohm, norm_ref_annular_ring,
    norm_ref_clearance, norm_ref_layout, norm_ref_trace_width, stripline_z0_ohm,
    stripline_zdiff_ohm,
};
pub use ir::{
    Board, BoardOutline, Component, CopperLayer, DielectricLayer, DiffPair, DrcRules, LayerClass,
    Net, PCB_SCHEMA_VERSION, Pad, PadShape, Point2D, Stackup, TraceSegment, Via,
};
pub use kicad::emit_kicad_pcb;
pub use stackup::{
    BendCheckResult, BendMode, BoardConstruction, FlexLayer, FlexLayerKind, FlexZone,
    IPC2223_MIN_DYNAMIC_BEND_RATIO, IPC2223_MIN_MULTILAYER_BEND_RATIO,
    IPC2223_MIN_STATIC_BEND_RATIO, RigidFlexStackup, check_bend_radius,
    ipc2223_min_bend_radius_mm, ipc2223_min_bend_ratio, norm_ref_ipc2223_bend,
};
pub use units::{
    amps_quantity, check_dims, mm_quantity, quantity_to_mm, temp_rise_quantity, um_quantity,
    volts_quantity,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fixture;
