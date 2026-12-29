use arc_sys::fs::Fs;

use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::excellon::emit_excellon;
use crate::ecad::pcb::gerber::{emit_copper_gerber, emit_outline_gerber};
use crate::ecad::pcb::ir::{Board, PCB_SCHEMA_VERSION};
use crate::ecad::pcb::kicad::emit_kicad_pcb;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabFileEntry {
    pub path: String,
    pub size_bytes: usize,
    pub blake3_hex: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabBundleManifest {
    pub board_name: String,
    pub version: String,
    pub files: Vec<FabFileEntry>,
    pub bundle_digest_hex: String,
}

fn join_path(dir: &str, name: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    if trimmed.is_empty() {
        name.to_owned()
    } else {
        format!("{trimmed}/{name}")
    }
}

pub fn emit_fab_bundle(
    board: &Board,
    out_dir: &str,
    fs: &mut dyn Fs,
) -> Result<FabBundleManifest, PcbError> {
    let mut payloads: Vec<(String, String)> = Vec::new();

    let mut layer_names: Vec<&str> = board
        .stackup
        .copper_layers
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    layer_names.sort();
    for layer in layer_names {
        let gbr = emit_copper_gerber(board, layer)?;
        payloads.push((format!("{layer}.gbr"), gbr));
    }

    payloads.push(("edge_cuts.gbr".to_owned(), emit_outline_gerber(board)?));
    payloads.push(("drill.drl".to_owned(), emit_excellon(board)?));
    payloads.push((format!("{}.kicad_pcb", board.name), emit_kicad_pcb(board)?));

    payloads.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = blake3::Hasher::new();
    let mut files = Vec::with_capacity(payloads.len());
    for (filename, content) in payloads {
        let path = join_path(out_dir, &filename);
        let bytes = content.as_bytes();
        fs.write_atomic(&path, bytes)?;
        let digest = blake3::hash(bytes).to_hex().to_string();
        hasher.update(filename.as_bytes());
        hasher.update(&[0u8]);
        hasher.update(bytes);
        hasher.update(&[0u8]);
        files.push(FabFileEntry {
            path,
            size_bytes: bytes.len(),
            blake3_hex: digest,
        });
    }

    Ok(FabBundleManifest {
        board_name: board.name.clone(),
        version: PCB_SCHEMA_VERSION.to_owned(),
        files,
        bundle_digest_hex: hasher.finalize().to_hex().to_string(),
    })
}
