use std::fmt::Write as _;

use arc_kernel::geom::Vec3;
use arc_sys::fs::Fs;

use crate::bim::error::BimError;
use crate::bim::guid::derive_ifc_guid;
use crate::bim::model::{BuildingModel, CrossSection, StructuralElement};

pub const IFC_SCHEMA_VERSION: &str = "IFC4";
pub const GENERATOR_NAME: &str = "arc-bim 0.1.0";
const FIXED_TIMESTAMP: &str = "2026-01-01T00:00:00";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfcArtifact {
    pub path: String,
    pub content: String,
    pub digest: [u8; 32],
    pub byte_len: usize,
}

struct StepWriter {
    next_id: u64,
    body: String,
}

impl StepWriter {
    fn new() -> Self {
        Self { next_id: 1, body: String::new() }
    }

    fn emit(&mut self, entity: &str, args: &str) -> Result<u64, BimError> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(BimError::IntegerOverflow { context: "ifc.entity_id" })?;
        writeln!(self.body, "#{id}={entity}({args});")
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
        Ok(id)
    }
}

fn escape_ifc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\'' {
            out.push_str("''");
        } else if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

fn fmt_real(value: f64) -> Result<String, BimError> {
    if !value.is_finite() {
        return Err(BimError::InvalidDimension { field: "ifc.real", value });
    }
    let clean = if value == 0.0 { 0.0 } else { value };
    let mut s = format!("{clean:.6}");
    if let Some(dot) = s.find('.') {
        while s.len() > dot + 1 && s.ends_with('0') {
            let _ch = s.pop();
        }
    } else {
        s.push('.');
    }
    Ok(s)
}

fn emit_point(w: &mut StepWriter, p: Vec3) -> Result<u64, BimError> {
    let args = format!("({},{},{})", fmt_real(p.x)?, fmt_real(p.y)?, fmt_real(p.z)?);
    w.emit("IFCCARTESIANPOINT", &args)
}

fn emit_dir(w: &mut StepWriter, d: Vec3) -> Result<u64, BimError> {
    let args = format!("({},{},{})", fmt_real(d.x)?, fmt_real(d.y)?, fmt_real(d.z)?);
    w.emit("IFCDIRECTION", &args)
}

fn emit_placement(
    w: &mut StepWriter,
    origin: Vec3,
    axis_z: Vec3,
    ref_x: Vec3,
    parent: Option<u64>,
) -> Result<u64, BimError> {
    let pt = emit_point(w, origin)?;
    let az = emit_dir(w, axis_z)?;
    let rx = emit_dir(w, ref_x)?;
    let ax3 = w.emit("IFCAXIS2PLACEMENT3D", &format!("#{pt},#{az},#{rx}"))?;
    let parent_tok = match parent {
        Some(pid) => format!("#{pid}"),
        None => "$".to_owned(),
    };
    w.emit("IFCLOCALPLACEMENT", &format!("{parent_tok},#{ax3}"))
}

fn emit_element_shape(
    w: &mut StepWriter,
    context_id: u64,
    elem: &StructuralElement,
) -> Result<u64, BimError> {
    let profile_id = match elem.section {
        CrossSection::CircularHollow { outer_d_m, .. } => {
            let radius = fmt_real(0.5 * outer_d_m)?;
            w.emit(
                "IFCCIRCLEPROFILEDEF",
                &format!(".AREA.,'{}',$,{radius}", escape_ifc(&elem.name)),
            )?
        }
        CrossSection::HSection { .. } | CrossSection::RectSolid { .. } => {
            let (width_m, depth_m) = elem.section.envelope_dims();
            w.emit(
                "IFCRECTANGLEPROFILEDEF",
                &format!(
                    ".AREA.,'{}',$,{},{}",
                    escape_ifc(&elem.name),
                    fmt_real(width_m)?,
                    fmt_real(depth_m)?
                ),
            )?
        }
    };
    let origin = emit_point(w, Vec3::ZERO)?;
    let z_dir = emit_dir(w, Vec3::UNIT_Z)?;
    let x_dir = emit_dir(w, Vec3::UNIT_X)?;
    let pos_id = w.emit("IFCAXIS2PLACEMENT3D", &format!("#{origin},#{z_dir},#{x_dir}"))?;
    let extrude_dir = emit_dir(w, Vec3::UNIT_Z)?;
    let depth = fmt_real(elem.length_m)?;
    let solid_id = w.emit(
        "IFCEXTRUDEDAREASOLID",
        &format!("#{profile_id},#{pos_id},#{extrude_dir},{depth}"),
    )?;
    let rep_id = w.emit(
        "IFCSHAPEREPRESENTATION",
        &format!("#{context_id},'Body','SweptSolid',(#{solid_id})"),
    )?;
    w.emit("IFCPRODUCTDEFINITIONSHAPE", &format!("$,$,(#{rep_id})"))
}

