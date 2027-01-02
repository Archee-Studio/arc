use std::collections::{BTreeMap, BTreeSet};

use crate::calculix::block_solver::{BlockCsr, solve_ssor_pcg};
use crate::calculix::c3d10_elem::{
    CENTROID_POINT, EDGE_PAIRS, GAUSS_POINTS, LameParams, assemble_tet10_upper,
    signed_corner_volume, von_mises_at,
};
pub use crate::calculix::deck::{
    C3D10DeckSpec, DeckStep, PreTensionSection, emit_c3d10_multistep_inp,
};
use crate::calculix::{
    ElasticMaterial, FixedConstraint, NodalLoad, linear_static_not_checked,
};
use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct Tet10Mesh {
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<[usize; 10]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tet10StaticCase {
    pub name: String,
    pub mesh: Tet10Mesh,
    pub material: ElasticMaterial,
    pub fixed: Vec<FixedConstraint>,
    pub loads: Vec<NodalLoad>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tet10StaticReport {
    pub case_name: String,
    pub solver: String,
    pub peak_von_mises_pa: f64,
    pub peak_von_mises_mpa: f64,
    pub safety_factor: f64,
    pub max_deflection_m: f64,
    pub node_displacements: Vec<[f64; 3]>,
    pub tet_centroid_von_mises_pa: Vec<f64>,
    pub tet_gauss_von_mises_pa: Vec<[f64; 4]>,
    pub passed_yield: bool,
    pub not_checked: Vec<String>,
}

fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn get_node(nodes: &[[f64; 3]], idx: usize) -> Result<[f64; 3], SimError> {
    nodes
        .get(idx)
        .copied()
        .ok_or_else(|| invalid("mesh.tets", format!("node index {idx} out of bounds")))
}

fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [0.5 * (ax + bx), 0.5 * (ay + by), 0.5 * (az + bz)]
}

pub fn tet4_to_tet10(nodes: &[[f64; 3]], tets: &[[usize; 4]]) -> Result<Tet10Mesh, SimError> {
    if nodes.len() < 4 {
        return Err(invalid("mesh.nodes", "must contain at least 4 nodes".to_owned()));
    }
    if tets.is_empty() {
        return Err(invalid("mesh.tets", "must contain at least 1 tetrahedron".to_owned()));
    }
    for node in nodes {
        for &c in node {
            if !c.is_finite() {
                return Err(SimError::NonFinite {
                    field: "mesh.nodes",
                    value: c,
                });
            }
        }
    }
    let mut out_nodes = nodes.to_vec();
    let mut edge_nodes: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut out_tets = Vec::with_capacity(tets.len());
    for (ti, &tet) in tets.iter().enumerate() {
        let [n0, n1, n2, n3] = tet;
        if n0 == n1 || n0 == n2 || n0 == n3 || n1 == n2 || n1 == n3 || n2 == n3 {
            return Err(invalid("mesh.tets", format!("tet {ti} repeats a node index")));
        }
        let p0 = get_node(nodes, n0)?;
        let p1 = get_node(nodes, n1)?;
        let p2 = get_node(nodes, n2)?;
        let p3 = get_node(nodes, n3)?;
        let vol = signed_corner_volume(p0, p1, p2, p3);
        if !vol.is_finite() || vol <= 0.0 {
            return Err(invalid(
                "mesh.tets",
                format!("tet {ti} has non-positive signed volume {vol}"),
            ));
        }
        let corners = [n0, n1, n2, n3];
        let mut mids = [0_usize; 6];
        for (&(ea, eb), dst) in EDGE_PAIRS.iter().zip(mids.iter_mut()) {
            let a = *corners
                .get(ea)
                .ok_or_else(|| invalid("mesh.tets", "corner index out of bounds".to_owned()))?;
            let b = *corners
                .get(eb)
                .ok_or_else(|| invalid("mesh.tets", "corner index out of bounds".to_owned()))?;
            let key = (a.min(b), a.max(b));
            if let Some(&existing) = edge_nodes.get(&key) {
                *dst = existing;
            } else {
                let mid_idx = out_nodes.len();
                let pa = get_node(nodes, key.0)?;
                let pb = get_node(nodes, key.1)?;
                out_nodes.push(midpoint(pa, pb));
                let _prev = edge_nodes.insert(key, mid_idx);
                *dst = mid_idx;
            }
        }
        let [m4, m5, m6, m7, m8, m9] = mids;
        out_tets.push([n0, n1, n2, n3, m4, m5, m6, m7, m8, m9]);
    }
    let mesh = Tet10Mesh {
        nodes: out_nodes,
        tets: out_tets,
    };
    mesh.validate()?;
    Ok(mesh)
}

impl Tet10Mesh {
    pub fn validate(&self) -> Result<(), SimError> {
        if self.nodes.len() < 10 {
            return Err(invalid("mesh.nodes", "must contain at least 10 nodes".to_owned()));
        }
        if self.tets.is_empty() {
            return Err(invalid("mesh.tets", "must contain at least 1 tetrahedron".to_owned()));
        }
        for node in &self.nodes {
            for &c in node {
                if !c.is_finite() {
                    return Err(SimError::NonFinite {
                        field: "mesh.nodes",
                        value: c,
                    });
                }
            }
        }
        let mut seen = BTreeSet::new();
        for (ti, &tet) in self.tets.iter().enumerate() {
            seen.clear();
            for ni in tet {
                if !seen.insert(ni) {
                    return Err(invalid("mesh.tets", format!("tet {ti} repeats node {ni}")));
                }
                let _pos = get_node(&self.nodes, ni)?;
            }
            let [n0, n1, n2, n3, ..] = tet;
            let vol = signed_corner_volume(
                get_node(&self.nodes, n0)?,
                get_node(&self.nodes, n1)?,
                get_node(&self.nodes, n2)?,
                get_node(&self.nodes, n3)?,
            );
            if !vol.is_finite() || vol <= 0.0 {
                return Err(invalid(
                    "mesh.tets",
                    format!("tet {ti} has non-positive signed volume {vol}"),
                ));
            }
        }
        Ok(())
    }
}

impl Tet10StaticCase {
    pub fn validate(&self) -> Result<(), SimError> {
        if self.name.trim().is_empty() || self.name.contains(['\n', '\r', '\0']) {
            return Err(invalid(
                "case.name",
                "must be non-empty without newlines or NUL".to_owned(),
            ));
        }
        self.mesh.validate()?;
        self.material.validate()?;
        let n_nodes = self.mesh.nodes.len();
        for c in &self.fixed {
            if c.node_index >= n_nodes {
                return Err(invalid(
                    "fixed",
                    format!("node index {} out of bounds", c.node_index),
                ));
            }
        }
        for load in &self.loads {
            if load.node_index >= n_nodes {
                return Err(invalid(
                    "loads",
                    format!("node index {} out of bounds", load.node_index),
                ));
            }
            for &f in &load.force_n {
                if !f.is_finite() {
                    return Err(SimError::NonFinite {
                        field: "loads.force_n",
                        value: f,
                    });
                }
            }
        }
        Ok(())
    }
}

fn gather_coords(nodes: &[[f64; 3]], tet: [usize; 10]) -> Result<[[f64; 3]; 10], SimError> {
    let mut coords = [[0.0_f64; 3]; 10];
    for (dst, ni) in coords.iter_mut().zip(tet.iter().copied()) {
        *dst = get_node(nodes, ni)?;
    }
    Ok(coords)
}

pub fn solve_tet10_static(case: &Tet10StaticCase) -> Result<Tet10StaticReport, SimError> {
    case.validate()?;
    let n_nodes = case.mesh.nodes.len();
    let mut fixed = vec![[false; 3]; n_nodes];
    for c in &case.fixed {
        if let Some(slot) = fixed.get_mut(c.node_index) {
            slot[0] |= c.fix_x;
            slot[1] |= c.fix_y;
            slot[2] |= c.fix_z;
        }
    }
    let mut rhs = vec![[0.0_f64; 3]; n_nodes];
    for load in &case.loads {
        let fr = fixed.get(load.node_index).copied().unwrap_or([true; 3]);
        if let Some(dst) = rhs.get_mut(load.node_index) {
            for (d, (&fv, &is_fixed)) in load.force_n.iter().zip(fr.iter()).enumerate() {
                if !is_fixed
                    && let Some(cell) = dst.get_mut(d)
                {
                    *cell += fv;
                }
            }
        }
    }
    let lame = LameParams::new(case.material.youngs_modulus_pa, case.material.poisson_ratio);
    let mut k = BlockCsr::from_tets(n_nodes, &case.mesh.tets);
    for &tet in &case.mesh.tets {
        let coords = gather_coords(&case.mesh.nodes, tet)?;
        assemble_tet10_upper(&mut k, &fixed, tet, &coords, lame)?;
    }
    k.apply_fixed_diag(&fixed);
    let node_displacements = solve_ssor_pcg(&k, &case.mesh.nodes, &fixed, &rhs, 1e-10, "c3d10")?;
    let mut max_deflection_m = 0.0_f64;
    for &[ux, uy, uz] in &node_displacements {
        let mag = (ux * ux + uy * uy + uz * uz).sqrt();
        if mag > max_deflection_m {
            max_deflection_m = mag;
        }
    }
    let mut tet_centroid_vm = Vec::with_capacity(case.mesh.tets.len());
    let mut tet_gauss_vm = Vec::with_capacity(case.mesh.tets.len());
    let mut peak_von_mises_pa = 0.0_f64;
    for &tet in &case.mesh.tets {
        let coords = gather_coords(&case.mesh.nodes, tet)?;
        let mut disps = [[0.0_f64; 3]; 10];
        for (dst, ni) in disps.iter_mut().zip(tet.iter().copied()) {
            *dst = node_displacements.get(ni).copied().unwrap_or([0.0; 3]);
        }
        let vm_c = von_mises_at(&coords, &disps, lame, CENTROID_POINT)?;
        if vm_c > peak_von_mises_pa {
            peak_von_mises_pa = vm_c;
        }
        tet_centroid_vm.push(vm_c);
        let mut vm_gp = [0.0_f64; 4];
        for (dst, &pt) in vm_gp.iter_mut().zip(GAUSS_POINTS.iter()) {
            let vm = von_mises_at(&coords, &disps, lame, pt)?;
            if vm > peak_von_mises_pa {
                peak_von_mises_pa = vm;
            }
            *dst = vm;
        }
        tet_gauss_vm.push(vm_gp);
    }
    let safety_factor = if peak_von_mises_pa > 0.0 {
        case.material.yield_strength_pa / peak_von_mises_pa
    } else {
        f64::INFINITY
    };
    Ok(Tet10StaticReport {
        case_name: case.name.clone(),
        solver: "arc-c3d10".to_owned(),
        peak_von_mises_pa,
        peak_von_mises_mpa: peak_von_mises_pa * 1e-6,
        safety_factor,
        max_deflection_m,
        node_displacements,
        tet_centroid_von_mises_pa: tet_centroid_vm,
        tet_gauss_von_mises_pa: tet_gauss_vm,
        passed_yield: peak_von_mises_pa <= case.material.yield_strength_pa,
        not_checked: linear_static_not_checked(),
    })
}
