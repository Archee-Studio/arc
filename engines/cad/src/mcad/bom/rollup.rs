use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use arc_kernel::geom::{TopoId, Vec3};

use crate::mcad::bom::model::{
    require_non_negative, require_positive, u64_to_f64_exact, validate_non_empty, validate_vec3,
    BomLine, BomPart, BomRollup, InertiaTensor,
};
use crate::mcad::error::BomError;
use crate::mcad::num::normalize_f64_zero;

const BOM_DIGEST_DOMAIN: &[u8] = b"arc.mcad.bom.0.1.0";

struct LineAccum<'a> {
    part: &'a BomPart,
    quantity: u64,
    weighted_centroid: Vec3,
    surface_area_m2: f64,
    topo_ids: BTreeSet<TopoId>,
}

pub fn rollup_bom(assembly_name: &str, parts: &[BomPart]) -> Result<BomRollup, BomError> {
    validate_non_empty("assembly_name", assembly_name)?;
    if parts.is_empty() {
        return Err(BomError::EmptyAssembly);
    }

    let mut grouped: BTreeMap<(&str, &str), LineAccum<'_>> = BTreeMap::new();
    let mut total_part_count = 0_u64;
    let mut total_volume = 0.0_f64;
    let mut total_area = 0.0_f64;
    let mut total_mass = 0.0_f64;
    let mut mass_moment = Vec3::ZERO;

    for part in parts {
        part.validate()?;
        let qty_f = u64_to_f64_exact(part.quantity, "part.quantity")?;
        let unit_mass = part.unit_mass_kg()?;
        let line_mass = require_positive(unit_mass * qty_f, "part.line_mass_kg")?;
        let line_vol = require_positive(part.volume_m3 * qty_f, "part.line_volume_m3")?;
        let line_area = require_non_negative(part.surface_area_m2 * qty_f, "part.line_area_m2")?;

        total_part_count = total_part_count
            .checked_add(part.quantity)
            .ok_or(BomError::IntegerOverflow { context: "bom.total_part_count" })?;
        total_volume = require_positive(total_volume + line_vol, "bom.total_volume_m3")?;
        total_area = require_non_negative(total_area + line_area, "bom.total_surface_area_m2")?;
        total_mass = require_positive(total_mass + line_mass, "bom.total_mass_kg")?;
        mass_moment = mass_moment + part.centroid_m.scale(line_mass);

        let key = (part.part_number.as_str(), part.revision.as_str());
        if let Some(acc) = grouped.get_mut(&key) {
            if acc.part.material != part.material || acc.part.name != part.name {
                return Err(BomError::ConflictingPart {
                    part_number: part.part_number.clone(),
                    revision: part.revision.clone(),
                    reason: "mismatched name or material specification",
                });
            }
            if (acc.part.volume_m3 - part.volume_m3).abs() > 1e-15 {
                return Err(BomError::ConflictingPart {
                    part_number: part.part_number.clone(),
                    revision: part.revision.clone(),
                    reason: "mismatched unit volume",
                });
            }
            acc.quantity = acc
                .quantity
                .checked_add(part.quantity)
                .ok_or(BomError::IntegerOverflow { context: "bom.line.quantity" })?;
            acc.weighted_centroid = acc.weighted_centroid + part.centroid_m.scale(qty_f);
            acc.surface_area_m2 =
                require_non_negative(acc.surface_area_m2 + line_area, "bom.line.area")?;
            let _ = acc.topo_ids.insert(part.topo_id);
        } else {
            let mut topo_ids = BTreeSet::new();
            let _ = topo_ids.insert(part.topo_id);
            let _ = grouped.insert(
                key,
                LineAccum {
                    part,
                    quantity: part.quantity,
                    weighted_centroid: part.centroid_m.scale(qty_f),
                    surface_area_m2: line_area,
                    topo_ids,
                },
            );
        }
    }

    let center_of_mass = validate_vec3(mass_moment.scale(1.0 / total_mass), "bom.center_of_mass")?;
    let mut inertia_total = InertiaTensor::ZERO;
    for part in parts {
        let qty_f = u64_to_f64_exact(part.quantity, "part.quantity")?;
        let unit_mass = part.unit_mass_kg()?;
        let offset = part.centroid_m - center_of_mass;
        let unit_shifted = part.inertia_about_centroid.shifted_by_parallel_axis(unit_mass, offset)?;
        inertia_total = inertia_total.add(&unit_shifted.scale(qty_f)?)?;
    }
    let principal_total = inertia_total.principal_moments()?;

    let mut lines = Vec::with_capacity(grouped.len());
    for acc in grouped.into_values() {
        let qty_f = u64_to_f64_exact(acc.quantity, "bom.line.quantity")?;
        let unit_mass = acc.part.unit_mass_kg()?;
        let line_mass = require_positive(unit_mass * qty_f, "bom.line.total_mass_kg")?;
        let centroid = validate_vec3(acc.weighted_centroid.scale(1.0 / qty_f), "bom.line.centroid")?;
        let principal = acc.part.inertia_about_centroid.principal_moments()?;
        lines.push(BomLine {
            part_number: acc.part.part_number.clone(),
            name: acc.part.name.clone(),
            revision: acc.part.revision.clone(),
            quantity: acc.quantity,
            material_name: acc.part.material.name.clone(),
            spec_ref: acc.part.material.spec_ref.clone(),
            density_kg_m3: acc.part.material.density_kg_m3,
            unit_volume_m3: acc.part.volume_m3,
            unit_mass_kg: unit_mass,
            total_mass_kg: line_mass,
            surface_area_m2: acc.surface_area_m2,
            centroid_m: centroid,
            principal_inertia_kg_m2: principal,
            topo_ids: acc.topo_ids.into_iter().collect(),
        });
    }

    let digest =
        compute_bom_digest(assembly_name, &lines, total_mass, center_of_mass, principal_total)?;
    Ok(BomRollup {
        assembly_name: assembly_name.to_owned(),
        lines,
        total_part_count,
        total_volume_m3: total_volume,
        total_surface_area_m2: total_area,
        total_mass_kg: total_mass,
        center_of_mass_m: center_of_mass,
        inertia_about_com_kg_m2: inertia_total,
        principal_inertia_kg_m2: principal_total,
        blake3_digest: digest,
    })
}

