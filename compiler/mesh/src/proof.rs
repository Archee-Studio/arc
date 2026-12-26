mod export;
mod mesh;

#[cfg(test)]
pub(crate) use export::verify_gltf_bytes;
pub use export::{
    ExportFormat, ExportIssue, ExportProof, verify_glb_bytes, verify_step_bytes, verify_stl_bytes,
};
pub use mesh::{MESH_AREA_EPS_MM2, MESH_WELD_EPS_MM, MeshIssue, MeshProof, prove_mesh_watertight};

#[cfg(test)]
#[path = "proof.test.rs"]
mod tests;
