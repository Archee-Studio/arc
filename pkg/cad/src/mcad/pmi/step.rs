use std::collections::BTreeMap;

use arc_kernel::geom::{BrepArena, SolidId, TopoId};
use arc_kernel::mesh::{tessellate_solid, validate_watertight, TessOptions, TriMesh};

use crate::mcad::error::StepError;
use crate::mcad::num::{format_real_step, parse_finite_f64, parse_topo_hex};
use crate::mcad::pmi::bundle::{
    invalid_pmi, validate_pmi, PmiBundle, PmiDatum, PmiDimension, PmiGdt, PmiGdtKind, PmiModifier,
    PmiSurfaceFinish, PmiTolerance,
};
use crate::mcad::step::emit::{
    emit_mesh_entities, escape_step_str, format_ref_list, wrap_step_document, StepWriter,
};
use crate::mcad::step::model::StepEntity;
use crate::mcad::step::parse::{
    parse_entity_ref, parse_step, split_top_level_csv, strip_parens, unquote_step_str,
};

const TOPO_ANCHOR_PREFIX: &str = "arc.topo.";

fn format_topo_anchor(topo_id: TopoId) -> String {
    format!("'{TOPO_ANCHOR_PREFIX}{}'", topo_id.to_hex())
}

fn parse_topo_anchor(raw: &str, entity_id: u64) -> Result<TopoId, StepError> {
    let text = unquote_step_str(raw)
        .ok_or_else(|| invalid_pmi(format!("expected quoted topo anchor in #{entity_id}")))?;
    let hex = text
        .strip_prefix(TOPO_ANCHOR_PREFIX)
        .ok_or_else(|| invalid_pmi(format!("invalid topo anchor prefix in #{entity_id}: '{text}'")))?;
    parse_topo_hex(hex)
        .ok_or_else(|| invalid_pmi(format!("invalid 64-hex topo id in #{entity_id}: '{hex}'")))
}

fn format_opt_str(val: &Option<String>) -> String {
    match val {
        Some(s) => format!("'{}'", escape_step_str(s)),
        None => "$".to_owned(),
    }
}

fn parse_opt_str(raw: &str, entity_id: u64, field: &str) -> Result<Option<String>, StepError> {
    let t = raw.trim();
    if t == "$" {
        return Ok(None);
    }
    unquote_step_str(t)
        .map(Some)
        .ok_or_else(|| invalid_pmi(format!("invalid {field} in #{entity_id}: '{t}'")))
}

fn format_opt_real(val: Option<f64>, context: &'static str) -> Result<String, StepError> {
    match val {
        Some(v) => format_real_step(v, context),
        None => Ok("$".to_owned()),
    }
}

fn parse_opt_real(raw: &str, entity_id: u64, context: &'static str) -> Result<Option<f64>, StepError> {
    let t = raw.trim();
    if t == "$" {
        return Ok(None);
    }
    parse_finite_f64(t, context)
        .map(Some)
        .map_err(|err| invalid_pmi(format!("invalid real in #{entity_id}: {err}")))
}

fn require_field<'a>(fields: &'a [String], idx: usize, entity: &StepEntity) -> Result<&'a str, StepError> {
    fields
        .get(idx)
        .map(String::as_str)
        .ok_or_else(|| invalid_pmi(format!("missing field {idx} in {} #{}", entity.name, entity.id)))
}

fn require_arity(fields: &[String], expected: usize, entity: &StepEntity) -> Result<(), StepError> {
    if fields.len() != expected {
        return Err(invalid_pmi(format!(
            "{} #{} expected {expected} fields, got {}",
            entity.name,
            entity.id,
            fields.len()
        )));
    }
    Ok(())
}

