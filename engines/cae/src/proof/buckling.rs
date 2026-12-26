use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::equilibrium::{Moment3, PointForce};

const SYM_TOL: f64 = 1e-10;
const DET_TOL: f64 = 1e-30;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BucklingError {
    #[error("invalid buckling parameter: {0}")]
    InvalidParameter(&'static str),
    #[error("inertia tensor is not symmetric")]
    NonSymmetricInertia,
    #[error("inertia tensor is not positive definite")]
    NonPositiveDefiniteInertia,
    #[error("inertia relief requires at least one mass node")]
    EmptyMassModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EndCondition {
    FixedFixed,
    FixedPinned,
    PinnedPinned,
    FixedFree,
    Custom(f64),
}

impl EndCondition {
    #[must_use]
    pub fn effective_length_factor(self) -> f64 {
        match self {
            Self::FixedFixed => 0.5,
            Self::FixedPinned => 0.7,
            Self::PinnedPinned => 1.0,
            Self::FixedFree => 2.0,
            Self::Custom(k) => k,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ColumnSection {
    SolidRod {
        diameter_m: f64,
    },
    HollowTube {
        outer_d_m: f64,
        inner_d_m: f64,
    },
    RectangularBox {
        outer_w_m: f64,
        outer_h_m: f64,
        inner_w_m: f64,
        inner_h_m: f64,
    },
    CompositeRod {
        outer_d_m: f64,
        inner_d_m: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColumnMaterial {
    pub modulus_pa: f64,
    pub yield_strength_pa: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BucklingRegime {
    Euler,
    Johnson,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BucklingReport {
    pub regime: BucklingRegime,
    pub critical_load_n: f64,
    pub critical_stress_pa: f64,
    pub applied_load_n: f64,
    pub applied_stress_pa: f64,
    pub safety_factor: f64,
    pub slenderness_ratio: f64,
    pub transition_slenderness: f64,
    pub effective_length_m: f64,
    pub area_m2: f64,
    pub min_inertia_m4: f64,
    pub radius_of_gyration_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShellBucklingReport {
    pub r_over_t: f64,
    pub area_m2: f64,
    pub classical_stress_pa: f64,
    pub knockdown_factor: f64,
    pub critical_stress_pa: f64,
    pub critical_load_n: f64,
    pub applied_load_n: f64,
    pub applied_stress_pa: f64,
    pub safety_factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InertiaNode {
    pub position_m: [f64; 3],
    pub mass_kg: f64,
    pub inertia_diag: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodalReliefLoad {
    pub position_m: [f64; 3],
    pub force_n: [f64; 3],
    pub moment_nm: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InertiaReliefReport {
    pub linear_accel_m_s2: [f64; 3],
    pub angular_accel_rad_s2: [f64; 3],
    pub external_force_n: [f64; 3],
    pub external_moment_com_nm: [f64; 3],
    pub relief_force_n: [f64; 3],
    pub relief_moment_com_nm: [f64; 3],
    pub net_force_residual_n: [f64; 3],
    pub net_moment_residual_nm: [f64; 3],
    pub net_force_norm_n: f64,
    pub net_moment_norm_nm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistributedInertiaRelief {
    pub total_mass_kg: f64,
    pub com_m: [f64; 3],
    pub inertia_com: [[f64; 3]; 3],
    pub balance: InertiaReliefReport,
    pub nodal_loads: Vec<NodalReliefLoad>,
}

fn circular_properties(outer_d_m: f64, inner_d_m: f64) -> Result<(f64, f64), BucklingError> {
    if !outer_d_m.is_finite() || !inner_d_m.is_finite() {
        return Err(BucklingError::InvalidParameter("diameter must be finite"));
    }
    if outer_d_m <= 0.0 || inner_d_m < 0.0 || inner_d_m >= outer_d_m {
        return Err(BucklingError::InvalidParameter(
            "diameters must satisfy 0 <= inner_d < outer_d",
        ));
    }
    let do2 = outer_d_m * outer_d_m;
    let di2 = inner_d_m * inner_d_m;
    let area = PI * (do2 - di2) / 4.0;
    let inertia = PI * (do2 * do2 - di2 * di2) / 64.0;
    Ok((area, inertia))
}

fn section_properties(section: ColumnSection) -> Result<(f64, f64), BucklingError> {
    match section {
        ColumnSection::SolidRod { diameter_m } => circular_properties(diameter_m, 0.0),
        ColumnSection::HollowTube {
            outer_d_m,
            inner_d_m,
        }
        | ColumnSection::CompositeRod {
            outer_d_m,
            inner_d_m,
        } => circular_properties(outer_d_m, inner_d_m),
        ColumnSection::RectangularBox {
            outer_w_m,
            outer_h_m,
            inner_w_m,
            inner_h_m,
        } => {
            for val in [outer_w_m, outer_h_m, inner_w_m, inner_h_m] {
                if !val.is_finite() {
                    return Err(BucklingError::InvalidParameter(
                        "box dimension must be finite",
                    ));
                }
            }
            if outer_w_m <= 0.0
                || outer_h_m <= 0.0
                || inner_w_m < 0.0
                || inner_h_m < 0.0
                || inner_w_m >= outer_w_m
                || inner_h_m >= outer_h_m
            {
                return Err(BucklingError::InvalidParameter(
                    "box dimensions must satisfy 0 <= inner < outer",
                ));
            }
            let area = outer_w_m * outer_h_m - inner_w_m * inner_h_m;
            let ix = (outer_w_m * outer_h_m * outer_h_m * outer_h_m
                - inner_w_m * inner_h_m * inner_h_m * inner_h_m)
                / 12.0;
            let iy = (outer_h_m * outer_w_m * outer_w_m * outer_w_m
                - inner_h_m * inner_w_m * inner_w_m * inner_w_m)
                / 12.0;
            Ok((area, ix.min(iy)))
        }
    }
}

pub fn column_buckling(
    section: ColumnSection,
    material: ColumnMaterial,
    length_m: f64,
    end_condition: EndCondition,
    applied_load_n: f64,
) -> Result<BucklingReport, BucklingError> {
    let (area_m2, min_inertia_m4) = section_properties(section)?;
    let k_factor = end_condition.effective_length_factor();
    if !length_m.is_finite() || length_m <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "column length must be finite and positive",
        ));
    }
    if !k_factor.is_finite() || k_factor <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "effective length factor K must be finite and positive",
        ));
    }
    if !material.modulus_pa.is_finite() || material.modulus_pa <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "modulus must be finite and positive",
        ));
    }
    if !material.yield_strength_pa.is_finite() || material.yield_strength_pa <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "yield strength must be finite and positive",
        ));
    }
    if !applied_load_n.is_finite() || applied_load_n < 0.0 {
        return Err(BucklingError::InvalidParameter(
            "applied load must be finite and non-negative",
        ));
    }

    let effective_length_m = k_factor * length_m;
    let radius_of_gyration_m = (min_inertia_m4 / area_m2).sqrt();
    let slenderness_ratio = effective_length_m / radius_of_gyration_m;
    let pi2_e = PI * PI * material.modulus_pa;
    let transition_slenderness = (2.0 * pi2_e / material.yield_strength_pa).sqrt();

    let (regime, critical_stress_pa) = if slenderness_ratio >= transition_slenderness {
        (
            BucklingRegime::Euler,
            pi2_e / (slenderness_ratio * slenderness_ratio),
        )
    } else {
        let ratio = slenderness_ratio / transition_slenderness;
        (
            BucklingRegime::Johnson,
            material.yield_strength_pa * (1.0 - 0.5 * ratio * ratio),
        )
    };
    let critical_load_n = critical_stress_pa * area_m2;
    let applied_stress_pa = applied_load_n / area_m2;
    let safety_factor = if applied_load_n > 0.0 {
        critical_load_n / applied_load_n
    } else {
        f64::INFINITY
    };

    Ok(BucklingReport {
        regime,
        critical_load_n,
        critical_stress_pa,
        applied_load_n,
        applied_stress_pa,
        safety_factor,
        slenderness_ratio,
        transition_slenderness,
        effective_length_m,
        area_m2,
        min_inertia_m4,
        radius_of_gyration_m,
    })
}

pub fn thin_wall_shell_buckling(
    radius_m: f64,
    thickness_m: f64,
    modulus_pa: f64,
    poisson_ratio: f64,
    applied_load_n: f64,
) -> Result<ShellBucklingReport, BucklingError> {
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "shell radius must be finite and positive",
        ));
    }
    if !thickness_m.is_finite() || thickness_m <= 0.0 || thickness_m >= radius_m {
        return Err(BucklingError::InvalidParameter(
            "shell thickness must satisfy 0 < t < R",
        ));
    }
    if !modulus_pa.is_finite() || modulus_pa <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "modulus must be finite and positive",
        ));
    }
    if !poisson_ratio.is_finite() || !(0.0..0.5).contains(&poisson_ratio) {
        return Err(BucklingError::InvalidParameter(
            "poisson ratio must be in [0, 0.5)",
        ));
    }
    if !applied_load_n.is_finite() || applied_load_n < 0.0 {
        return Err(BucklingError::InvalidParameter(
            "applied load must be finite and non-negative",
        ));
    }

    let r_over_t = radius_m / thickness_m;
    let classical_stress_pa =
        (modulus_pa / (3.0 * (1.0 - poisson_ratio * poisson_ratio)).sqrt()) / r_over_t;
    let phi = r_over_t.sqrt() / 16.0;
    let knockdown_factor = 1.0 - 0.901 * (1.0 - (-phi).exp());
    let critical_stress_pa = knockdown_factor * classical_stress_pa;
    let area_m2 = 2.0 * PI * radius_m * thickness_m;
    let critical_load_n = critical_stress_pa * area_m2;
    let applied_stress_pa = applied_load_n / area_m2;
    let safety_factor = if applied_load_n > 0.0 {
        critical_load_n / applied_load_n
    } else {
        f64::INFINITY
    };

    Ok(ShellBucklingReport {
        r_over_t,
        area_m2,
        classical_stress_pa,
        knockdown_factor,
        critical_stress_pa,
        critical_load_n,
        applied_load_n,
        applied_stress_pa,
        safety_factor,
    })
}

