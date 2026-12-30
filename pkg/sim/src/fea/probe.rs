use arc_sys::format::{Carries, Format, Found, Read};
use arc_sys::fs::Fs;

use super::ansys::lift_ansys_cdb;
use super::error::CaeError;
use super::gmsh::lift_gmsh_msh41;
use super::model::{CaeMesh, LiftReport};
use super::nastran::lift_nastran_bdf;
use super::vtk::lift_vtk_legacy;

type Lift = fn(&str) -> Result<(CaeMesh, LiftReport), CaeError>;

const ROWS: [(Format, Lift); 4] = [
    (mesh("msh", is_gmsh, |bytes| found(bytes, lift_gmsh_msh41)), lift_gmsh_msh41),
    (mesh("vtk", is_vtk, |bytes| found(bytes, lift_vtk_legacy)), lift_vtk_legacy),
    (mesh("cdb", is_ansys, |bytes| found(bytes, lift_ansys_cdb)), lift_ansys_cdb),
    (mesh("bdf", is_nastran, |bytes| found(bytes, lift_nastran_bdf)), lift_nastran_bdf),
];

pub const FORMATS: [Format; 4] = {
    let [(msh, _), (vtk, _), (cdb, _), (bdf, _)] = ROWS;
    [msh, vtk, cdb, bdf]
};

const fn mesh(name: &'static str, known: fn(&[u8]) -> bool, read: Read) -> Format {
    Format {
        name,
        endings: &[],
        settings: &[],
        carries: Carries::Mesh,
        without: "",
        known,
        write: None,
        read: Some(read),
    }
}

fn said(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap_or("").trim_start()
}

fn is_gmsh(bytes: &[u8]) -> bool {
    said(bytes).starts_with("$MeshFormat")
}

fn is_vtk(bytes: &[u8]) -> bool {
    said(bytes).starts_with("# vtk DataFile Version")
}

fn is_ansys(bytes: &[u8]) -> bool {
    said(bytes).contains("NBLOCK") && said(bytes).contains("EBLOCK")
}

fn is_nastran(bytes: &[u8]) -> bool {
    let upper = said(bytes).to_ascii_uppercase();
    upper.contains("BEGIN BULK") && upper.contains("ENDDATA")
}

fn found(bytes: &[u8], lift: Lift) -> Result<Found, String> {
    let (mesh, _) = lift(said(bytes)).map_err(|err| err.to_string())?;
    Ok(Found {
        count: mesh.nodes.len().saturating_add(mesh.elements.len()),
        summary: format!("nodes={}, elements={}", mesh.nodes.len(), mesh.elements.len()),
        ..Found::default()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaeProbe {
    pub format: &'static str,
    pub digest_hex: String,
    pub byte_len: usize,
    pub report: LiftReport,
}

#[must_use]
pub fn digest_bytes(bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    let _updated = hasher.update(b"arc.cae.0.1.0\0");
    let _updated2 = hasher.update(bytes);
    hasher.finalize().to_hex().to_string()
}

pub fn probe_bytes(bytes: &[u8]) -> Result<(CaeProbe, CaeMesh), CaeError> {
    if bytes.is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let known = ROWS.iter().find(|(row, _)| (row.known)(bytes));
    let (row, lift) = known.ok_or(CaeError::UnknownFormat)?;
    let (mesh, report) = lift(said(bytes))?;
    let probe = CaeProbe {
        format: row.name,
        digest_hex: digest_bytes(bytes),
        byte_len: bytes.len(),
        report,
    };
    Ok((probe, mesh))
}

pub fn read_mesh_from_fs<F: Fs>(
    fs: &F,
    path: &str,
) -> Result<(CaeProbe, CaeMesh), CaeError> {
    let bytes = fs.read(path)?;
    probe_bytes(&bytes)
}