fn emit_pmi_entities(writer: &mut StepWriter, pmi: &PmiBundle) -> Result<(), StepError> {
    let mut datum_ids: BTreeMap<String, u64> = BTreeMap::new();
    for datum in &pmi.datums {
        let args = format!(
            "'{}',{}",
            escape_step_str(&datum.label),
            format_topo_anchor(datum.topo_id)
        );
        let eid = writer.emit("DATUM_FEATURE", &args)?;
        let _ = datum_ids.insert(datum.label.clone(), eid);
    }

    for dim in &pmi.dimensions {
        let nominal = format_real_step(dim.nominal_mm, "pmi.dimension.nominal_mm")?;
        let norm_ref = format_opt_str(&dim.norm_ref);
        let dim_args = format!(
            "'{}',{},{nominal},{norm_ref}",
            escape_step_str(&dim.id),
            format_topo_anchor(dim.topo_id)
        );
        let dim_eid = writer.emit("DIMENSIONAL_SIZE", &dim_args)?;
        match &dim.tolerance {
            PmiTolerance::Symmetric(half) => {
                let h = format_real_step(*half, "pmi.tolerance.symmetric")?;
                let args = format!("'SYM',#{dim_eid},{h},$");
                let _ = writer.emit("PLUS_MINUS_TOLERANCE", &args)?;
            }
            PmiTolerance::Asymmetric { upper_mm, lower_mm } => {
                let u = format_real_step(*upper_mm, "pmi.tolerance.upper_mm")?;
                let l = format_real_step(*lower_mm, "pmi.tolerance.lower_mm")?;
                let args = format!("'ASYM',#{dim_eid},{u},{l}");
                let _ = writer.emit("PLUS_MINUS_TOLERANCE", &args)?;
            }
            PmiTolerance::IsoFit { class, upper_um, lower_um } => {
                let u = format_real_step(*upper_um, "pmi.iso_fit.upper_um")?;
                let l = format_real_step(*lower_um, "pmi.iso_fit.lower_um")?;
                let args = format!("'{}',#{dim_eid},{u},{l}", escape_step_str(class));
                let _ = writer.emit("LIMITS_AND_FITS", &args)?;
            }
        }
    }

    for gdt in &pmi.gdts {
        let tol = format_real_step(gdt.tolerance_mm, "pmi.gdt.tolerance_mm")?;
        let mut refs = Vec::with_capacity(gdt.datums.len());
        for label in &gdt.datums {
            let eid = datum_ids
                .get(label)
                .copied()
                .ok_or_else(|| invalid_pmi(format!("undeclared datum '{label}' in gdt '{}'", gdt.id)))?;
            refs.push(eid);
        }
        let ref_list = format_ref_list(&refs)?;
        let norm_ref = format_opt_str(&gdt.norm_ref);
        let args = format!(
            "'{}',{},{tol},'{}',({ref_list}),{norm_ref}",
            escape_step_str(&gdt.id),
            format_topo_anchor(gdt.topo_id),
            gdt.modifier.as_step_token()
        );
        let _ = writer.emit(gdt.kind.step_entity_name(), &args)?;
    }

    for finish in &pmi.finishes {
        let ra = format_real_step(finish.ra_um, "pmi.finish.ra_um")?;
        let rz = format_opt_real(finish.rz_um, "pmi.finish.rz_um")?;
        let args = format!("{},{ra},{rz}", format_topo_anchor(finish.topo_id));
        let _ = writer.emit("SURFACE_TEXTURE_SPECIFICATION", &args)?;
    }

    Ok(())
}

pub fn emit_step_mesh_with_pmi(
    name: &str,
    mesh: &TriMesh,
    pmi: &PmiBundle,
) -> Result<String, StepError> {
    if name.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "empty part name".to_owned() });
    }
    let canonical = pmi.canonicalized();
    validate_pmi(&canonical)?;
    let watertight = validate_watertight(mesh)?.is_watertight;
    let mut writer = StepWriter::new();
    let _solid_id = emit_mesh_entities(&mut writer, &format!("arc.solid.{name}"), mesh, watertight)?;
    emit_pmi_entities(&mut writer, &canonical)?;
    wrap_step_document(name, &writer.data)
}

pub fn emit_step_with_pmi(
    name: &str,
    arena: &BrepArena,
    solid_id: SolidId,
    tess_opts: TessOptions,
    pmi: &PmiBundle,
) -> Result<String, StepError> {
    if name.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "empty part name".to_owned() });
    }
    let canonical = pmi.canonicalized();
    validate_pmi(&canonical)?;
    let solid = arena.solid(solid_id)?;
    let mesh = tessellate_solid(arena, solid_id, tess_opts)?;
    let label = format!("arc.solid.{}", solid.topo.id.to_hex());
    let mut writer = StepWriter::new();
    let _entity_id = emit_mesh_entities(&mut writer, &label, &mesh, true)?;
    emit_pmi_entities(&mut writer, &canonical)?;
    wrap_step_document(name, &writer.data)
}

