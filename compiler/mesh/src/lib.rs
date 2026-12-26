mod brep;
mod iges;
mod inertia;
mod loft;
pub mod manifold_lbvh;
mod plain;
mod proof;
mod refine;
mod skin;
mod step;
mod surface;
mod sweep;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
mod threemf;
mod wavefront;
mod whole;

pub use brep::{Brep, Edge, Face, Line, Shell, brep};
pub use iges::{
    BrepStats, FormatCheckError, IgesStats, iges, occt_brep, verify_iges_80col, verify_occt_brep,
};
pub use inertia::{InertiaTensor, MassProps, combine_mass_props, gravity_torque, skin_of};
pub use loft::{Loft, multi_loft_patch, multi_loft_skin, shell_loft_skin};
pub use plain::{glb, gltf, stl};
pub use proof::{
    ExportFormat, ExportIssue, ExportProof, MESH_AREA_EPS_MM2, MESH_WELD_EPS_MM, MeshIssue,
    MeshProof, prove_mesh_watertight, verify_glb_bytes, verify_step_bytes, verify_stl_bytes,
};
pub use skin::{Detail, Skin, skin};
pub use step::{
    AP242_SCHEMA, PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind, StepError,
    loft_step, parse_step_pmi, step, step_ap242,
};
pub use surface::{BsplinePatch, RingWrap, Surface};
pub use sweep::sweep_skin;
pub use threemf::{ThreemfError, threemf, verify_threemf_bytes};
pub use wavefront::{
    WavefrontIssue, WavefrontProof, mtl, obj, threemf_content_types_xml, threemf_model_xml,
    threemf_rels_xml, verify_obj_str, verify_threemf_model_xml,
};
pub use whole::{Broken, Weight, shaped, shared, weigh, whole};

pub const FINE: Detail = Detail {
    sag: 0.02,
    fair: false,
};