#[derive(Default)]
struct Neumaier3 {
    sum: [f64; 3],
    comp: [f64; 3],
}

impl Neumaier3 {
    fn add(&mut self, val: [f64; 3]) {
        for ((s, c), v) in self.sum.iter_mut().zip(self.comp.iter_mut()).zip(val) {
            let t = *s + v;
            if s.abs() >= v.abs() {
                *c += (*s - t) + v;
            } else {
                *c += (v - t) + *s;
            }
            *s = t;
        }
    }

    fn finish(self) -> [f64; 3] {
        let [s0, s1, s2] = self.sum;
        let [c0, c1, c2] = self.comp;
        [s0 + c0, s1 + c1, s2 + c2]
    }
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ax - bx, ay - by, az - bz]
}

fn norm3(v: [f64; 3]) -> f64 {
    let [x, y, z] = v;
    x.hypot(y).hypot(z)
}

fn all_finite3(v: [f64; 3]) -> bool {
    let [x, y, z] = v;
    x.is_finite() && y.is_finite() && z.is_finite()
}

fn mat3_mul_vec(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let [r0, r1, r2] = m;
    let [vx, vy, vz] = v;
    let [a0, a1, a2] = r0;
    let [b0, b1, b2] = r1;
    let [c0, c1, c2] = r2;
    [
        a0 * vx + a1 * vy + a2 * vz,
        b0 * vx + b1 * vy + b2 * vz,
        c0 * vx + c1 * vy + c2 * vz,
    ]
}