pub fn format_bom_csv(rollup: &BomRollup) -> Result<String, BomError> {
    let mut out = String::new();
    writeln!(
        out,
        "part_number,revision,name,quantity,material,spec_ref,density_kg_m3,unit_mass_kg,total_mass_kg,i1_kg_m2,i2_kg_m2,i3_kg_m2,topo_ids"
    )
    .map_err(|err| BomError::Format(err.to_string()))?;
    for line in &rollup.lines {
        let topo_joined = line
            .topo_ids
            .iter()
            .map(TopoId::to_hex)
            .collect::<Vec<_>>()
            .join(";");
        let spec = line.spec_ref.as_deref().unwrap_or("");
        writeln!(
            out,
            "{},{},{},{},{},{},{:.6},{:.9},{:.9},{:.9},{:.9},{:.9},{}",
            csv_escape(&line.part_number),
            csv_escape(&line.revision),
            csv_escape(&line.name),
            line.quantity,
            csv_escape(&line.material_name),
            csv_escape(spec),
            normalize_f64_zero(line.density_kg_m3),
            normalize_f64_zero(line.unit_mass_kg),
            normalize_f64_zero(line.total_mass_kg),
            normalize_f64_zero(line.principal_inertia_kg_m2.x),
            normalize_f64_zero(line.principal_inertia_kg_m2.y),
            normalize_f64_zero(line.principal_inertia_kg_m2.z),
            csv_escape(&topo_joined),
        )
        .map_err(|err| BomError::Format(err.to_string()))?;
    }
    Ok(out)
}

fn compute_bom_digest(
    assembly_name: &str,
    lines: &[BomLine],
    total_mass: f64,
    com: Vec3,
    principal: Vec3,
) -> Result<String, BomError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BOM_DIGEST_DOMAIN);
    hash_str(&mut hasher, assembly_name)?;
    let line_count = u64::try_from(lines.len())
        .ok()
        .ok_or(BomError::IntegerOverflow { context: "bom.digest.line_count" })?;
    hasher.update(&line_count.to_le_bytes());
    for line in lines {
        hash_str(&mut hasher, &line.part_number)?;
        hash_str(&mut hasher, &line.revision)?;
        hash_str(&mut hasher, &line.name)?;
        hasher.update(&line.quantity.to_le_bytes());
        hash_str(&mut hasher, &line.material_name)?;
        hash_str(&mut hasher, line.spec_ref.as_deref().unwrap_or(""))?;
        hasher.update(&normalize_f64_zero(line.density_kg_m3).to_le_bytes());
        hasher.update(&normalize_f64_zero(line.unit_volume_m3).to_le_bytes());
        hasher.update(&normalize_f64_zero(line.total_mass_kg).to_le_bytes());
        let topo_count = u64::try_from(line.topo_ids.len())
            .ok()
            .ok_or(BomError::IntegerOverflow { context: "bom.digest.topo_count" })?;
        hasher.update(&topo_count.to_le_bytes());
        for topo in &line.topo_ids {
            hasher.update(topo.as_bytes());
        }
    }
    hasher.update(&normalize_f64_zero(total_mass).to_le_bytes());
    hasher.update(&normalize_f64_zero(com.x).to_le_bytes());
    hasher.update(&normalize_f64_zero(com.y).to_le_bytes());
    hasher.update(&normalize_f64_zero(com.z).to_le_bytes());
    hasher.update(&normalize_f64_zero(principal.x).to_le_bytes());
    hasher.update(&normalize_f64_zero(principal.y).to_le_bytes());
    hasher.update(&normalize_f64_zero(principal.z).to_le_bytes());
    Ok(hasher.finalize().to_hex().to_string())
}

fn hash_str(hasher: &mut blake3::Hasher, value: &str) -> Result<(), BomError> {
    let len = u64::try_from(value.len())
        .ok()
        .ok_or(BomError::IntegerOverflow { context: "bom.digest.str_len" })?;
    hasher.update(&len.to_le_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}
