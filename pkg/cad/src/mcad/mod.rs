mod bom {
    pub(crate) mod model;
    pub(crate) mod rollup;
}
pub mod check {
    pub mod cast_proof;
    pub mod reach;
}
pub mod dfm;
mod error;
mod formats;
mod glb;
mod iges {
    pub(crate) mod emit;
    pub(crate) mod look;
}
pub mod involute_tooth;
mod material;
mod mesh_io;
mod num;
mod pmi {
    pub(crate) mod bundle;
    pub mod diff;
    pub(crate) mod step;
}
pub mod serviceability;
mod step;
mod usd;

pub const CODEC_VERSION: &str = "0.1.0";
pub const GENERATOR: &str = "arc-mcad 0.1.0";
pub const STEP_SCHEMA_AP242: &str = "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF";
pub const AIR_FORMAT_SEMVER: (u16, u16, u16) = arc_compiler::air::FORMAT_SEMVER;

#[must_use]
pub fn air_format_string() -> String {
    let (major, minor, patch) = AIR_FORMAT_SEMVER;
    format!("{major}.{minor}.{patch}")
}

pub use bom::model::{BomLine, BomPart, BomRollup, InertiaTensor, MaterialSpec};
pub use bom::rollup::{format_bom_csv, rollup_bom};
pub use check::{cast_proof, reach};
pub use check::cast_proof::{
    audit_wall_thickness, compute_volume_below_plane, CastProcess, FillVolumeReport,
    WallAuditReport, WallThicknessSpec,
};
pub use check::reach::{
    check_tool_reach, FastenerSize, ToolAccessQuery, ToolAccessReport, ToolKind,
    ISO_FASTENER_CATALOG,
};
pub use dfm::{
    ALUMINUM_CTE_PER_K, BearingThermalInput, BearingThermalReport, BucklingRegime,
    CAST_IRON_CTE_PER_K, ColumnBucklingInput, ColumnBucklingReport, DfmError, EndFixity,
    HousingMaterial, InterferenceFitInput, InterferenceFitReport, MarinFactors, ParentMaterial,
    STEEL_CTE_PER_K, ShaftFatigueInput, ShaftFatigueReport, ThreadEngagementInput,
    ThreadEngagementReport, check_bearing_thermal_expansion, check_euler_johnson_buckling,
    check_interference_fit, check_shaft_fatigue_goodman, check_thread_engagement,
};
pub use error::{BomError, GltfError, McadError, StepError};
pub use formats::FORMATS;
pub use glb::anim::{
    build_cutaway_clip, build_explode_clip, build_motion_clip, build_radial_explode_clip,
    build_spin_track, AnimChannelKind, AnimClip, AnimTrack, RawJointTrack,
};
pub use glb::codec::{
    encode_glb, validate_glb, GlbHeader, GlbSummary, GLB_CHUNK_BIN, GLB_CHUNK_HEADER_SIZE,
    GLB_CHUNK_JSON, GLB_HEADER_SIZE, GLB_MAGIC, GLB_VERSION,
};
pub use glb::container::encode_glb_to_gltf_embedded;
pub use glb::read::{
    encode_gltf_as_glb, read_gltf, read_gltf_with_resolver, GltfDocument, GltfMaterial, GltfNode,
    GltfPrimitive,
};
pub use glb::scene::{
    encode_glb_rich_scene, encode_glb_scene, GlbExtraVal, GlbNodePart, RichGlbNodePart,
};
pub use iges::emit::emit_iges;
pub use iges::look::{look_iges, IgesSummary};
pub use material::{PbrMaterial, SurfaceFinish};
pub use mesh_io::obj::encode_obj;
pub use mesh_io::scan::{emit_ply_ascii, emit_xyz, lift_ply_ascii, parse_xyz, PlyInspection, XyzStats};
pub use mesh_io::solids::{
    emit_step_solids, encode_glb_rich_solids, encode_glb_solids, encode_stl_solids,
    skin_to_trimesh, skins, NamedSkin, RichSolidPart, Stated,
};
pub use mesh_io::stl::{encode_stl_binary, STL_HEADER_SIZE, STL_TRIANGLE_BYTES};
pub use mesh_io::threemf::{emit_3mf_model, parse_3mf_model, ThreeMfModel};
pub use num::{
    f64_to_f32_finite, mesh_blake3_digest, mesh_blake3_geometry_digest, normalize_f32,
    normalize_f64, normalize_f64_zero,
};
pub use pmi::bundle::{
    validate_pmi, PmiBundle, PmiDatum, PmiDimension, PmiGdt, PmiGdtKind, PmiModifier,
    PmiSurfaceFinish, PmiTolerance,
};
pub use pmi::diff as pmi_diff;
pub use pmi::step::{emit_step_mesh_with_pmi, emit_step_with_pmi, import_step_pmi};
pub use step::emit::{emit_step_mesh, emit_step_solid};
pub use step::lift::{lift_step, look_step};
pub use step::model::{
    LiftReport, StepDocument, StepEntity, StepHeader, StepInspection, StepLiftResult,
};
pub use step::parse::parse_step;
pub use step::read::{read_step, StepReadPart, StepReadResult, StepSurfaceCounts};
pub use usd::{
    encode_usda, encode_usda_scene, encode_usda_solids, looks_usda, looks_usdc, parse_usda,
    parse_usdc_header, read_usd, read_usdc, UsdDocument, UsdError, UsdMesh, UsdMeshPart, UsdNode,
    UsdStageMeta, UsdUpAxis, UsdcHeader, UsdcSection,
};