fn solve_sym_spd_3x3(m: [[f64; 3]; 3], rhs: [f64; 3]) -> Result<[f64; 3], BucklingError> {
    let [[a, b, c], [b2, d, e], [c2, e2, f]] = m;
    let mut scale = 1.0_f64;
    for row in m {
        for val in row {
            if !val.is_finite() {
                return Err(BucklingError::InvalidParameter(
                    "inertia tensor entry is not finite",
                ));
            }
            scale = scale.max(val.abs());
        }
    }
    let sym_tol = SYM_TOL * scale;
    if (b - b2).abs() > sym_tol || (c - c2).abs() > sym_tol || (e - e2).abs() > sym_tol {
        return Err(BucklingError::NonSymmetricInertia);
    }
    let m1 = a;
    let m2 = a * d - b * b;
    let cof00 = d * f - e * e;
    let cof01 = c * e - b * f;
    let cof02 = b * e - c * d;
    let cof11 = a * f - c * c;
    let cof12 = b * c - a * e;
    let cof22 = m2;
    let det = a * cof00 + b * cof01 + c * cof02;
    let scale3 = scale * scale * scale;
    if m1 <= 0.0 || m2 <= 0.0 || det <= DET_TOL * scale3 {
        return Err(BucklingError::NonPositiveDefiniteInertia);
    }
    let [rx, ry, rz] = rhs;
    let inv_det = 1.0 / det;
    Ok([
        (cof00 * rx + cof01 * ry + cof02 * rz) * inv_det,
        (cof01 * rx + cof11 * ry + cof12 * rz) * inv_det,
        (cof02 * rx + cof12 * ry + cof22 * rz) * inv_det,
    ])
}

