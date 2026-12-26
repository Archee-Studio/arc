mod ask;
mod body;
mod change;
mod cli;
mod conflict;
mod cost;
mod engine;
mod failure;
mod folder;
mod gap;
mod help;
mod lift;
mod lsp;
mod pool;
mod show;
mod strength;
mod suggest;
mod train;
mod tune;
mod verify;

pub use arc_cad::{Crop, P2};
pub use arc_circuit::{
    EnclosureOpts, PcbEdge, PcbError, PcbKeepout, PcbMountHole, PcbPort, PcbSide, PcbSpec,
    PcbThermalZone, board_summary, generate_enclosure_arcl, is_pcb_file, parse_kicad_pcb,
    parse_pcb_file, parse_pcb_json,
};
pub use arc_design::seal::{
    BreakingChange, BreakingReport, EnvelopeMm, ImpactReport, MergeConflict, MergeOutcome,
    PartImpact, PortKind, PortSignature, ProjectImpactReport, SealError, SealFile, SealReport,
    SealViolation, SemverImpact, classify_breaking, extract_port_signatures, seal_all, seal_parts,
    semantic_hash_part, semantic_hash_part_body, semantic_hashes, semantic_impact,
    semantic_impact_project, semantic_merge, verify_seals,
};
pub use arc_design::{
    Assumption, Check, Design, Fact, Ground, Holds, Node, Piece, Quantity, Value,
};
pub use arc_drawing::{Finding, Review, Sure};
pub use arc_lsp::serve as lsp;
pub use arc_model::{
    StepBounds, StepClash, StepError, StepFace, StepFaceKind, StepRef, check_step_bounds,
    clash_step_bodies, parse_step, project_step_silhouette_svg, step_preview_glb, step_to_markdown,
    transform_step_bounds,
};
pub use arc_prove::lean4;
pub use arc_prove::{
    BoundConflict, CertificateInput, ClashEntry, CornerReport, Interval, IntervalError, M6Summary,
    MAX_BOXES, MAX_CORNER_VARS, MarginEntry, ProofSummary, ProofVerdict, ProveConfig,
    SCHEMA_VERSION, StackBounds, StackTerm, VerificationCertificate, build_certificate,
    eval_corners, eval_corners_with_config, fit_interval, model_hash_for, prove_design,
    prove_design_source, prove_design_source_with_config, prove_design_with_config, prove_expr,
    prove_expr_with_config, sat_check, sha256_hex, tolerance_stack, verify_certificate_hash,
    write_certificate,
};
pub use arc_solid::{Outline, Pose, Shape, V3};
pub use arc_solve::{
    AdError, DEFAULT_TOL, Dual, IsoError, IsoSeries, MAX_ITERS, MathError, OptError, OptResult1D,
    OptResultNd, ParetoError, ceil_std, clamp, dominates, gradient, integrate_simpson, interp1d,
    interp2d, jacobian, lerp, minimize_bounded, minimize_nelder_mead_bounded, nearest,
    pareto_front, root_brent, series_values,
};
pub use arc_solve::{
    MIN_PASS_CPK, MIN_PASS_YIELD_PCT, StackContributor, StackSpec, StackupError, StackupReport,
    StackupSensitivity, run_stackup_mc,
};
pub use arc_syntax::{
    Basis, GdtFrame, GdtKind, MaterialModifier, Origin, PatchError, PatchOp, PatchedSource, Report,
    Source, SpanEdit, apply_patches, format, format_number, parse, revision_hash, valid_fit,
};
pub use ask::intent::{
    CalloutRationale, CriticalSurfaceSpec, DatumSpec, FunctionalSpec, MatingFitSpec,
    StandardProfile, extract_functional_spec,
};
pub use ask::needs::{
    NeedEntry, NeedStatus, Origin as NeedOrigin, SpecReport, SpecScope, VerifyMethod, check_needs,
    check_needs_all, check_needs_scoped, render_markdown,
};
pub use ask::note::Note;
pub use body::dynamics;
pub use body::kin::parallel;
pub use body::kin::{
    Chain, JointKind, KinError, Link, Mat3, Quat, RomCollision, Se3, add3, cross3, dot3, norm3,
    normalize3, scale3, sub3,
};
pub use change::{
    Area, Changed, Doubt, Edited, Limits, Look, SheetCheck, Verdict, sheet_change, sheet_edit,
    sheet_read,
};
#[cfg(feature = "coordinator")]
pub use change::{LiveSheet, SheetState};
pub use cli::run;
pub use cost::scorecard::{
    DesignScorecard, ParetoDriver, PartCategory, PartMetric, RegressionPolicy, RegressionReport,
    RegressionViolation, RegressionViolationKind, build_scorecard, compare_scorecards,
    render_regression_report, render_scorecard,
};
pub use engine::{ENGINE_HINTS, ENGINES};
pub use folder::deps::{DepError, DepRef, LockedDep, PackageId, Semver, SemverReq};
pub use folder::lock::{LOCK_FILE, LockDrift, LockError, LockedPack, LockedStandard, Lockfile};
pub use folder::manifest::{
    DEFAULT_EDITION, DEFAULT_ENTRY, DEFAULT_SPEC, Deliverable, DeliverableKind, MANIFEST_FILE,
    Manifest, ManifestError, PackRef, ProjectSpec, ShopSpec, StandardChoice, StandardSpec,
};
pub use folder::project::{
    FsStore, LoadedProject, MemoryStore, OverlayStore, ProjectError, RuleFile, SolveMode,
    SourceStore, is_std,
};
pub use folder::record::{Cause, Checked, Problem, Record};
pub use gap::unchecked::{Skip, Unchecked};
pub use help::guide::guide;
pub use help::search::{Entry, Group, entries};
pub use help::term::{Term, terms};
pub use lift::sheet_review;
pub use lsp::host;
pub use pool::init as init_pool;
pub use show::render::{
    Drawn, Form, JointSpec, SheetPng, SheetScene, SimError, SimPack, SrdfGroup, TwinError,
    TwinPart, box_inertia, build_sim_pack, build_sim_pack_from_chain, ifc_guid, ifc4_spf,
    joint_spec_to_kind, mjcf_xml, sheet_png, sheet_scene, sheet_svg, srdf_xml, urdf_xml,
    usda_scene, verify_ifc4_spf, verify_usda_scene, xml_escape,
};
pub use tune::diff::pmi::{
    PmiChange, PmiChangeKind, PmiDiffReport, diff_pmi, diff_pmi_paths, extract_pmi, load_pmi_path,
    render_pmi_json, render_pmi_text,
};
pub use tune::diff::{
    BomDelta, CheckDelta, FitBound, FitDelta, MachineDiff, MassDelta, NeedDelta, PartDelta,
    SizeDelta, diff_designs, diff_paths, render_markdown as render_diff_markdown,
    render_text as render_diff_text,
};
pub use tune::study::{Candidate, Column, Experiment, Parameter, StudyError, search_json};
pub use tune::thermal_coupled::{
    CoupledEnclosurePlan, DEFAULT_ENCLOSURE_DENSITY_KG_M3, EnclosureLoadSpec, ThermalCoupledError,
    size_coupled_enclosure, size_coupled_enclosure_with_density,
};
pub use verify::contract::{
    BoltCircle, CostDelta, EcoClassification, EcoEvaluation, EnvelopeMm as ContractEnvelopeMm,
    InterfaceContract, InterfaceViolation, MassBudgetKg, evaluate_eco_contract,
};

pub(crate) type Outcome = Result<(String, bool), String>;