fn format_ref_list(ids: &[u64]) -> Result<String, BimError> {
    let mut out = String::new();
    for (idx, id) in ids.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        write!(out, "#{id}")
            .map_err(|err| BimError::Format { detail: err.to_string() })?;
    }
    Ok(out)
}

pub fn emit_ifc4(model: &BuildingModel) -> Result<String, BimError> {
    if model.storeys.is_empty() || model.elements.is_empty() {
        return Err(BimError::EmptyModel);
    }
    let mut w = StepWriter::new();
    let len_u = w.emit("IFCSIUNIT", "*,.LENGTHUNIT.,$,.METRE.")?;
    let area_u = w.emit("IFCSIUNIT", "*,.AREAUNIT.,$,.SQUARE_METRE.")?;
    let vol_u = w.emit("IFCSIUNIT", "*,.VOLUMEUNIT.,$,.CUBIC_METRE.")?;
    let mass_u = w.emit("IFCSIUNIT", "*,.MASSUNIT.,.KILO.,.GRAM.")?;
    let units = w.emit(
        "IFCUNITASSIGNMENT",
        &format!("(#{len_u},#{area_u},#{vol_u},#{mass_u})"),
    )?;
    let wcs_pt = emit_point(&mut w, Vec3::ZERO)?;
    let wcs_z = emit_dir(&mut w, Vec3::UNIT_Z)?;
    let wcs_x = emit_dir(&mut w, Vec3::UNIT_X)?;
    let wcs = w.emit("IFCAXIS2PLACEMENT3D", &format!("#{wcs_pt},#{wcs_z},#{wcs_x}"))?;
    let ctx = w.emit(
        "IFCGEOMETRICREPRESENTATIONCONTEXT",
        &format!("$,'Model',3,1.0E-5,#{wcs},$"),
    )?;
    let project = w.emit(
        "IFCPROJECT",
        &format!(
            "'{}',$,'{}',$,$,$,$,(#{ctx}),#{units}",
            model.project_guid,
            escape_ifc(&model.project_name)
        ),
    )?;
    let site_pl = emit_placement(&mut w, Vec3::ZERO, Vec3::UNIT_Z, Vec3::UNIT_X, None)?;
    let site = w.emit(
        "IFCSITE",
        &format!(
            "'{}',$,'{}',$,$,#{site_pl},$,$,.ELEMENT.,$,$,$,$,$",
            model.site.guid,
            escape_ifc(&model.site.name)
        ),
    )?;
    let bldg_pl = emit_placement(&mut w, Vec3::ZERO, Vec3::UNIT_Z, Vec3::UNIT_X, Some(site_pl))?;
    let bldg = w.emit(
        "IFCBUILDING",
        &format!(
            "'{}',$,'{}',$,$,#{bldg_pl},$,$,.ELEMENT.,$,$,$",
            model.building.guid,
            escape_ifc(&model.building.name)
        ),
    )?;
    let rel_ps = derive_ifc_guid("rel_agg_ps", &model.project_name, &model.site.name)?;
    let _r1 = w.emit(
        "IFCRELAGGREGATES",
        &format!("'{rel_ps}',$,'ProjectSite',$,#{project},(#{site})"),
    )?;
    let rel_sb = derive_ifc_guid("rel_agg_sb", &model.project_name, &model.building.name)?;
    let _r2 = w.emit(
        "IFCRELAGGREGATES",
        &format!("'{rel_sb}',$,'SiteBuilding',$,#{site},(#{bldg})"),
    )?;

    let mut storey_entity_ids = Vec::with_capacity(model.storeys.len());
    let mut storey_placements = Vec::with_capacity(model.storeys.len());
    for storey in &model.storeys {
        let elev = fmt_real(storey.elevation_m)?;
        let st_pl = emit_placement(
            &mut w,
            Vec3::new(0.0, 0.0, storey.elevation_m),
            Vec3::UNIT_Z,
            Vec3::UNIT_X,
            Some(bldg_pl),
        )?;
        let st_id = w.emit(
            "IFCBUILDINGSTOREY",
            &format!(
                "'{}',$,'{}',$,$,#{st_pl},$,$,.ELEMENT.,{elev}",
                storey.guid,
                escape_ifc(&storey.name)
            ),
        )?;
        storey_entity_ids.push((storey.id, st_id));
        storey_placements.push((storey.id, st_pl));
    }
    let st_refs: Vec<u64> = storey_entity_ids.iter().map(|(_, id)| *id).collect();
    let rel_bs = derive_ifc_guid("rel_agg_bs", &model.project_name, &model.building.name)?;
    let _r3 = w.emit(
        "IFCRELAGGREGATES",
        &format!(
            "'{rel_bs}',$,'BuildingStoreys',$,#{bldg},({})",
            format_ref_list(&st_refs)?
        ),
    )?;

    for (storey_idx, storey) in model.storeys.iter().enumerate() {
        let Some(&(_, st_ent_id)) = storey_entity_ids.get(storey_idx) else {
            return Err(BimError::IntegerOverflow { context: "ifc.storey_entity" });
        };
        let Some(&(_, _st_pl_id)) = storey_placements.get(storey_idx) else {
            return Err(BimError::IntegerOverflow { context: "ifc.storey_placement" });
        };
        let mut contained = Vec::new();
        for elem in &model.elements {
            if elem.storey_id != storey.id {
                continue;
            }
            let pl_id = emit_placement(&mut w, elem.start, elem.axis_z, elem.ref_x, None)?;
            let shape_id = emit_element_shape(&mut w, ctx, elem)?;
            let entity_name = elem.kind.ifc_entity();
            let elem_id = w.emit(
                entity_name,
                &format!(
                    "'{}',$,'{}','{}',$,#{pl_id},#{shape_id},'{}'",
                    elem.guid,
                    escape_ifc(&elem.name),
                    elem.material.name(),
                    elem.id
                ),
            )?;
            contained.push(elem_id);
        }
        if !contained.is_empty() {
            let refs = format_ref_list(&contained)?;
            let rel_c = derive_ifc_guid(
                "rel_contain",
                &model.project_name,
                &format!("{}:{}", storey.id, storey.name),
            )?;
            let _rel = w.emit(
                "IFCRELCONTAINEDINSPATIALSTRUCTURE",
                &format!(
                    "'{rel_c}',$,'StoreyContain',$,({refs}),#{st_ent_id}"
                ),
            )?;
        }
    }

    let proj = escape_ifc(&model.project_name);
    let mut out = String::with_capacity(w.body.len().saturating_add(512));
    writeln!(out, "ISO-10303-21;").map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(out, "HEADER;").map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(
        out,
        "FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]','Arc BIM 0.1.0'),'2;1');"
    )
    .map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(
        out,
        "FILE_NAME('{proj}.ifc','{FIXED_TIMESTAMP}',('arc'),('arc'),'{GENERATOR_NAME}','{GENERATOR_NAME}','');"
    )
    .map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(out, "FILE_SCHEMA(('{IFC_SCHEMA_VERSION}'));")
        .map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(out, "ENDSEC;").map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(out, "DATA;").map_err(|err| BimError::Format { detail: err.to_string() })?;
    out.push_str(&w.body);
    writeln!(out, "ENDSEC;").map_err(|err| BimError::Format { detail: err.to_string() })?;
    writeln!(out, "END-ISO-10303-21;")
        .map_err(|err| BimError::Format { detail: err.to_string() })?;
    Ok(out)
}

pub fn write_ifc4(
    model: &BuildingModel,
    fs: &mut dyn Fs,
    path: &str,
) -> Result<IfcArtifact, BimError> {
    let content = emit_ifc4(model)?;
    let bytes = content.as_bytes();
    let digest = *blake3::hash(bytes).as_bytes();
    fs.write_atomic(path, bytes)?;
    Ok(IfcArtifact {
        path: path.to_owned(),
        byte_len: bytes.len(),
        content,
        digest,
    })
}