fn sum_external_wrench(
    com_m: [f64; 3],
    forces: &[PointForce],
    moments: &[Moment3],
) -> Result<([f64; 3], [f64; 3]), BucklingError> {
    let mut sum_f = Neumaier3::default();
    let mut sum_m = Neumaier3::default();
    for pf in forces {
        if !all_finite3(pf.position_m) || !all_finite3(pf.force_n) {
            return Err(BucklingError::InvalidParameter(
                "external force or position is not finite",
            ));
        }
        sum_f.add(pf.force_n);
        sum_m.add(cross3(sub3(pf.position_m, com_m), pf.force_n));
    }
    for mom in moments {
        if !all_finite3(mom.moment_nm) {
            return Err(BucklingError::InvalidParameter(
                "external moment is not finite",
            ));
        }
        sum_m.add(mom.moment_nm);
    }
    Ok((sum_f.finish(), sum_m.finish()))
}

pub fn inertia_relief_balance(
    mass_kg: f64,
    com_m: [f64; 3],
    inertia_com: [[f64; 3]; 3],
    forces: &[PointForce],
    moments: &[Moment3],
) -> Result<InertiaReliefReport, BucklingError> {
    if !mass_kg.is_finite() || mass_kg <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "mass must be finite and positive",
        ));
    }
    if !all_finite3(com_m) {
        return Err(BucklingError::InvalidParameter(
            "center of mass must be finite",
        ));
    }
    let (external_force_n, external_moment_com_nm) = sum_external_wrench(com_m, forces, moments)?;
    let [fx, fy, fz] = external_force_n;
    let linear_accel_m_s2 = [fx / mass_kg, fy / mass_kg, fz / mass_kg];
    let angular_accel_rad_s2 = solve_sym_spd_3x3(inertia_com, external_moment_com_nm)?;

    let [ax, ay, az] = linear_accel_m_s2;
    let relief_force_n = [-mass_kg * ax, -mass_kg * ay, -mass_kg * az];
    let [mx, my, mz] = mat3_mul_vec(inertia_com, angular_accel_rad_s2);
    let relief_moment_com_nm = [-mx, -my, -mz];

    let mut net_f = Neumaier3::default();
    net_f.add(external_force_n);
    net_f.add(relief_force_n);
    let net_force_residual_n = net_f.finish();

    let mut net_m = Neumaier3::default();
    net_m.add(external_moment_com_nm);
    net_m.add(relief_moment_com_nm);
    let net_moment_residual_nm = net_m.finish();

    Ok(InertiaReliefReport {
        linear_accel_m_s2,
        angular_accel_rad_s2,
        external_force_n,
        external_moment_com_nm,
        relief_force_n,
        relief_moment_com_nm,
        net_force_residual_n,
        net_moment_residual_nm,
        net_force_norm_n: norm3(net_force_residual_n),
        net_moment_norm_nm: norm3(net_moment_residual_nm),
    })
}

