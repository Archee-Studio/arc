mod around;
pub mod blt;
mod call;
mod check;
mod contracts;
mod effects;
mod engine;
mod eval;
mod fit;
mod graph;
mod ground;
mod harness_route;
mod hints;
mod infer;
mod kind;
mod lever;
mod library;
mod lint;
mod manifest;
mod memo;
mod model;
mod moved;
mod number;
mod place;
mod profile;
pub mod seal;
mod share;
mod slope;
pub mod sparse_ad;
mod table;
mod tooth;
mod train;
mod value;
mod word;

pub use call::{FUNCTIONS, Function};
pub use check::explain;
pub use contracts::{
    AxialStopGap, ConservationReport, ContractFinding, ContractKind, ContractSeverity,
    HEAVY_MASS_KG, SpecContractReport, axial_stop_gap_to_machine_fix, balloon_fix_from_report,
    check_assembly_contracts, check_axial_stop_gaps, check_axial_stop_gaps_with_sources,
    check_conservation, check_disassembly_openings, check_hub_clamp, check_joint_visibility,
    check_lifting_points, check_split_line, check_uncut_hardware, check_wet_enclosure,
    evaluate_all, missing_balloon_fixes, verify_spec_contract, verify_spec_source,
};
pub use effects::{
    Capability, CheckRef, DischargedEffect, Effect, EffectReport, EffectTag, Provenance,
    StandardId, UnhandledEffect, check_refs_from_design, check_refs_from_file, discharge_design,
    discharge_effects, discharge_file, infer_effects, infer_effects_file, infer_effects_library,
};
pub use engine::{Answer, Engine, Fault, Finding, Scale, Sign, read};
pub use eval::{HINTS, Halt, Names, evaluate, parse_tol_fit};
pub use fit::{
    FitClass, FitError, FitKind, FitLimits, FitZone, MateClearance, ResolvedFit, StackResult,
    StackTerm, TypedFit, ZoneDeviationUm, fit_limits, it_width_um, limits_um, mate_fit, stack_1d,
};
pub use graph::{DepGraph, WaveError};
pub use ground::{Assumption, Ground};
pub use harness_route::{
    HarnessBundle, ObstacleBox, RoutedWire, WireSpec, awg_resistance_ohm_per_m,
    default_min_bend_r_mm, route_harness, route_wire, segment_intersects_box,
};
pub use hints::{
    CAD_HINTS, HintSpec, HintStatus, Rewrite, cad_hint_spec, deprecated_cad_hint,
    deprecation_message,
};
pub use infer::{
    DIRECTIONS, HoleConstraint, Inference, InferredFrom, InlineTestResult, MAX_HOLE_STEPS,
    MateClass, MateSpec, StackStep, ThroughHardware, ThroughPlan, along_to_view, around_offsets,
    classify_node, compute_stack_offsets, deep_merge_records, expand_corner_shorthand,
    facing_to_flip, grid_offsets, infer_design, infer_join_props, infer_mate_fits,
    mesh_center_distance, mirror_pose, narrow_hole_candidates, narrow_hole_smallest,
    resolve_export_chain, run_inline_tests, stack_chain_summary, through_plan, validate_direction,
};
pub use kind::{Bevel, KINDS, Kind, Path, Slot, Trace, bevel, edge, face, spot, trace, traces};
pub use lever::{Ask, Gap, Lever, Spot, Study, Tried, gap, margin};
pub use library::{
    Library, Loaded, Of, Parsed, Reader, Shelf, beside, bundled, bundled_parsed, const_is_exported,
    part_is_exported,
};
pub use lint::{LintCode, LintFinding, Severity, lint_file, lint_library};
pub use manifest::{
    Dependency, LOCK_FILE, LockDrift, LockedDependency, Lockfile, MANIFEST_FILE, Manifest,
    ManifestError, hash_dir_sha256, normalize_path,
};
pub use memo::{MemoStats, PartMemo};
pub use model::{
    Check, Design, Even, Fact, Node, Piece, Rim, Round, Seat, Seen, Shift, Survey, WorldFrame,
    attempt, attempt_with_memo, bodies, design, design_with_memo, survey, survey_with_memo,
};
pub use moved::{Moved, moved};
pub use number::{item_number, sheet_number};
pub use share::{Origin, Share, share};
pub use slope::Line;
pub use table::{Table, bundled_table, parse_table};
pub use train::{Spin, at_peak, columns, shafts};
pub use value::{Quantity, Value};
pub use word::{Hint, Holds, JOINS, SIDES, WORDS, Word, about, form, inputs, word};

pub fn line(items: &[Value], path: Path) -> Result<Vec<arc_solid::Edge>, String> {
    kind::line(items, path).map_err(|wrong| format!("{}; {}", wrong.message, wrong.fix))
}
