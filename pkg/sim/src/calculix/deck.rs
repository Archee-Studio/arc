use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::calculix::c3d10::Tet10Mesh;
use crate::calculix::{ElasticMaterial, FixedConstraint, NodalLoad};
use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct PreTensionSection {
    pub name: String,
    pub node_indices: Vec<usize>,
    pub axis: [f64; 3],
    pub preload_n: f64,
    pub lock_after_step: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeckStep {
    Static {
        loads: Vec<NodalLoad>,
        nlgeom: bool,
        include_rf: bool,
    },
    Buckle {
        modes: u32,
        loads: Vec<NodalLoad>,
    },
    Frequency {
        modes: u32,
        storage: bool,
    },
    PreTension {
        section: PreTensionSection,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct C3D10DeckSpec {
    pub name: String,
    pub mesh: Tet10Mesh,
    pub material: ElasticMaterial,
    pub fixed: Vec<FixedConstraint>,
    pub steps: Vec<DeckStep>,
}

fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn add_one(id: usize, field: &'static str) -> Result<usize, SimError> {
    id.checked_add(1).ok_or_else(|| invalid(field, "overflow".to_owned()))
}

fn write_cloads(out: &mut String, loads: &[NodalLoad], n_nodes: usize) -> Result<(), SimError> {
    if loads.is_empty() {
        return Ok(());
    }
    let _w = writeln!(out, "*CLOAD");
    for load in loads {
        if load.node_index >= n_nodes {
            return Err(invalid("loads", format!("node index {} out of bounds", load.node_index)));
        }
        let id = add_one(load.node_index, "node_id")?;
        for (di, &fv) in load.force_n.iter().enumerate() {
            if !fv.is_finite() {
                return Err(SimError::NonFinite { field: "loads.force_n", value: fv });
            }
            if fv != 0.0 {
                let _w = writeln!(out, "{id}, {}, {fv:.12e}", di + 1);
            }
        }
    }
    Ok(())
}

fn write_id_list(out: &mut String, ids: &BTreeSet<usize>) {
    let mut col = 0_usize;
    for id in ids {
        if col > 0 {
            let _w = write!(out, ", ");
        }
        let _w = write!(out, "{id}");
        col += 1;
        if col == 16 {
            let _w = writeln!(out);
            col = 0;
        }
    }
    if col > 0 {
        let _w = writeln!(out);
    }
}

pub fn emit_c3d10_multistep_inp(spec: &C3D10DeckSpec) -> Result<String, SimError> {
    if spec.name.trim().is_empty() || spec.name.contains(['\n', '\r', '\0']) {
        return Err(invalid("deck.name", "must be non-empty without newlines or NUL".to_owned()));
    }
    spec.mesh.validate()?;
    spec.material.validate()?;
    if spec.steps.is_empty() {
        return Err(invalid("deck.steps", "must contain at least one analysis step".to_owned()));
    }
    let n_nodes = spec.mesh.nodes.len();
    let mut next_extra_id = add_one(n_nodes, "node_id")?;
    let mut pretension_refs: Vec<(usize, &PreTensionSection)> = Vec::new();
    for step in &spec.steps {
        if let DeckStep::PreTension { section } = step {
            if section.name.trim().is_empty() || section.name.contains([',', '\n', '\r', '\0']) {
                return Err(invalid(
                    "pretension.name",
                    "must be non-empty without commas, newlines, or NUL".to_owned(),
                ));
            }
            if section.node_indices.is_empty() {
                return Err(invalid(
                    "pretension.node_indices",
                    "must contain at least one cut-section node".to_owned(),
                ));
            }
            if !section.preload_n.is_finite() {
                return Err(SimError::NonFinite {
                    field: "pretension.preload_n",
                    value: section.preload_n,
                });
            }
            let axis_norm = (section.axis[0] * section.axis[0]
                + section.axis[1] * section.axis[1]
                + section.axis[2] * section.axis[2])
                .sqrt();
            if !axis_norm.is_finite() || axis_norm <= 0.0 {
                return Err(invalid(
                    "pretension.axis",
                    "bolt preload axis must be non-zero and finite".to_owned(),
                ));
            }
            for &idx in &section.node_indices {
                if idx >= n_nodes {
                    return Err(invalid(
                        "pretension.node_indices",
                        format!("node index {idx} out of bounds"),
                    ));
                }
            }
            pretension_refs.push((next_extra_id, section));
            next_extra_id = next_extra_id
                .checked_add(1)
                .ok_or_else(|| invalid("node_id", "overflow".to_owned()))?;
        }
    }

    let mut out = String::new();
    let _w = writeln!(out, "*HEADING\n{}\n*NODE, NSET=NALL", spec.name);
    for (i, &[x, y, z]) in spec.mesh.nodes.iter().enumerate() {
        let id = add_one(i, "node_id")?;
        let _w = writeln!(out, "{id}, {x:.12e}, {y:.12e}, {z:.12e}");
    }
    for &(ref_id, _sec) in &pretension_refs {
        let _w = writeln!(out, "{ref_id}, 0.0, 0.0, 0.0");
    }

    let _w = writeln!(out, "*ELEMENT, TYPE=C3D10, ELSET=EALL");
    for (i, tet) in spec.mesh.tets.iter().enumerate() {
        let eid = add_one(i, "elem_id")?;
        let [n0, n1, n2, n3, n4, n5, n6, n7, n8, n9] = *tet;
        let _w = writeln!(
            out,
            "{eid}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}",
            add_one(n0, "node_id")?,
            add_one(n1, "node_id")?,
            add_one(n2, "node_id")?,
            add_one(n3, "node_id")?,
            add_one(n4, "node_id")?,
            add_one(n5, "node_id")?,
            add_one(n6, "node_id")?,
            add_one(n7, "node_id")?,
            add_one(n8, "node_id")?,
            add_one(n9, "node_id")?
        );
    }

    let mat = spec.material.name.replace([' ', '\t'], "_");
    let _w = writeln!(
        out,
        "*SOLID SECTION, ELSET=EALL, MATERIAL={mat}\n*MATERIAL, NAME={mat}\n*ELASTIC\n{:.12e}, {:.12e}",
        spec.material.youngs_modulus_pa, spec.material.poisson_ratio
    );
    if spec.material.density_kg_m3 > 0.0 {
        let _w = writeln!(out, "*DENSITY\n{:.12e}", spec.material.density_kg_m3);
    }

    for &(ref_id, sec) in &pretension_refs {
        let surf_name = sec.name.replace([' ', '\t'], "_");
        let faces = crate::calculix::thermal_contact::derive_element_faces_from_nodes(
            &spec.mesh,
            &sec.node_indices,
            sec.axis,
        )?;
        let _w = writeln!(out, "*SURFACE, TYPE=ELEMENT, NAME={surf_name}_S");
        for ef in &faces {
            let eid = add_one(ef.elem_index, "elem_id")?;
            let _w = writeln!(out, "{eid}, S{}", ef.face_id);
        }
        let _w = writeln!(
            out,
            "*PRE-TENSION SECTION, SURFACE={surf_name}_S, NODE={ref_id}"
        );
        let norm = (sec.axis[0] * sec.axis[0]
            + sec.axis[1] * sec.axis[1]
            + sec.axis[2] * sec.axis[2])
            .sqrt();
        let _w = writeln!(
            out,
            "{:.12e}, {:.12e}, {:.12e}",
            sec.axis[0] / norm,
            sec.axis[1] / norm,
            sec.axis[2] / norm
        );
    }

    let has_bc = spec.fixed.iter().any(|c| c.fix_x || c.fix_y || c.fix_z);
    if has_bc {
        let mut bc_ids = BTreeSet::new();
        for c in &spec.fixed {
            if c.node_index >= n_nodes {
                return Err(invalid("fixed", format!("node index {} out of bounds", c.node_index)));
            }
            if c.fix_x || c.fix_y || c.fix_z {
                let _ins = bc_ids.insert(add_one(c.node_index, "node_id")?);
            }
        }
        let _w = writeln!(out, "*NSET, NSET=ARC_BC");
        write_id_list(&mut out, &bc_ids);
        let _w = writeln!(out, "*BOUNDARY");
        for c in &spec.fixed {
            let id = add_one(c.node_index, "node_id")?;
            for (dof, on) in [(1, c.fix_x), (2, c.fix_y), (3, c.fix_z)] {
                if on {
                    let _w = writeln!(out, "{id}, {dof}, {dof}");
                }
            }
        }
    }

    let mut lock_ref_ids: Vec<usize> = Vec::new();
    let mut pt_cursor = 0_usize;
    for step in &spec.steps {
        match step {
            DeckStep::PreTension { section } => {
                let Some(&(ref_id, _)) = pretension_refs.get(pt_cursor) else {
                    return Err(invalid("pretension", "internal reference mismatch".to_owned()));
                };
                pt_cursor += 1;
                let _w = writeln!(out, "*STEP\n*STATIC\n*CLOAD\n{ref_id}, 1, {:.12e}", section.preload_n);
                let _w = writeln!(out, "*NODE FILE\nU\n*END STEP");
                if section.lock_after_step {
                    lock_ref_ids.push(ref_id);
                }
            }
            DeckStep::Static { loads, nlgeom, include_rf } => {
                if *nlgeom {
                    let _w = writeln!(out, "*STEP, NLGEOM\n*STATIC");
                } else {
                    let _w = writeln!(out, "*STEP\n*STATIC");
                }
                if !lock_ref_ids.is_empty() {
                    let _w = writeln!(out, "*BOUNDARY, FIXED");
                    for &rid in &lock_ref_ids {
                        let _w = writeln!(out, "{rid}, 1, 1");
                    }
                    lock_ref_ids.clear();
                }
                write_cloads(&mut out, loads, n_nodes)?;
                if *include_rf && has_bc {
                    let _w = writeln!(out, "*NODE PRINT, NSET=ARC_BC, GLOBAL=YES, TOTALS=ONLY\nRF");
                }
                let _w = writeln!(out, "*NODE FILE\nU\n*EL FILE\nS\n*END STEP");
            }
            DeckStep::Buckle { modes, loads } => {
                if *modes == 0 {
                    return Err(invalid("buckle.modes", "must be >= 1".to_owned()));
                }
                let _w = writeln!(out, "*STEP, PERTURBATION\n*BUCKLE\n{modes}");
                write_cloads(&mut out, loads, n_nodes)?;
                let _w = writeln!(out, "*NODE FILE\nU\n*END STEP");
            }
            DeckStep::Frequency { modes, storage } => {
                if *modes == 0 {
                    return Err(invalid("frequency.modes", "must be >= 1".to_owned()));
                }
                if *storage {
                    let _w = writeln!(out, "*STEP, PERTURBATION\n*FREQUENCY, STORAGE=YES\n{modes}");
                } else {
                    let _w = writeln!(out, "*STEP, PERTURBATION\n*FREQUENCY\n{modes}");
                }
                let _w = writeln!(out, "*NODE FILE\nU\n*END STEP");
            }
        }
    }
    Ok(out)
}
