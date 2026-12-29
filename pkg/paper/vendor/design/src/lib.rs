mod around;
mod call;
mod check;
mod engine;
mod eval;
mod fit;
mod ground;
mod hints;
mod infer;
mod kind;
mod lever;
mod library;
pub mod lint;
pub mod manifest;
mod memo;
mod model;
mod moved;
mod place;
mod profile;
mod share;
mod slope;
mod tooth;
mod value;
mod word;

pub use call::{FUNCTIONS, Function};
pub use check::explain;
pub use engine::{Answer, Engine, Fault, Finding, Scale, Sign, read};
pub use eval::{HINTS, Halt, Names, evaluate, parse_tol_fit};
pub use fit::{
    FitClass, FitLimits, MateClearance, StackResult, StackTerm, fit_limits, it_width_um, limits_um,
    mate_fit, stack_1d,
};
pub use ground::{Assumption, Ground};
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
pub use memo::{MemoStats, PartMemo};
pub use model::{
    Check, Design, Even, Fact, Node, Piece, Round, Seat, Seen, Shift, Survey, WorldFrame, attempt,
    attempt_with_memo, bodies, design, design_with_memo, survey, survey_with_memo,
};
pub use moved::{Moved, moved};
pub use share::{Share, share};
pub use slope::Line;
pub use value::{Quantity, Value};
pub use word::{Hint, Holds, JOINS, SIDES, WORDS, Word, about, form, inputs, word};

pub fn line(items: &[Value], path: Path) -> Result<Vec<arc_solid::Edge>, String> {
    kind::line(items, path).map_err(|wrong| format!("{}; {}", wrong.message, wrong.fix))
}
