mod check;
mod error;
mod guid;
mod ifc_emit;
mod ifc_looks;
mod model;

pub const VERSION: &str = "0.1.0";

pub use check::{
    AxialCheck, ClashFinding, DEFAULT_CLASH_TOL_M, DEFAULT_GAMMA_M, NORM_EC3_AXIAL,
    NORM_TCVN_SLENDERNESS, QuantityTakeoff, SlendernessCheck, StructuralReport, compute_quantities,
    detect_clashes, min_clearance_to_other, verify_axial, verify_model, verify_slenderness,
};
pub use error::BimError;
pub use guid::{
    IFC_GUID_DOMAIN, IFC_GUID_LEN, derive_element_topo, derive_ifc_guid, encode_ifc_guid,
    validate_ifc_guid,
};
pub use ifc_emit::{GENERATOR_NAME, IFC_SCHEMA_VERSION, IfcArtifact, emit_ifc4, write_ifc4};
pub use ifc_looks::{IfcLooksReport, looks_ifc4};
pub use model::{
    Building, BuildingModel, CrossSection, ElementKind, ElementSpec, MaterialGrade, Site, Storey,
    StructuralElement,
};
