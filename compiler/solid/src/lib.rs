mod assy;
mod body;
pub mod csg_opt;
mod curve;
mod kind;
mod loft;
pub mod nurbs;
mod outline;
mod proof;
mod route;
mod shade;
mod shape;
mod sheet;
pub mod sheet_metal;
mod slice;
mod split;
mod sweep;
pub mod topo_name;
mod trace;
mod vector;

pub use assy::{
    AccessFinding, AccessIssue, AccessReport, AssyPart, BearingAccess, DEFAULT_KINEMATIC_SAMPLES,
    DEFAULT_SCORING_TOL_MM, DEFAULT_WRENCH_RADIAL_FACTOR, DisassemblyIssue, DisassemblyReport,
    DisassemblyStep, FastenerAccess, KinematicHit, KinematicIssue, KinematicReport,
    MAX_KINEMATIC_SAMPLES, Motion, MountPlan, MountedPart, Obstacle, RemoveDir, ShaftJournal,
    ShaftStepFinding, ShaftStepIssue, ShaftStepReport, SlideEnd, SweptPart, prove_disassembly,
    prove_journal_monotonicity, prove_kinematic_sweep, prove_tool_access,
};
pub use body::{Body, Leaf, Near, Trim, leaves_disjoint, overlap, touch};
pub use curve::Curve;
pub use kind::{FeatureKind, TaggedCurve, compact_kinds};
pub use loft::{
    LoftError, LoftSection, LoftSpec, ShellSpec, offset_outline_inward, sample_closed_outline,
    shell_body, shell_loft_spec, shell_outline_body,
};
pub use outline::{Edge, Outline, Point, Vertex};
pub use proof::{
    CAST_IRON_MIN_WALL_MM, CastIssue, CastReport, DEFAULT_HOT_SPOT_RATIO, DEFAULT_MAX_TILT_DEG,
    HEAVY_ASSEMBLY_KG, HotSpot, InertiaTensor, LiftingIssue, LiftingReport, ManifoldIssue,
    ManifoldReport, MassPart, SumpIssue, SumpReport, SumpSpec, WallSample, prove_castability,
    prove_lifting, prove_lifting_default, prove_manifold, prove_sump, prove_sump_with_spec,
};
pub use route::{RouteError, RouteRequest, RouteResult, route, segment_aabb_dist};
pub use shade::{Last, Shade};
pub use shape::Shape;
pub use sheet::{
    FlatPattern, SheetBend, SheetBendLine, SheetError, SheetLeg, SheetMaterial, SheetPart,
    SheetReliefNotch,
};
pub use slice::slice;
pub use split::{DraftClearance, MoldHalf, PartingSplit, SplitError, SplitHalf};
pub use sweep::{BishopFrame, ProfileLoops, Spine, SpineSeg, SweepError, SweepProfile, SweepSpec};
pub use trace::{fit, seams};
pub use vector::{Box3, Pose, V3};

pub const NEAR: f64 = 1e-6;
