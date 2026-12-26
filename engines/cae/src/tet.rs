use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::vtk::VtkError;

pub mod c3d10;
pub mod mesh;
pub mod solve;
pub mod stress;

pub use mesh::{
    apply_face_traction_on_plane, extract_boundary_faces, fix_nodes, fix_plane,
    generate_annular_ring, generate_box, generate_clevis, generate_plate_with_hole,
    select_nodes_on_plane, signed_volume, validate_mesh, voxelize_sdf, voxelize_surface_skin,
};
pub use solve::{CsrMatrix, assemble_stiffness, element_stiffness_12x12, solve_linear_static};
pub use stress::{
    compute_gci, compute_stress_report, detect_stress_spikes, export_tet_vtu, to_vtk_mesh,
};

#[derive(Clone, Debug, Error, PartialEq)]
pub enum TetError {
    #[error("tetrahedral mesh has no nodes or elements")]
    EmptyMesh,
    #[error("invalid material parameter: {0}")]
    InvalidMaterial(&'static str),
    #[error("element {element} references node {node} outside 0..{node_count}")]
    InvalidNodeIndex {
        element: usize,
        node: usize,
        node_count: usize,
    },
    #[error("element {element} repeats a node index")]
    DuplicateNode { element: usize },
    #[error("element {element} has non-positive signed volume {signed_volume}")]
    DegenerateElement { element: usize, signed_volume: f64 },
    #[error("voxel grid dimensions must be positive")]
    ZeroDimension,
    #[error("invalid mesh domain: {0}")]
    InvalidDomain(&'static str),
    #[error("invalid boundary condition: {0}")]
    InvalidBoundaryCondition(&'static str),
    #[error("at least one Dirichlet boundary condition is required")]
    NoFixedDofs,
    #[error("non-positive diagonal entry at degree of freedom {dof}")]
    NonPositiveDiagonal { dof: usize },
    #[error(
        "PCG solver did not converge in {iterations} iterations (rel residual {relative_residual})"
    )]
    DidNotConverge {
        iterations: usize,
        relative_residual: f64,
    },
    #[error("non-finite value encountered during solve or stress recovery")]
    NonFiniteResult,
    #[error("invalid grid convergence input: {0}")]
    InvalidGci(&'static str),
    #[error(transparent)]
    Vtk(#[from] VtkError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HexSplitMode {
    FiveTet,
    SixTet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DofAxis {
    X,
    Y,
    Z,
}

impl DofAxis {
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolidMaterial {
    pub youngs_modulus_pa: f64,
    pub poisson_ratio: f64,
    pub yield_strength_pa: f64,
    pub density_kg_m3: f64,
}

impl SolidMaterial {
    pub fn new(
        youngs_modulus_pa: f64,
        poisson_ratio: f64,
        yield_strength_pa: f64,
        density_kg_m3: f64,
    ) -> Result<Self, TetError> {
        let mat = Self {
            youngs_modulus_pa,
            poisson_ratio,
            yield_strength_pa,
            density_kg_m3,
        };
        mat.validate()?;
        Ok(mat)
    }

    #[must_use]
    pub const fn steel_a36() -> Self {
        Self {
            youngs_modulus_pa: 200.0e9,
            poisson_ratio: 0.3,
            yield_strength_pa: 250.0e6,
            density_kg_m3: 7850.0,
        }
    }

    #[must_use]
    pub const fn aluminum_6061_t6() -> Self {
        Self {
            youngs_modulus_pa: 69.0e9,
            poisson_ratio: 0.33,
            yield_strength_pa: 276.0e6,
            density_kg_m3: 2700.0,
        }
    }

    pub fn validate(self) -> Result<(), TetError> {
        if !self.youngs_modulus_pa.is_finite() || self.youngs_modulus_pa <= 0.0 {
            return Err(TetError::InvalidMaterial(
                "Young's modulus must be positive",
            ));
        }
        if !self.poisson_ratio.is_finite()
            || self.poisson_ratio <= -1.0
            || self.poisson_ratio >= 0.5
        {
            return Err(TetError::InvalidMaterial(
                "Poisson's ratio must lie strictly in (-1, 0.5)",
            ));
        }
        if !self.yield_strength_pa.is_finite() || self.yield_strength_pa <= 0.0 {
            return Err(TetError::InvalidMaterial("yield strength must be positive"));
        }
        if !self.density_kg_m3.is_finite() || self.density_kg_m3 < 0.0 {
            return Err(TetError::InvalidMaterial("density must be non-negative"));
        }
        Ok(())
    }

    #[must_use]
    pub fn lame_constants(self) -> (f64, f64) {
        let e = self.youngs_modulus_pa;
        let nu = self.poisson_ratio;
        let mu = e / (2.0 * (1.0 + nu));
        let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        (lambda, mu)
    }

    #[must_use]
    pub fn elasticity_matrix_6x6(self) -> [[f64; 6]; 6] {
        let (lambda, mu) = self.lame_constants();
        let c1 = lambda + 2.0 * mu;
        [
            [c1, lambda, lambda, 0.0, 0.0, 0.0],
            [lambda, c1, lambda, 0.0, 0.0, 0.0],
            [lambda, lambda, c1, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, mu, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, mu, 0.0],
            [0.0, 0.0, 0.0, 0.0, 0.0, mu],
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TetMesh {
    pub nodes: Vec<[f64; 3]>,
    pub elements: Vec<[usize; 4]>,
}

impl TetMesh {
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn element_count(&self) -> usize {
        self.elements.len()
    }

    #[must_use]
    pub fn dof_count(&self) -> usize {
        self.nodes.len().saturating_mul(3)
    }

    #[must_use]
    pub fn bbox(&self) -> Option<([f64; 3], [f64; 3])> {
        let first = *self.nodes.first()?;
        let mut lo = first;
        let mut hi = first;
        for &[x, y, z] in &self.nodes {
            lo = [lo[0].min(x), lo[1].min(y), lo[2].min(z)];
            hi = [hi[0].max(x), hi[1].max(y), hi[2].max(z)];
        }
        Some((lo, hi))
    }

    pub fn validate(&self) -> Result<MeshQuality, TetError> {
        validate_mesh(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshQuality {
    pub element_count: usize,
    pub min_signed_volume: f64,
    pub max_signed_volume: f64,
    pub total_volume: f64,
    pub min_radius_ratio: f64,
    pub max_aspect_ratio: f64,
    pub inverted_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoundaryFace {
    pub nodes: [usize; 3],
    pub element: usize,
    pub outward_normal: [f64; 3],
    pub area: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DirichletBc {
    pub node: usize,
    pub dof: DofAxis,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodalLoad {
    pub node: usize,
    pub force: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceTraction {
    pub face_nodes: [usize; 3],
    pub traction_pa: [f64; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    pub fixed: Vec<DirichletBc>,
    pub nodal_loads: Vec<NodalLoad>,
    pub tractions: Vec<FaceTraction>,
    pub gravity: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolverConfig {
    pub max_iterations: usize,
    pub rel_tol: f64,
    pub abs_tol: f64,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            max_iterations: 25_000,
            rel_tol: 1.0e-12,
            abs_tol: 1.0e-15,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TetSolution {
    pub displacements: Vec<[f64; 3]>,
    pub reactions: Vec<[f64; 3]>,
    pub total_applied_force: [f64; 3],
    pub total_reaction_force: [f64; 3],
    pub equilibrium_rel_err: f64,
    pub strain_energy: f64,
    pub work_done: f64,
    pub energy_rel_err: f64,
    pub iterations: usize,
    pub relative_residual: f64,
    pub converged: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CauchyStress {
    pub xx: f64,
    pub yy: f64,
    pub zz: f64,
    pub xy: f64,
    pub yz: f64,
    pub zx: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConstraintKind {
    Free,
    Constrained,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpikeFlag {
    pub node: usize,
    pub node_vm_pa: f64,
    pub neighbor_median_vm_pa: f64,
    pub ratio: f64,
    pub constraint: ConstraintKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GciResult {
    pub coarse_h: f64,
    pub medium_h: f64,
    pub fine_h: f64,
    pub observed_order: f64,
    pub gci_fine_pct: f64,
    pub asymptotic_ratio: f64,
    pub converged: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StressReport {
    pub element_stress: Vec<CauchyStress>,
    pub element_vm_pa: Vec<f64>,
    pub element_volumes: Vec<f64>,
    pub nodal_stress: Vec<CauchyStress>,
    pub nodal_vm_pa: Vec<f64>,
    pub nodal_principal_pa: Vec<[f64; 3]>,
    pub nodal_safety_factor: Vec<f64>,
    pub max_element_vm_pa: f64,
    pub max_nodal_vm_pa: f64,
    pub max_nodal_node: usize,
    pub min_safety_factor: f64,
    pub spike_flags: Vec<SpikeFlag>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TetAnalysis {
    pub quality: MeshQuality,
    pub solution: TetSolution,
    pub stress: StressReport,
}

pub fn analyze_tet(
    mesh: &TetMesh,
    material: SolidMaterial,
    loads: &LoadCase,
    config: SolverConfig,
) -> Result<TetAnalysis, TetError> {
    let quality = validate_mesh(mesh)?;
    let solution = solve_linear_static(mesh, material, loads, config)?;
    let stress = compute_stress_report(mesh, material, loads, &solution.displacements)?;
    Ok(TetAnalysis {
        quality,
        solution,
        stress,
    })
}

#[cfg(test)]
#[path = "tet.test.rs"]
mod tests;
