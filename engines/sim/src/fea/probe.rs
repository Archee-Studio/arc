use arc_sys::fs::Fs;

use super::ansys::{emit_ansys_cdb, lift_ansys_cdb};
use super::error::CaeError;
use super::gmsh::{emit_gmsh_msh41, lift_gmsh_msh41};
use super::model::{CaeMesh, LiftReport};
use super::nastran::{emit_nastran_bdf, lift_nastran_bdf};
use super::vtk::{emit_vtk_legacy, lift_vtk_legacy};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaeFormat {
    GmshMsh41,
    NastranBdf,
    AnsysCdb,
    VtkLegacy,
}

impl CaeFormat {
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::GmshMsh41 => "msh",
            Self::NastranBdf => "bdf",
            Self::AnsysCdb => "cdb",
            Self::VtkLegacy => "vtk",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaeProbe {
    pub format: CaeFormat,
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

pub fn detect_format(bytes: &[u8]) -> Result<CaeFormat, CaeError> {
    if bytes.is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let text = std::str::from_utf8(bytes).map_err(|err| CaeError::InvalidFormat {
        line: 1,
        detail: format!("non-utf8 cae payload: {err}"),
    })?;
    let trimmed = text.trim_start();
    if trimmed.starts_with("$MeshFormat") {
        return Ok(CaeFormat::GmshMsh41);
    }
    if trimmed.starts_with("# vtk DataFile Version") {
        return Ok(CaeFormat::VtkLegacy);
    }
    if trimmed.contains("NBLOCK") && trimmed.contains("EBLOCK") {
        return Ok(CaeFormat::AnsysCdb);
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("BEGIN BULK") && upper.contains("ENDDATA") {
        return Ok(CaeFormat::NastranBdf);
    }
    Err(CaeError::UnknownFormat)
}

pub fn probe_bytes(bytes: &[u8]) -> Result<(CaeProbe, CaeMesh), CaeError> {
    let format = detect_format(bytes)?;
    let text = String::from_utf8(bytes.to_vec())?;
    let (mesh, report) = match format {
        CaeFormat::GmshMsh41 => lift_gmsh_msh41(&text)?,
        CaeFormat::NastranBdf => lift_nastran_bdf(&text)?,
        CaeFormat::AnsysCdb => lift_ansys_cdb(&text)?,
        CaeFormat::VtkLegacy => lift_vtk_legacy(&text)?,
    };
    let probe = CaeProbe {
        format,
        digest_hex: digest_bytes(bytes),
        byte_len: bytes.len(),
        report,
    };
    Ok((probe, mesh))
}

pub fn encode_mesh(
    mesh: &CaeMesh,
    format: CaeFormat,
    title: &str,
) -> Result<Vec<u8>, CaeError> {
    let text = match format {
        CaeFormat::GmshMsh41 => emit_gmsh_msh41(mesh)?,
        CaeFormat::NastranBdf => emit_nastran_bdf(mesh)?,
        CaeFormat::AnsysCdb => emit_ansys_cdb(mesh)?,
        CaeFormat::VtkLegacy => emit_vtk_legacy(mesh, title)?,
    };
    Ok(text.into_bytes())
}

pub fn write_mesh_to_fs<F: Fs>(
    fs: &mut F,
    path: &str,
    mesh: &CaeMesh,
    format: CaeFormat,
    title: &str,
) -> Result<String, CaeError> {
    let bytes = encode_mesh(mesh, format, title)?;
    fs.write_atomic(path, &bytes)?;
    Ok(digest_bytes(&bytes))
}

pub fn read_mesh_from_fs<F: Fs>(
    fs: &F,
    path: &str,
) -> Result<(CaeProbe, CaeMesh), CaeError> {
    let bytes = fs.read(path)?;
    probe_bytes(&bytes)
}
