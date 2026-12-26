use std::f64::consts::PI;

use crate::vtk::{VtkCell, VtkField, VtkMesh, VtkTensor, VtkVector, export_vtu_xml};

use super::solve::{element_nodes, tet_grad_and_volume};
use super::{
    CauchyStress, ConstraintKind, GciResult, LoadCase, SolidMaterial, SpikeFlag, StressReport,
    TetAnalysis, TetError, TetMesh,
};

impl CauchyStress {
    #[must_use]
    pub const fn as_array(self) -> [f64; 6] {
        [self.xx, self.yy, self.zz, self.xy, self.yz, self.zx]
    }

    #[must_use]
    pub fn from_array(a: [f64; 6]) -> Self {
        Self {
            xx: a[0],
            yy: a[1],
            zz: a[2],
            xy: a[3],
            yz: a[4],
            zx: a[5],
        }
    }

    #[must_use]
    pub fn hydrostatic(self) -> f64 {
        (self.xx + self.yy + self.zz) / 3.0
    }

    #[must_use]
    pub fn von_mises(self) -> f64 {
        let dxy = self.xx - self.yy;
        let dyz = self.yy - self.zz;
        let dzx = self.zz - self.xx;
        let s2 = self.xy * self.xy + self.yz * self.yz + self.zx * self.zx;
        (0.5 * (dxy * dxy + dyz * dyz + dzx * dzx + 6.0 * s2)).sqrt()
    }

    #[must_use]
    pub fn principal_stresses(self) -> [f64; 3] {
        let q = self.hydrostatic();
        let b00 = self.xx - q;
        let b11 = self.yy - q;
        let b22 = self.zz - q;
        let b01 = self.xy;
        let b12 = self.yz;
        let b02 = self.zx;
        let p2 =
            (b00 * b00 + b11 * b11 + b22 * b22 + 2.0 * (b01 * b01 + b12 * b12 + b02 * b02)) / 6.0;
        let p = p2.sqrt();
        let scale = self
            .xx
            .abs()
            .max(self.yy.abs())
            .max(self.zz.abs())
            .max(self.xy.abs())
            .max(self.yz.abs())
            .max(self.zx.abs());
        if p <= 1.0e-15 * scale.max(1.0e-30) {
            return [q, q, q];
        }
        let inv_p = 1.0 / p;
        let c00 = b00 * inv_p;
        let c11 = b11 * inv_p;
        let c22 = b22 * inv_p;
        let c01 = b01 * inv_p;
        let c12 = b12 * inv_p;
        let c02 = b02 * inv_p;
        let det = c00 * (c11 * c22 - c12 * c12) - c01 * (c01 * c22 - c12 * c02)
            + c02 * (c01 * c12 - c11 * c02);
        let r = (0.5 * det).clamp(-1.0, 1.0);
        let phi = r.acos() / 3.0;
        let e1 = q + 2.0 * p * phi.cos();
        let e3 = q + 2.0 * p * (phi + 2.0 * PI / 3.0).cos();
        let e2 = 3.0 * q - e1 - e3;
        let mut s = [e1, e2, e3];
        s.sort_by(|a, b| b.total_cmp(a));
        s
    }

    #[must_use]
    pub fn max_shear(self) -> f64 {
        let [s1, _, s3] = self.principal_stresses();
        0.5 * (s1 - s3)
    }

    #[must_use]
    pub const fn to_vtk_tensor(self) -> VtkTensor {
        VtkTensor::new(self.xx, self.yy, self.zz, self.xy, self.yz, self.zx)
    }
}

