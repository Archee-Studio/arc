pub(crate) mod check;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use arc_provenance::parse_norm_ref;
use arc_sys_fs::Fs;

use crate::error::EcadError;
use crate::spice::ir::ECAD_SCHEMA_VERSION;

pub const IPC2581_DEFAULT_NORM_REF: &str = "IPC-2581C#4.2";
const IPC2581_XMLNS: &str = "http://webstds.ipc.org/2581";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerFunction {
    Conductor,
    Dielectric,
    SolderMask,
    SilkScreen,
    Drill,
    Document,
}

impl LayerFunction {
    #[must_use]
    pub fn as_ipc_str(self) -> &'static str {
        match self {
            Self::Conductor => "CONDUCTOR",
            Self::Dielectric => "DIELECTRIC",
            Self::SolderMask => "SOLDERMASK",
            Self::SilkScreen => "SILKSCREEN",
            Self::Drill => "DRILL",
            Self::Document => "DOCUMENT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerSide {
    Top,
    Bottom,
    Internal,
    All,
}

impl LayerSide {
    #[must_use]
    pub fn as_ipc_str(self) -> &'static str {
        match self {
            Self::Top => "TOP",
            Self::Bottom => "BOTTOM",
            Self::Internal => "INTERNAL",
            Self::All => "ALL",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerPolarity {
    Positive,
    Negative,
}

impl LayerPolarity {
    #[must_use]
    pub fn as_ipc_str(self) -> &'static str {
        match self {
            Self::Positive => "POSITIVE",
            Self::Negative => "NEGATIVE",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IpcLayer {
    pub name: String,
    pub layer_function: LayerFunction,
    pub side: LayerSide,
    pub polarity: LayerPolarity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomItem {
    pub ref_des: String,
    pub part_number: String,
    pub package: String,
    pub layer_ref: String,
    pub quantity: u32,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ipc2581Manifest {
    pub design_name: String,
    pub step_name: String,
    pub norm_ref: String,
    pub layers: Vec<IpcLayer>,
    pub bom_items: Vec<BomItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ipc2581Summary {
    pub revision: String,
    pub units: String,
    pub step_name: String,
    pub norm_ref: String,
    pub source_digest_hex: String,
    pub layer_count: usize,
    pub layer_names: Vec<String>,
    pub bom_count: usize,
    pub bom_layers_referenced: Vec<String>,
    pub total_part_qty: u64,
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn validate_manifest(manifest: &Ipc2581Manifest) -> Result<String, EcadError> {
    if manifest.design_name.trim().is_empty() {
        return Err(EcadError::Ipc2581Validation {
            reason: "design_name must not be empty".to_owned(),
        });
    }
    if manifest.step_name.trim().is_empty() {
        return Err(EcadError::Ipc2581Validation {
            reason: "step_name must not be empty".to_owned(),
        });
    }
    let norm = parse_norm_ref(&manifest.norm_ref)?;
    if manifest.layers.is_empty() {
        return Err(EcadError::Ipc2581Validation {
            reason: "manifest must declare at least one layer".to_owned(),
        });
    }
    let mut layer_set = BTreeSet::new();
    for layer in &manifest.layers {
        if layer.name.trim().is_empty() {
            return Err(EcadError::Ipc2581Validation {
                reason: "layer name must not be empty".to_owned(),
            });
        }
        if !layer_set.insert(layer.name.clone()) {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("duplicate layer name '{}'", layer.name),
            });
        }
    }
    let mut ref_set = BTreeSet::new();
    for item in &manifest.bom_items {
        if item.ref_des.trim().is_empty() {
            return Err(EcadError::Ipc2581Validation {
                reason: "BOM item ref_des must not be empty".to_owned(),
            });
        }
        if !ref_set.insert(item.ref_des.clone()) {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("duplicate BOM ref_des '{}'", item.ref_des),
            });
        }
        if item.part_number.trim().is_empty() {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("BOM item '{}' missing part_number", item.ref_des),
            });
        }
        if item.quantity == 0 {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("BOM item '{}' quantity must be > 0", item.ref_des),
            });
        }
        if !layer_set.contains(&item.layer_ref) {
            return Err(EcadError::Ipc2581Validation {
                reason: format!(
                    "BOM item '{}' references unknown layer '{}'",
                    item.ref_des, item.layer_ref
                ),
            });
        }
    }
    Ok(norm.canonical_id())
}

fn render_ecad_section(manifest: &Ipc2581Manifest) -> String {
    let mut ecad = String::new();
    let _w0 = writeln!(ecad, "  <Ecad name=\"{}\">", xml_escape(&manifest.design_name));
    let _w1 = writeln!(ecad, "    <CadHeader units=\"MILLIMETER\"/>");
    let _w2 = writeln!(ecad, "    <CadData>");
    for layer in &manifest.layers {
        let _wl = writeln!(
            ecad,
            "      <Layer name=\"{}\" layerFunction=\"{}\" side=\"{}\" polarity=\"{}\"/>",
            xml_escape(&layer.name),
            layer.layer_function.as_ipc_str(),
            layer.side.as_ipc_str(),
            layer.polarity.as_ipc_str()
        );
    }
    let _ws0 = writeln!(ecad, "      <Step name=\"{}\">", xml_escape(&manifest.step_name));
    let _wsd = writeln!(ecad, "        <Datum x=\"0.000\" y=\"0.000\"/>");
    let _ws1 = writeln!(ecad, "      </Step>");
    let _wb0 = writeln!(ecad, "      <Bom name=\"{}_BOM\">", xml_escape(&manifest.design_name));
    for item in &manifest.bom_items {
        let _wi0 = writeln!(
            ecad,
            "        <BomItem OEMDesignNumberRef=\"{}\" quantity=\"{}\" pinCount=\"0\" internalPartNumber=\"{}\" layerRef=\"{}\" description=\"{}\">",
            xml_escape(&item.part_number),
            item.quantity,
            xml_escape(&item.part_number),
            xml_escape(&item.layer_ref),
            xml_escape(&item.description)
        );
        let _wr = writeln!(
            ecad,
            "          <RefDes name=\"{}\" packageRef=\"{}\" layerRef=\"{}\"/>",
            xml_escape(&item.ref_des),
            xml_escape(&item.package),
            xml_escape(&item.layer_ref)
        );
        let _wi1 = writeln!(ecad, "        </BomItem>");
    }
    let _wb1 = writeln!(ecad, "      </Bom>");
    let _w3 = writeln!(ecad, "    </CadData>");
    let _w4 = writeln!(ecad, "  </Ecad>");
    ecad
}

pub fn emit_ipc2581(manifest: &Ipc2581Manifest) -> Result<String, EcadError> {
    let canonical_norm = validate_manifest(manifest)?;
    let ecad_xml = render_ecad_section(manifest);
    let digest = blake3::hash(ecad_xml.as_bytes()).to_hex().to_string();
    let mut out = String::new();
    let _w0 = writeln!(out, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _w1 = writeln!(out, "<IPC-2581 revision=\"C\" xmlns=\"{IPC2581_XMLNS}\">");
    let _w2 = writeln!(out, "  <Content roleRef=\"Owner\">");
    let _w3 = writeln!(out, "    <FunctionMode mode=\"FABRICATION\" level=\"1\"/>");
    let _w4 = writeln!(
        out,
        "    <Provenance standard=\"{}\" generator=\"arc-ecad\" version=\"{ECAD_SCHEMA_VERSION}\" digest=\"{digest}\"/>",
        xml_escape(&canonical_norm)
    );
    let _w5 = writeln!(out, "    <StepRef name=\"{}\"/>", xml_escape(&manifest.step_name));
    for layer in &manifest.layers {
        let _wl = writeln!(out, "    <LayerRef name=\"{}\"/>", xml_escape(&layer.name));
    }
    let _wb = writeln!(out, "    <BomRef name=\"{}_BOM\"/>", xml_escape(&manifest.design_name));
    let _w6 = writeln!(out, "  </Content>");
    out.push_str(&ecad_xml);
    let _w7 = writeln!(out, "</IPC-2581>");
    Ok(out)
}

pub fn write_ipc2581(
    fs: &mut impl Fs,
    path: &str,
    manifest: &Ipc2581Manifest,
) -> Result<[u8; 32], EcadError> {
    let xml = emit_ipc2581(manifest)?;
    let bytes = xml.as_bytes();
    let digest = *blake3::hash(bytes).as_bytes();
    fs.write_atomic(path, bytes)?;
    Ok(digest)
}
