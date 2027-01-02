pub(crate) mod block_coarse;
pub(crate) mod block_solver;
pub(crate) mod brittle;
pub mod c3d10;
pub(crate) mod c3d10_elem;
pub(crate) mod cert;
pub(crate) mod dat;
pub(crate) mod deck;
pub(crate) mod frd;
pub(crate) mod solver;
pub mod thermal_contact;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct TetMesh3D {
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<[usize; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ElasticMaterial {
    pub name: String,
    pub youngs_modulus_pa: f64,
    pub poisson_ratio: f64,
    pub yield_strength_pa: f64,
    pub density_kg_m3: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodalLoad {
    pub node_index: usize,
    pub force_n: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedConstraint {
    pub node_index: usize,
    pub fix_x: bool,
    pub fix_y: bool,
    pub fix_z: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaticFeaCase {
    pub name: String,
    pub mesh: TetMesh3D,
    pub material: ElasticMaterial,
    pub fixed: Vec<FixedConstraint>,
    pub loads: Vec<NodalLoad>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaticFeaReport {
    pub case_name: String,
    pub solver: String,
    pub peak_von_mises_pa: f64,
    pub peak_von_mises_mpa: f64,
    pub safety_factor: f64,
    pub max_deflection_m: f64,
    pub node_displacements: Vec<[f64; 3]>,
    pub tet_von_mises_pa: Vec<f64>,
    pub passed_yield: bool,
    pub not_checked: Vec<String>,
}

#[must_use]
pub fn linear_static_not_checked() -> Vec<String> {
    vec![
        "fatigue (cyclic S-N life)".to_owned(),
        "thermal expansion and steady-state heat transfer".to_owned(),
        "linear and nonlinear buckling".to_owned(),
        "post-yield plasticity".to_owned(),
        "nonlinear contact and bolt preload".to_owned(),
    ]
}

#[must_use]
pub fn von_mises_stress(sxx: f64, syy: f64, szz: f64, sxy: f64, syz: f64, sxz: f64) -> f64 {
    let (d1, d2, d3) = (sxx - syy, syy - szz, szz - sxx);
    (0.5 * (d1 * d1 + d2 * d2 + d3 * d3) + 3.0 * (sxy * sxy + syz * syz + sxz * sxz))
        .max(0.0)
        .sqrt()
}

fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn usize_to_f64(value: usize, field: &'static str) -> Result<f64, SimError> {
    let n = u32::try_from(value)
        .map_err(|_e| invalid(field, format!("count {value} exceeds u32 range")))?;
    Ok(f64::from(n))
}

fn node_pos(nodes: &[[f64; 3]], idx: usize) -> Result<[f64; 3], SimError> {
    nodes
        .get(idx)
        .copied()
        .ok_or_else(|| invalid("tet", format!("node index {idx} out of bounds")))
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add_one(id: usize, field: &'static str) -> Result<usize, SimError> {
    id.checked_add(1).ok_or_else(|| invalid(field, "overflow".to_owned()))
}

impl TetMesh3D {
    pub fn signed_tet_volume(&self, [i0, i1, i2, i3]: [usize; 4]) -> Result<f64, SimError> {
        let p0 = node_pos(&self.nodes, i0)?;
        let e1 = sub3(node_pos(&self.nodes, i1)?, p0);
        let e2 = sub3(node_pos(&self.nodes, i2)?, p0);
        let e3 = sub3(node_pos(&self.nodes, i3)?, p0);
        Ok(dot3(cross3(e1, e2), e3) / 6.0)
    }

    pub fn validate(&self) -> Result<(), SimError> {
        if self.nodes.len() < 4 {
            return Err(invalid("mesh.nodes", "must contain at least 4 nodes".to_owned()));
        }
        if self.tets.is_empty() {
            return Err(invalid("mesh.tets", "must contain at least 1 tetrahedron".to_owned()));
        }
        for node in &self.nodes {
            for &c in node {
                if !c.is_finite() {
                    return Err(SimError::NonFinite { field: "mesh.nodes", value: c });
                }
            }
        }
        for (ti, &tet) in self.tets.iter().enumerate() {
            let [a, b, c, d] = tet;
            if a == b || a == c || a == d || b == c || b == d || c == d {
                return Err(invalid("mesh.tets", format!("tet {ti} repeats a node index")));
            }
            let vol = self.signed_tet_volume(tet)?;
            if !vol.is_finite() || vol <= 0.0 {
                return Err(invalid(
                    "mesh.tets",
                    format!("tet {ti} has non-positive signed volume {vol}"),
                ));
            }
        }
        Ok(())
    }

    pub fn make_box_tet_mesh(
        lx: f64,
        ly: f64,
        lz: f64,
        nx: usize,
        ny: usize,
        nz: usize,
    ) -> Result<Self, SimError> {
        for (field, val) in [("lx", lx), ("ly", ly), ("lz", lz)] {
            if !val.is_finite() || val <= 0.0 {
                return Err(invalid(field, "must be finite and > 0".to_owned()));
            }
        }
        if nx == 0 || ny == 0 || nz == 0 {
            return Err(invalid("divisions", "nx, ny, nz must all be >= 1".to_owned()));
        }
        let (nxf, nyf, nzf) = (
            usize_to_f64(nx, "nx")?,
            usize_to_f64(ny, "ny")?,
            usize_to_f64(nz, "nz")?,
        );
        let sy = add_one(nx, "nx")?;
        let ny1 = add_one(ny, "ny")?;
        let nz1 = add_one(nz, "nz")?;
        let sz = sy.checked_mul(ny1).ok_or_else(|| invalid("divisions", "overflow".to_owned()))?;
        let n_nodes = sz
            .checked_mul(nz1)
            .ok_or_else(|| invalid("divisions", "overflow".to_owned()))?;
        let mut nodes = Vec::with_capacity(n_nodes);
        for iz in 0..=nz {
            let z = lz * usize_to_f64(iz, "iz")? / nzf;
            for iy in 0..=ny {
                let y = ly * usize_to_f64(iy, "iy")? / nyf;
                for ix in 0..=nx {
                    nodes.push([lx * usize_to_f64(ix, "ix")? / nxf, y, z]);
                }
            }
        }
        let n_tets = nx
            .checked_mul(ny)
            .and_then(|v| v.checked_mul(nz))
            .and_then(|v| v.checked_mul(5))
            .ok_or_else(|| invalid("divisions", "overflow".to_owned()))?;
        let mut tets = Vec::with_capacity(n_tets);
        let idx = |ix: usize, iy: usize, iz: usize| ix + iy * sy + iz * sz;
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let v000 = idx(ix, iy, iz);
                    let v100 = idx(ix + 1, iy, iz);
                    let v110 = idx(ix + 1, iy + 1, iz);
                    let v010 = idx(ix, iy + 1, iz);
                    let v001 = idx(ix, iy, iz + 1);
                    let v101 = idx(ix + 1, iy, iz + 1);
                    let v111 = idx(ix + 1, iy + 1, iz + 1);
                    let v011 = idx(ix, iy + 1, iz + 1);
                    let cell = if (ix + iy + iz) % 2 == 0 {
                        [
                            [v000, v100, v010, v001],
                            [v100, v110, v010, v111],
                            [v100, v111, v001, v101],
                            [v010, v011, v001, v111],
                            [v100, v111, v010, v001],
                        ]
                    } else {
                        [
                            [v100, v110, v000, v101],
                            [v010, v000, v110, v011],
                            [v001, v011, v101, v000],
                            [v111, v101, v011, v110],
                            [v000, v110, v011, v101],
                        ]
                    };
                    tets.extend(cell);
                }
            }
        }
        let mesh = Self { nodes, tets };
        mesh.validate()?;
        Ok(mesh)
    }
}

impl ElasticMaterial {
    pub fn validate(&self) -> Result<(), SimError> {
        if self.name.trim().is_empty() || self.name.contains([',', '\n', '\r', '\0']) {
            return Err(invalid(
                "material.name",
                "must be non-empty without commas, newlines, or NUL bytes".to_owned(),
            ));
        }
        if !self.youngs_modulus_pa.is_finite() || self.youngs_modulus_pa <= 0.0 {
            return Err(invalid("material.youngs_modulus_pa", "must be finite and > 0".to_owned()));
        }
        if !self.poisson_ratio.is_finite() || self.poisson_ratio < 0.0 || self.poisson_ratio >= 0.5 {
            return Err(invalid("material.poisson_ratio", "must be finite in [0, 0.5)".to_owned()));
        }
        if !self.yield_strength_pa.is_finite() || self.yield_strength_pa <= 0.0 {
            return Err(invalid("material.yield_strength_pa", "must be finite and > 0".to_owned()));
        }
        if !self.density_kg_m3.is_finite() || self.density_kg_m3 < 0.0 {
            return Err(invalid("material.density_kg_m3", "must be finite and >= 0".to_owned()));
        }
        Ok(())
    }
}

impl StaticFeaCase {
    pub fn validate(&self) -> Result<(), SimError> {
        if self.name.trim().is_empty() || self.name.contains(['\n', '\r', '\0']) {
            return Err(invalid("case.name", "must be non-empty without newlines or NUL".to_owned()));
        }
        self.mesh.validate()?;
        self.material.validate()?;
        let n_nodes = self.mesh.nodes.len();
        for c in &self.fixed {
            if c.node_index >= n_nodes {
                return Err(invalid("fixed", format!("node index {} out of bounds", c.node_index)));
            }
        }
        for load in &self.loads {
            if load.node_index >= n_nodes {
                return Err(invalid("loads", format!("node index {} out of bounds", load.node_index)));
            }
            for &f in &load.force_n {
                if !f.is_finite() {
                    return Err(SimError::NonFinite { field: "loads.force_n", value: f });
                }
            }
        }
        Ok(())
    }
}

pub fn emit_calculix_inp(case: &StaticFeaCase) -> Result<String, SimError> {
    case.validate()?;
    let mut out = String::new();
    let _w = writeln!(out, "*HEADING\n{}\n*NODE, NSET=NALL", case.name);
    for (i, &[x, y, z]) in case.mesh.nodes.iter().enumerate() {
        let id = add_one(i, "node_id")?;
        let _w = writeln!(out, "{id}, {x:.12e}, {y:.12e}, {z:.12e}");
    }
    let _w = writeln!(out, "*ELEMENT, TYPE=C3D4, ELSET=EALL");
    for (i, &[a, b, c, d]) in case.mesh.tets.iter().enumerate() {
        let _w = writeln!(
            out,
            "{}, {}, {}, {}, {}",
            add_one(i, "elem_id")?,
            add_one(a, "node_id")?,
            add_one(b, "node_id")?,
            add_one(c, "node_id")?,
            add_one(d, "node_id")?
        );
    }
    let mat = case.material.name.replace([' ', '\t'], "_");
    let _w = writeln!(
        out,
        "*SOLID SECTION, ELSET=EALL, MATERIAL={mat}\n*MATERIAL, NAME={mat}\n*ELASTIC\n{:.12e}, {:.12e}",
        case.material.youngs_modulus_pa, case.material.poisson_ratio
    );
    if case.material.density_kg_m3 > 0.0 {
        let _w = writeln!(out, "*DENSITY\n{:.12e}", case.material.density_kg_m3);
    }
    if !case.fixed.is_empty() {
        let mut bc_ids = BTreeSet::new();
        for c in &case.fixed {
            if c.fix_x || c.fix_y || c.fix_z {
                let _ins = bc_ids.insert(add_one(c.node_index, "node_id")?);
            }
        }
        if !bc_ids.is_empty() {
            let _w = writeln!(out, "*NSET, NSET=ARC_BC");
            let mut col = 0_usize;
            for id in &bc_ids {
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
        let _w = writeln!(out, "*BOUNDARY");
        for c in &case.fixed {
            let id = add_one(c.node_index, "node_id")?;
            for (dof, on) in [(1, c.fix_x), (2, c.fix_y), (3, c.fix_z)] {
                if on {
                    let _w = writeln!(out, "{id}, {dof}, {dof}");
                }
            }
        }
    }
    let _w = writeln!(out, "*STEP\n*STATIC");
    if !case.loads.is_empty() {
        let _w = writeln!(out, "*CLOAD");
        for load in &case.loads {
            let id = add_one(load.node_index, "node_id")?;
            for (di, &fv) in load.force_n.iter().enumerate() {
                if fv != 0.0 {
                    let _w = writeln!(out, "{id}, {}, {fv:.12e}", di + 1);
                }
            }
        }
    }
    if case.fixed.iter().any(|c| c.fix_x || c.fix_y || c.fix_z) {
        let _w = writeln!(out, "*NODE PRINT, NSET=ARC_BC, GLOBAL=YES, TOTALS=ONLY\nRF");
    }
    let _w = writeln!(out, "*NODE FILE\nU\n*EL FILE\nS\n*END STEP");
    Ok(out)
}

pub(crate) fn finalize_report(
    case: &StaticFeaCase,
    solver: &str,
    node_displacements: Vec<[f64; 3]>,
    tet_von_mises_pa: Vec<f64>,
    mut peak_von_mises_pa: f64,
    max_deflection_m: f64,
) -> StaticFeaReport {
    for &vm in &tet_von_mises_pa {
        if vm > peak_von_mises_pa {
            peak_von_mises_pa = vm;
        }
    }
    let safety_factor = if peak_von_mises_pa > 0.0 {
        case.material.yield_strength_pa / peak_von_mises_pa
    } else {
        f64::INFINITY
    };
    StaticFeaReport {
        case_name: case.name.clone(),
        solver: solver.to_owned(),
        peak_von_mises_pa,
        peak_von_mises_mpa: peak_von_mises_pa * 1e-6,
        safety_factor,
        max_deflection_m,
        node_displacements,
        tet_von_mises_pa,
        passed_yield: peak_von_mises_pa <= case.material.yield_strength_pa,
        not_checked: linear_static_not_checked(),
    }
}