fn element_cauchy_stress(
    grads: [[f64; 3]; 4],
    u: [[f64; 3]; 4],
    lambda: f64,
    mu: f64,
) -> CauchyStress {
    let mut exx = 0.0_f64;
    let mut eyy = 0.0_f64;
    let mut ezz = 0.0_f64;
    let mut gxy = 0.0_f64;
    let mut gyz = 0.0_f64;
    let mut gzx = 0.0_f64;
    for ([bx, by, bz], [ux, uy, uz]) in grads.iter().zip(u) {
        exx += bx * ux;
        eyy += by * uy;
        ezz += bz * uz;
        gxy += by * ux + bx * uy;
        gyz += bz * uy + by * uz;
        gzx += bz * ux + bx * uz;
    }
    let trace = exx + eyy + ezz;
    let two_mu = 2.0 * mu;
    CauchyStress {
        xx: lambda * trace + two_mu * exx,
        yy: lambda * trace + two_mu * eyy,
        zz: lambda * trace + two_mu * ezz,
        xy: mu * gxy,
        yz: mu * gyz,
        zx: mu * gzx,
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n == 0 {
        return 0.0;
    }
    let mid = n / 2;
    if n & 1 == 1 {
        values.get(mid).copied().unwrap_or(0.0)
    } else {
        let a = values.get(mid - 1).copied().unwrap_or(0.0);
        let b = values.get(mid).copied().unwrap_or(0.0);
        0.5 * (a + b)
    }
}

#[must_use]
pub fn detect_stress_spikes(
    mesh: &TetMesh,
    nodal_vm_pa: &[f64],
    loads: &LoadCase,
    ratio_threshold: f64,
) -> Vec<SpikeFlag> {
    let n_nodes = mesh.nodes.len();
    let mut constrained = vec![ConstraintKind::Free; n_nodes];
    for bc in &loads.fixed {
        if let Some(c) = constrained.get_mut(bc.node) {
            *c = ConstraintKind::Constrained;
        }
    }
    for load in &loads.nodal_loads {
        if let Some(c) = constrained.get_mut(load.node) {
            *c = ConstraintKind::Constrained;
        }
    }
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
    for &elem in &mesh.elements {
        for &na in &elem {
            if let Some(list) = neighbors.get_mut(na) {
                for &nb in &elem {
                    if nb != na {
                        list.push(nb);
                    }
                }
            }
        }
    }
    let max_vm = nodal_vm_pa.iter().copied().fold(0.0_f64, f64::max);
    let floor = 1.0e-6 * max_vm;
    let mut flags = Vec::new();
    let mut sample = Vec::new();
    for (ni, list) in neighbors.iter_mut().enumerate() {
        list.sort_unstable();
        list.dedup();
        let node_vm = nodal_vm_pa.get(ni).copied().unwrap_or(0.0);
        if node_vm <= floor || list.len() < 2 {
            continue;
        }
        sample.clear();
        for &nb in list.iter() {
            if let Some(&v) = nodal_vm_pa.get(nb) {
                sample.push(v);
            }
        }
        let med = median(&mut sample);
        if med <= 1.0e-12 * max_vm {
            continue;
        }
        let ratio = node_vm / med;
        if ratio > ratio_threshold {
            flags.push(SpikeFlag {
                node: ni,
                node_vm_pa: node_vm,
                neighbor_median_vm_pa: med,
                ratio,
                constraint: constrained.get(ni).copied().unwrap_or(ConstraintKind::Free),
            });
        }
    }
    flags.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
    flags
}

pub fn compute_stress_report(
    mesh: &TetMesh,
    material: SolidMaterial,
    loads: &LoadCase,
    displacements: &[[f64; 3]],
) -> Result<StressReport, TetError> {
    material.validate()?;
    let n_nodes = mesh.nodes.len();
    if displacements.len() != n_nodes {
        return Err(TetError::InvalidBoundaryCondition(
            "displacement count must match node count",
        ));
    }
    let (lambda, mu) = material.lame_constants();
    let mut element_stress = Vec::with_capacity(mesh.elements.len());
    let mut element_vm_pa = Vec::with_capacity(mesh.elements.len());
    let mut element_volumes = Vec::with_capacity(mesh.elements.len());
    let mut nodal_acc = vec![[0.0_f64; 6]; n_nodes];
    let mut nodal_vol = vec![0.0_f64; n_nodes];
    let mut max_elem_vm = 0.0_f64;

    for (ei, &elem) in mesh.elements.iter().enumerate() {
        let pts = element_nodes(mesh, ei, elem)?;
        let (vol, grads) = tet_grad_and_volume(pts, ei)?;
        let get_u = |ni: usize| {
            displacements
                .get(ni)
                .copied()
                .ok_or(TetError::InvalidNodeIndex {
                    element: ei,
                    node: ni,
                    node_count: n_nodes,
                })
        };
        let u = [
            get_u(elem[0])?,
            get_u(elem[1])?,
            get_u(elem[2])?,
            get_u(elem[3])?,
        ];
        let s = element_cauchy_stress(grads, u, lambda, mu);
        let vm = s.von_mises();
        if !vm.is_finite() {
            return Err(TetError::NonFiniteResult);
        }
        max_elem_vm = max_elem_vm.max(vm);
        let arr = s.as_array();
        for &ni in &elem {
            if let (Some(acc), Some(v)) = (nodal_acc.get_mut(ni), nodal_vol.get_mut(ni)) {
                for (dst, &src) in acc.iter_mut().zip(&arr) {
                    *dst += vol * src;
                }
                *v += vol;
            }
        }
        element_stress.push(s);
        element_vm_pa.push(vm);
        element_volumes.push(vol);
    }

    let mut nodal_stress = Vec::with_capacity(n_nodes);
    let mut nodal_vm_pa = Vec::with_capacity(n_nodes);
    let mut nodal_principal_pa = Vec::with_capacity(n_nodes);
    let mut nodal_safety_factor = Vec::with_capacity(n_nodes);
    let mut max_nodal_vm = 0.0_f64;
    let mut max_nodal_node = 0usize;
    let mut min_sf = f64::INFINITY;
    for (ni, (acc, &vsum)) in nodal_acc.iter().zip(&nodal_vol).enumerate() {
        let s = if vsum > 0.0 {
            CauchyStress::from_array([
                acc[0] / vsum,
                acc[1] / vsum,
                acc[2] / vsum,
                acc[3] / vsum,
                acc[4] / vsum,
                acc[5] / vsum,
            ])
        } else {
            CauchyStress::default()
        };
        let vm = s.von_mises();
        let sf = if vm > 0.0 {
            material.yield_strength_pa / vm
        } else {
            f64::INFINITY
        };
        if vm > max_nodal_vm {
            max_nodal_vm = vm;
            max_nodal_node = ni;
        }
        min_sf = min_sf.min(sf);
        nodal_stress.push(s);
        nodal_vm_pa.push(vm);
        nodal_principal_pa.push(s.principal_stresses());
        nodal_safety_factor.push(sf);
    }
    let spike_flags = detect_stress_spikes(mesh, &nodal_vm_pa, loads, 2.5);
    Ok(StressReport {
        element_stress,
        element_vm_pa,
        element_volumes,
        nodal_stress,
        nodal_vm_pa,
        nodal_principal_pa,
        nodal_safety_factor,
        max_element_vm_pa: max_elem_vm,
        max_nodal_vm_pa: max_nodal_vm,
        max_nodal_node,
        min_safety_factor: min_sf,
        spike_flags,
    })
}

pub fn compute_gci(
    coarse: (f64, f64),
    medium: (f64, f64),
    fine: (f64, f64),
    target_gci_pct: f64,
) -> Result<GciResult, TetError> {
    let (h3, f3) = coarse;
    let (h2, f2) = medium;
    let (h1, f1) = fine;
    if !(h3.is_finite() && h2.is_finite() && h1.is_finite() && h3 > h2 && h2 > h1 && h1 > 0.0) {
        return Err(TetError::InvalidGci(
            "grid spacings must satisfy h_coarse > h_medium > h_fine > 0",
        ));
    }
    if !(f3.is_finite() && f2.is_finite() && f1.is_finite() && target_gci_pct > 0.0) {
        return Err(TetError::InvalidGci(
            "field values and target GCI must be finite and valid",
        ));
    }
    let r21 = h2 / h1;
    let r32 = h3 / h2;
    let e21 = f2 - f1;
    let e32 = f3 - f2;
    if e21.abs() < 1.0e-15 * f1.abs().max(1.0) {
        return Ok(GciResult {
            coarse_h: h3,
            medium_h: h2,
            fine_h: h1,
            observed_order: 0.0,
            gci_fine_pct: 0.0,
            asymptotic_ratio: 1.0,
            converged: true,
        });
    }
    let ratio = e32 / e21;
    let s = if ratio < 0.0 { -1.0 } else { 1.0 };
    let ln_r21 = r21.ln();
    let ln_ratio = ratio.abs().ln();
    let mut p = (ln_ratio / ln_r21).abs().clamp(0.1, 8.0);
    for _ in 0..80 {
        let num = r21.powf(p) - s;
        let den = r32.powf(p) - s;
        if num <= 0.0 || den <= 0.0 {
            break;
        }
        let q = (num / den).ln();
        let p_next = ((ln_ratio + q) / ln_r21).abs().clamp(0.1, 8.0);
        if (p_next - p).abs() < 1.0e-12 {
            p = p_next;
            break;
        }
        p = p_next;
    }
    let fs = 1.25;
    let denom_21 = r21.powf(p) - 1.0;
    let denom_32 = r32.powf(p) - 1.0;
    if denom_21 <= 0.0 || denom_32 <= 0.0 || f1.abs() <= 0.0 || f2.abs() <= 0.0 {
        return Err(TetError::InvalidGci(
            "refinement ratios yield non-positive denominator",
        ));
    }
    let gci_fine_pct = 100.0 * fs * (e21 / f1).abs() / denom_21;
    let gci_med_pct = 100.0 * fs * (e32 / f2).abs() / denom_32;
    let asymptotic_ratio = if gci_fine_pct > 0.0 {
        gci_med_pct / (r21.powf(p) * gci_fine_pct)
    } else {
        1.0
    };
    let converged = gci_fine_pct <= target_gci_pct && (0.5..=1.5).contains(&asymptotic_ratio);
    Ok(GciResult {
        coarse_h: h3,
        medium_h: h2,
        fine_h: h1,
        observed_order: p,
        gci_fine_pct,
        asymptotic_ratio,
        converged,
    })
}

#[must_use]
pub fn to_vtk_mesh(title: impl Into<String>, mesh: &TetMesh, analysis: &TetAnalysis) -> VtkMesh {
    let mut vtk = VtkMesh::new(title);
    for &[x, y, z] in &mesh.nodes {
        vtk.add_point(x, y, z);
    }
    for &[a, b, c, d] in &mesh.elements {
        vtk.add_cell(VtkCell::tetra(a, b, c, d));
    }
    vtk.add_point_field(VtkField::Vector {
        name: "displacement".to_owned(),
        values: analysis
            .solution
            .displacements
            .iter()
            .map(|&[x, y, z]| VtkVector::new(x, y, z))
            .collect(),
    });
    vtk.add_point_field(VtkField::Scalar {
        name: "von_mises_pa".to_owned(),
        values: analysis.stress.nodal_vm_pa.clone(),
    });
    vtk.add_point_field(VtkField::Tensor {
        name: "stress_pa".to_owned(),
        values: analysis
            .stress
            .nodal_stress
            .iter()
            .copied()
            .map(CauchyStress::to_vtk_tensor)
            .collect(),
    });
    vtk.add_cell_field(VtkField::Scalar {
        name: "element_von_mises_pa".to_owned(),
        values: analysis.stress.element_vm_pa.clone(),
    });
    vtk.add_cell_field(VtkField::Tensor {
        name: "element_stress_pa".to_owned(),
        values: analysis
            .stress
            .element_stress
            .iter()
            .copied()
            .map(CauchyStress::to_vtk_tensor)
            .collect(),
    });
    vtk
}

pub fn export_tet_vtu(
    title: impl Into<String>,
    mesh: &TetMesh,
    analysis: &TetAnalysis,
) -> Result<String, TetError> {
    let vtk = to_vtk_mesh(title, mesh, analysis);
    let xml = export_vtu_xml(&vtk)?;
    Ok(xml)
}