pub fn distribute_inertia_relief(
    nodes: &[InertiaNode],
    forces: &[PointForce],
    moments: &[Moment3],
) -> Result<DistributedInertiaRelief, BucklingError> {
    if nodes.is_empty() {
        return Err(BucklingError::EmptyMassModel);
    }
    let mut total_mass_kg = 0.0_f64;
    let mut mr = Neumaier3::default();
    for node in nodes {
        if !node.mass_kg.is_finite() || node.mass_kg < 0.0 || !all_finite3(node.position_m) {
            return Err(BucklingError::InvalidParameter(
                "inertia node mass and position must be valid",
            ));
        }
        for &iner in &node.inertia_diag {
            if !iner.is_finite() || iner < 0.0 {
                return Err(BucklingError::InvalidParameter(
                    "node inertia must be finite and non-negative",
                ));
            }
        }
        total_mass_kg += node.mass_kg;
        let [px, py, pz] = node.position_m;
        mr.add([node.mass_kg * px, node.mass_kg * py, node.mass_kg * pz]);
    }
    if total_mass_kg <= 0.0 {
        return Err(BucklingError::InvalidParameter(
            "total model mass must be positive",
        ));
    }
    let [mrx, mry, mrz] = mr.finish();
    let com_m = [
        mrx / total_mass_kg,
        mry / total_mass_kg,
        mrz / total_mass_kg,
    ];

    let mut i00 = 0.0_f64;
    let mut i11 = 0.0_f64;
    let mut i22 = 0.0_f64;
    let mut i01 = 0.0_f64;
    let mut i02 = 0.0_f64;
    let mut i12 = 0.0_f64;
    for node in nodes {
        let [dx, dy, dz] = sub3(node.position_m, com_m);
        let [ixx, iyy, izz] = node.inertia_diag;
        let m = node.mass_kg;
        i00 += ixx + m * (dy * dy + dz * dz);
        i11 += iyy + m * (dx * dx + dz * dz);
        i22 += izz + m * (dx * dx + dy * dy);
        i01 -= m * dx * dy;
        i02 -= m * dx * dz;
        i12 -= m * dy * dz;
    }
    let inertia_com = [[i00, i01, i02], [i01, i11, i12], [i02, i12, i22]];
    let mut balance = inertia_relief_balance(total_mass_kg, com_m, inertia_com, forces, moments)?;

    let [ax, ay, az] = balance.linear_accel_m_s2;
    let [alx, aly, alz] = balance.angular_accel_rad_s2;
    let mut nodal_loads = Vec::with_capacity(nodes.len());
    let mut net_f = Neumaier3::default();
    let mut net_m = Neumaier3::default();
    net_f.add(balance.external_force_n);
    net_m.add(balance.external_moment_com_nm);

    for node in nodes {
        let d = sub3(node.position_m, com_m);
        let [tx, ty, tz] = cross3([alx, aly, alz], d);
        let m = node.mass_kg;
        let force_n = [-m * (ax + tx), -m * (ay + ty), -m * (az + tz)];
        let [ixx, iyy, izz] = node.inertia_diag;
        let moment_nm = [-ixx * alx, -iyy * aly, -izz * alz];
        net_f.add(force_n);
        net_m.add(moment_nm);
        net_m.add(cross3(d, force_n));
        nodal_loads.push(NodalReliefLoad {
            position_m: node.position_m,
            force_n,
            moment_nm,
        });
    }

    balance.net_force_residual_n = net_f.finish();
    balance.net_moment_residual_nm = net_m.finish();
    balance.net_force_norm_n = norm3(balance.net_force_residual_n);
    balance.net_moment_norm_nm = norm3(balance.net_moment_residual_nm);

    Ok(DistributedInertiaRelief {
        total_mass_kg,
        com_m,
        inertia_com,
        balance,
        nodal_loads,
    })
}

#[cfg(test)]
#[path = "buckling.test.rs"]
mod tests;