struct PendingDimension {
    id: String,
    topo_id: TopoId,
    nominal_mm: f64,
    norm_ref: Option<String>,
    tolerance: Option<PmiTolerance>,
}

fn attach_tolerance(
    dims: &mut BTreeMap<u64, PendingDimension>,
    dim_ref: u64,
    tol: PmiTolerance,
    source_id: u64,
) -> Result<(), StepError> {
    let slot = dims
        .get_mut(&dim_ref)
        .ok_or_else(|| invalid_pmi(format!("tolerance #{source_id} references missing DIMENSIONAL_SIZE #{dim_ref}")))?;
    if slot.tolerance.is_some() {
        return Err(invalid_pmi(format!(
            "DIMENSIONAL_SIZE #{dim_ref} already has a tolerance attached (duplicate in #{source_id})"
        )));
    }
    slot.tolerance = Some(tol);
    Ok(())
}

pub fn import_step_pmi(input: &str) -> Result<PmiBundle, StepError> {
    let doc = parse_step(input)?;
    let mut datum_by_id: BTreeMap<u64, String> = BTreeMap::new();
    let mut datums: Vec<PmiDatum> = Vec::new();
    let mut dims_by_id: BTreeMap<u64, PendingDimension> = BTreeMap::new();

    for entity in doc.entities.values() {
        match entity.name.as_str() {
            "DATUM_FEATURE" => {
                let fields = split_top_level_csv(&entity.args)?;
                require_arity(&fields, 2, entity)?;
                let label = unquote_step_str(require_field(&fields, 0, entity)?)
                    .ok_or_else(|| invalid_pmi(format!("bad datum label in #{}", entity.id)))?;
                let topo_id = parse_topo_anchor(require_field(&fields, 1, entity)?, entity.id)?;
                let _ = datum_by_id.insert(entity.id, label.clone());
                datums.push(PmiDatum { label, topo_id });
            }
            "DIMENSIONAL_SIZE" => {
                let fields = split_top_level_csv(&entity.args)?;
                require_arity(&fields, 4, entity)?;
                let id = unquote_step_str(require_field(&fields, 0, entity)?)
                    .ok_or_else(|| invalid_pmi(format!("bad dimension id in #{}", entity.id)))?;
                let topo_id = parse_topo_anchor(require_field(&fields, 1, entity)?, entity.id)?;
                let nominal_mm = parse_finite_f64(require_field(&fields, 2, entity)?, "pmi.dimension.nominal_mm")?;
                let norm_ref = parse_opt_str(require_field(&fields, 3, entity)?, entity.id, "norm_ref")?;
                let _ = dims_by_id.insert(
                    entity.id,
                    PendingDimension {
                        id,
                        topo_id,
                        nominal_mm,
                        norm_ref,
                        tolerance: None,
                    },
                );
            }
            _ => {}
        }
    }

    let mut gdts: Vec<PmiGdt> = Vec::new();
    let mut finishes: Vec<PmiSurfaceFinish> = Vec::new();

    for entity in doc.entities.values() {
        if entity.name == "PLUS_MINUS_TOLERANCE" {
            let fields = split_top_level_csv(&entity.args)?;
            require_arity(&fields, 4, entity)?;
            let mode = unquote_step_str(require_field(&fields, 0, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad tolerance mode in #{}", entity.id)))?;
            let dim_ref = parse_entity_ref(require_field(&fields, 1, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad dim ref in #{}", entity.id)))?;
            let v1 = parse_finite_f64(require_field(&fields, 2, entity)?, "pmi.tolerance.v1")?;
            let v2 = parse_opt_real(require_field(&fields, 3, entity)?, entity.id, "pmi.tolerance.v2")?;
            let tol = match (mode.as_str(), v2) {
                ("SYM", None) => PmiTolerance::Symmetric(v1),
                ("ASYM", Some(lower_mm)) => PmiTolerance::Asymmetric {
                    upper_mm: v1,
                    lower_mm,
                },
                _ => {
                    return Err(invalid_pmi(format!(
                        "invalid PLUS_MINUS_TOLERANCE mode '{mode}' in #{}",
                        entity.id
                    )));
                }
            };
            attach_tolerance(&mut dims_by_id, dim_ref, tol, entity.id)?;
        } else if entity.name == "LIMITS_AND_FITS" {
            let fields = split_top_level_csv(&entity.args)?;
            require_arity(&fields, 4, entity)?;
            let class = unquote_step_str(require_field(&fields, 0, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad ISO fit class in #{}", entity.id)))?;
            let dim_ref = parse_entity_ref(require_field(&fields, 1, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad dim ref in #{}", entity.id)))?;
            let upper_um = parse_finite_f64(require_field(&fields, 2, entity)?, "pmi.iso_fit.upper_um")?;
            let lower_um = parse_finite_f64(require_field(&fields, 3, entity)?, "pmi.iso_fit.lower_um")?;
            let tol = PmiTolerance::IsoFit {
                class,
                upper_um,
                lower_um,
            };
            attach_tolerance(&mut dims_by_id, dim_ref, tol, entity.id)?;
        } else if let Some(kind) = PmiGdtKind::from_step_entity_name(&entity.name) {
            let fields = split_top_level_csv(&entity.args)?;
            require_arity(&fields, 6, entity)?;
            let id = unquote_step_str(require_field(&fields, 0, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad gdt id in #{}", entity.id)))?;
            let topo_id = parse_topo_anchor(require_field(&fields, 1, entity)?, entity.id)?;
            let tolerance_mm = parse_finite_f64(require_field(&fields, 2, entity)?, "pmi.gdt.tolerance_mm")?;
            let mod_tok = unquote_step_str(require_field(&fields, 3, entity)?)
                .ok_or_else(|| invalid_pmi(format!("bad modifier token in #{}", entity.id)))?;
            let modifier = PmiModifier::from_step_token(&mod_tok)
                .ok_or_else(|| invalid_pmi(format!("unknown modifier '{mod_tok}' in #{}", entity.id)))?;
            let raw_list = strip_parens(require_field(&fields, 4, entity)?)
                .ok_or_else(|| invalid_pmi(format!("expected datum ref list in #{}", entity.id)))?;
            let mut datum_labels = Vec::new();
            for item in split_top_level_csv(raw_list)? {
                let ref_id = parse_entity_ref(&item)
                    .ok_or_else(|| invalid_pmi(format!("bad datum ref '{item}' in #{}", entity.id)))?;
                let label = datum_by_id
                    .get(&ref_id)
                    .cloned()
                    .ok_or_else(|| invalid_pmi(format!("gdt #{} references missing DATUM_FEATURE #{ref_id}", entity.id)))?;
                datum_labels.push(label);
            }
            let norm_ref = parse_opt_str(require_field(&fields, 5, entity)?, entity.id, "norm_ref")?;
            gdts.push(PmiGdt {
                id,
                topo_id,
                kind,
                tolerance_mm,
                modifier,
                datums: datum_labels,
                norm_ref,
            });
        } else if entity.name == "SURFACE_TEXTURE_SPECIFICATION" {
            let fields = split_top_level_csv(&entity.args)?;
            require_arity(&fields, 3, entity)?;
            let topo_id = parse_topo_anchor(require_field(&fields, 0, entity)?, entity.id)?;
            let ra_um = parse_finite_f64(require_field(&fields, 1, entity)?, "pmi.finish.ra_um")?;
            let rz_um = parse_opt_real(require_field(&fields, 2, entity)?, entity.id, "pmi.finish.rz_um")?;
            finishes.push(PmiSurfaceFinish { topo_id, ra_um, rz_um });
        }
    }

    let mut dimensions = Vec::with_capacity(dims_by_id.len());
    for (dim_eid, pending) in dims_by_id {
        let tolerance = pending
            .tolerance
            .ok_or_else(|| invalid_pmi(format!("DIMENSIONAL_SIZE #{dim_eid} ('{}') has no tolerance attached", pending.id)))?;
        dimensions.push(PmiDimension {
            id: pending.id,
            topo_id: pending.topo_id,
            nominal_mm: pending.nominal_mm,
            tolerance,
            norm_ref: pending.norm_ref,
        });
    }

    let bundle = PmiBundle {
        dimensions,
        datums,
        gdts,
        finishes,
    }
    .canonicalized();
    validate_pmi(&bundle)?;
    Ok(bundle)
}
