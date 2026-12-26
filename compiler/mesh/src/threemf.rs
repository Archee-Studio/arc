use std::io::{Cursor, Read as _, Write as _};

use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::skin::Skin;
use crate::wavefront::{
    WavefrontProof, threemf_content_types_xml, threemf_model_xml, threemf_rels_xml,
    verify_threemf_model_xml,
};

const CONTENT_TYPES_PATH: &str = "[Content_Types].xml";
const RELS_PATH: &str = "_rels/.rels";
const MODEL_PATH: &str = "3D/3dmodel.model";

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ThreemfError {
    #[error("3MF archive cannot be written for empty mesh")]
    EmptyMesh,
    #[error("3MF archive error: {0}")]
    Zip(String),
    #[error("3MF archive missing required entry `{0}`")]
    MissingEntry(&'static str),
    #[error("3MF model XML failed verification: {0:?}")]
    InvalidModel(WavefrontProof),
}

pub fn threemf(parts: &[(String, Skin)]) -> Result<Vec<u8>, ThreemfError> {
    let mut skins = parts.iter().map(|(_, skin)| skin);
    if !skins.any(|skin| !skin.points.is_empty() && !skin.faces.is_empty()) {
        return Err(ThreemfError::EmptyMesh);
    }
    let failed = |err: &dyn std::fmt::Display| ThreemfError::Zip(err.to_string());
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in [
        (CONTENT_TYPES_PATH, threemf_content_types_xml()),
        (RELS_PATH, threemf_rels_xml()),
        (MODEL_PATH, &threemf_model_xml(parts)),
    ] {
        writer
            .start_file(name, options)
            .map_err(|err| failed(&err))?;
        writer
            .write_all(text.as_bytes())
            .map_err(|err| failed(&err))?;
    }
    let done = writer.finish().map_err(|err| failed(&err))?;
    Ok(done.into_inner())
}

pub fn verify_threemf_bytes(bytes: &[u8]) -> Result<WavefrontProof, ThreemfError> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|err| ThreemfError::Zip(err.to_string()))?;
    for required in [CONTENT_TYPES_PATH, RELS_PATH, MODEL_PATH] {
        if archive.by_name(required).is_err() {
            return Err(ThreemfError::MissingEntry(required));
        }
    }
    let mut model_file = archive
        .by_name(MODEL_PATH)
        .map_err(|err| ThreemfError::Zip(err.to_string()))?;
    let mut model_xml = String::new();
    model_file
        .read_to_string(&mut model_xml)
        .map_err(|err| ThreemfError::Zip(err.to_string()))?;
    let proof = verify_threemf_model_xml(&model_xml);
    if !proof.passed {
        return Err(ThreemfError::InvalidModel(proof));
    }
    Ok(proof)
}

#[cfg(test)]
#[path = "threemf.test.rs"]
mod tests;
