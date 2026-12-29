use std::collections::BTreeSet;

use arc_cad::bim::{
    BimError, BuildingModel, CrossSection, ElementKind, ElementSpec, MaterialGrade, emit_ifc4,
    validate_ifc_guid,
};
use arc_kernel::geom::Vec3;

#[test]
fn slightly_tilted_column_builds_orthonormal_frame() -> Result<(), BimError> {
    let mut model = BuildingModel::new("TiltTest", "Site", "Bldg")?;
    model.add_storey(0, "L0", 0.0)?;
    let _idx = model.add_element(ElementSpec {
        id: 1,
        storey_id: 0,
        name: "COL_BATTERED".to_owned(),
        kind: ElementKind::Column,
        material: MaterialGrade::S355,
        section: CrossSection::HSection {
            depth_m: 0.30,
            width_m: 0.30,
            web_t_m: 0.01,
            flange_t_m: 0.015,
        },
        start: Vec3::new(0.0, 0.0, 0.0),
        end: Vec3::new(0.3, 0.3, 5.0),
        k_eff: 1.0,
        axial_force_n: 100_000.0,
    })?;
    let elem = model.element_by_id(1)?;
    let dot_zx = elem.axis_z.dot(elem.ref_x).abs();
    if dot_zx > 1e-12 {
        return Err(BimError::Format {
            detail: format!("non-orthogonal axis_z/ref_x dot={dot_zx}"),
        });
    }
    Ok(())
}

#[test]
fn ifc4_relationship_entities_have_unique_global_ids() -> Result<(), BimError> {
    let mut model = BuildingModel::new("GuidUniq", "SiteA", "BldgA")?;
    model.add_storey(0, "L0", 0.0)?;
    let _idx = model.add_element(ElementSpec {
        id: 1,
        storey_id: 0,
        name: "COL_1".to_owned(),
        kind: ElementKind::Column,
        material: MaterialGrade::S355,
        section: CrossSection::RectSolid { width_m: 0.3, depth_m: 0.3 },
        start: Vec3::new(0.0, 0.0, 0.0),
        end: Vec3::new(0.0, 0.0, 4.0),
        k_eff: 1.0,
        axial_force_n: 50_000.0,
    })?;
    let ifc = emit_ifc4(&model)?;
    let mut seen = BTreeSet::new();
    let mut root_count = 0_usize;
    for line in ifc.lines() {
        let Some((_lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let is_root = rhs.starts_with("IFCPROJECT(")
            || rhs.starts_with("IFCSITE(")
            || rhs.starts_with("IFCBUILDING(")
            || rhs.starts_with("IFCBUILDINGSTOREY(")
            || rhs.starts_with("IFCCOLUMN(")
            || rhs.starts_with("IFCRELAGGREGATES(")
            || rhs.starts_with("IFCRELCONTAINEDINSPATIALSTRUCTURE(");
        if !is_root {
            continue;
        }
        let Some(open) = rhs.find("('") else {
            continue;
        };
        let Some(rest) = rhs.get(open + 2..) else {
            continue;
        };
        let Some(end) = rest.find('\'') else {
            continue;
        };
        let Some(guid) = rest.get(..end) else {
            continue;
        };
        validate_ifc_guid(guid)?;
        if !seen.insert(guid.to_owned()) {
            return Err(BimError::Format {
                detail: format!("duplicate GlobalId {guid} on {line}"),
            });
        }
        root_count = root_count.saturating_add(1);
    }
    if root_count != 9 {
        return Err(BimError::Format {
            detail: format!("expected 9 IfcRoot entities, got {root_count}"),
        });
    }
    Ok(())
}

#[test]
fn ifc4_escapes_quotes_and_control_chars_in_names() -> Result<(), BimError> {
    let mut model = BuildingModel::new("Proj\n'Inject", "Site\rOne", "Bldg\tA")?;
    model.add_storey(0, "L0\nX", 0.0)?;
    let _idx = model.add_element(ElementSpec {
        id: 1,
        storey_id: 0,
        name: "COL'1\n#999=FAKE();".to_owned(),
        kind: ElementKind::Column,
        material: MaterialGrade::S355,
        section: CrossSection::RectSolid { width_m: 0.3, depth_m: 0.3 },
        start: Vec3::new(0.0, 0.0, 0.0),
        end: Vec3::new(0.0, 0.0, 3.0),
        k_eff: 1.0,
        axial_force_n: 10_000.0,
    })?;
    let ifc = emit_ifc4(&model)?;
    if ifc.contains("\n#999=FAKE();") {
        return Err(BimError::Format {
            detail: "control char injected raw IFC entity line".to_owned(),
        });
    }
    if !ifc.contains("COL''1 #999=FAKE();") {
        return Err(BimError::Format {
            detail: "expected escaped single quote and replaced newline".to_owned(),
        });
    }
    Ok(())
}
