use arc_kernel::geom::{BrepArena, SolidId, TopoId, Vec3};

use crate::mcad::error::BomError;
use crate::mcad::num::normalize_f64_zero;

const JACOBI_MAX_SWEEPS: usize = 64;
const JACOBI_EPS: f64 = 1e-15;

#[derive(Debug, Clone, PartialEq)]
pub struct MaterialSpec {
    pub name: String,
    pub spec_ref: Option<String>,
    pub density_kg_m3: f64,
}

impl MaterialSpec {
    pub fn new(
        name: impl Into<String>,
        spec_ref: Option<String>,
        density_kg_m3: f64,
    ) -> Result<Self, BomError> {
        let name = name.into();
        validate_non_empty("material.name", &name)?;
        if let Some(ref spec) = spec_ref {
            validate_non_empty("material.spec_ref", spec)?;
        }
        let density = require_positive(density_kg_m3, "material.density_kg_m3")?;
        Ok(Self { name, spec_ref, density_kg_m3: density })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InertiaTensor {
    pub xx: f64,
    pub yy: f64,
    pub zz: f64,
    pub xy: f64,
    pub xz: f64,
    pub yz: f64,
}

impl InertiaTensor {
    pub const ZERO: Self = Self { xx: 0.0, yy: 0.0, zz: 0.0, xy: 0.0, xz: 0.0, yz: 0.0 };

    pub fn from_components(
        xx: f64,
        yy: f64,
        zz: f64,
        xy: f64,
        xz: f64,
        yz: f64,
    ) -> Result<Self, BomError> {
        Ok(Self {
            xx: require_non_negative(xx, "inertia.xx")?,
            yy: require_non_negative(yy, "inertia.yy")?,
            zz: require_non_negative(zz, "inertia.zz")?,
            xy: require_finite(xy, "inertia.xy")?,
            xz: require_finite(xz, "inertia.xz")?,
            yz: require_finite(yz, "inertia.yz")?,
        })
    }

    pub fn from_diagonal(diag: Vec3) -> Result<Self, BomError> {
        Self::from_components(diag.x, diag.y, diag.z, 0.0, 0.0, 0.0)
    }

    pub fn scale(&self, factor: f64) -> Result<Self, BomError> {
        let f = require_non_negative(factor, "inertia.scale")?;
        Self::from_components(
            self.xx * f,
            self.yy * f,
            self.zz * f,
            self.xy * f,
            self.xz * f,
            self.yz * f,
        )
    }

    pub fn add(&self, other: &Self) -> Result<Self, BomError> {
        Self::from_components(
            self.xx + other.xx,
            self.yy + other.yy,
            self.zz + other.zz,
            self.xy + other.xy,
            self.xz + other.xz,
            self.yz + other.yz,
        )
    }

    pub fn shifted_by_parallel_axis(&self, mass_kg: f64, offset: Vec3) -> Result<Self, BomError> {
        let m = require_non_negative(mass_kg, "parallel_axis.mass_kg")?;
        let dx = require_finite(offset.x, "parallel_axis.dx")?;
        let dy = require_finite(offset.y, "parallel_axis.dy")?;
        let dz = require_finite(offset.z, "parallel_axis.dz")?;
        let dx2 = dx * dx;
        let dy2 = dy * dy;
        let dz2 = dz * dz;
        Self::from_components(
            self.xx + m * (dy2 + dz2),
            self.yy + m * (dx2 + dz2),
            self.zz + m * (dx2 + dy2),
            self.xy - m * dx * dy,
            self.xz - m * dx * dz,
            self.yz - m * dy * dz,
        )
    }

    pub fn principal_moments(&self) -> Result<Vec3, BomError> {
        let mut a00 = require_finite(self.xx, "jacobi.xx")?;
        let mut a11 = require_finite(self.yy, "jacobi.yy")?;
        let mut a22 = require_finite(self.zz, "jacobi.zz")?;
        let mut a01 = require_finite(self.xy, "jacobi.xy")?;
        let mut a02 = require_finite(self.xz, "jacobi.xz")?;
        let mut a12 = require_finite(self.yz, "jacobi.yz")?;

        let scale = a00.abs().max(a11.abs()).max(a22.abs()).max(1.0);
        let tol = JACOBI_EPS * scale;

        for _ in 0..JACOBI_MAX_SWEEPS {
            let m01 = a01.abs();
            let m02 = a02.abs();
            let m12 = a12.abs();
            let max_off = m01.max(m02).max(m12);
            if max_off <= tol {
                break;
            }
            if m01 >= m02 && m01 >= m12 {
                let (c, s, t) = jacobi_rotation(a00, a11, a01);
                a00 -= t * a01;
                a11 += t * a01;
                a01 = 0.0;
                let r0 = c * a02 - s * a12;
                let r1 = s * a02 + c * a12;
                a02 = r0;
                a12 = r1;
            } else if m02 >= m12 {
                let (c, s, t) = jacobi_rotation(a00, a22, a02);
                a00 -= t * a02;
                a22 += t * a02;
                a02 = 0.0;
                let r0 = c * a01 - s * a12;
                let r2 = s * a01 + c * a12;
                a01 = r0;
                a12 = r2;
            } else {
                let (c, s, t) = jacobi_rotation(a11, a22, a12);
                a11 -= t * a12;
                a22 += t * a12;
                a12 = 0.0;
                let r1 = c * a01 - s * a02;
                let r2 = s * a01 + c * a02;
                a01 = r1;
                a02 = r2;
            }
        }

        let mut e0 = require_finite(a00, "principal.0")?;
        let mut e1 = require_finite(a11, "principal.1")?;
        let mut e2 = require_finite(a22, "principal.2")?;
        if e0 > e1 {
            std::mem::swap(&mut e0, &mut e1);
        }
        if e1 > e2 {
            std::mem::swap(&mut e1, &mut e2);
        }
        if e0 > e1 {
            std::mem::swap(&mut e0, &mut e1);
        }
        Ok(Vec3::new(
            normalize_f64_zero(e0),
            normalize_f64_zero(e1),
            normalize_f64_zero(e2),
        ))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BomPart {
    pub part_number: String,
    pub name: String,
    pub revision: String,
    pub quantity: u64,
    pub material: MaterialSpec,
    pub volume_m3: f64,
    pub surface_area_m2: f64,
    pub centroid_m: Vec3,
    pub inertia_about_centroid: InertiaTensor,
    pub topo_id: TopoId,
}

impl BomPart {
    pub fn from_solid(
        part_number: impl Into<String>,
        name: impl Into<String>,
        revision: impl Into<String>,
        quantity: u64,
        material: MaterialSpec,
        arena: &BrepArena,
        solid_id: SolidId,
    ) -> Result<Self, BomError> {
        let part_number = part_number.into();
        let name = name.into();
        let revision = revision.into();
        validate_non_empty("part.part_number", &part_number)?;
        validate_non_empty("part.name", &name)?;
        validate_non_empty("part.revision", &revision)?;
        if quantity == 0 {
            return Err(BomError::InvalidField {
                field: "part.quantity",
                reason: "quantity must be at least 1",
            });
        }
        let density = require_positive(material.density_kg_m3, "material.density_kg_m3")?;
        let solid = arena.solid(solid_id)?;
        let mp = arena.mass_properties(solid_id)?;
        let inertia = InertiaTensor::from_diagonal(mp.inertia_diag)?.scale(density)?;
        Ok(Self {
            part_number,
            name,
            revision,
            quantity,
            material,
            volume_m3: require_positive(mp.volume, "part.volume_m3")?,
            surface_area_m2: require_non_negative(mp.surface_area, "part.surface_area_m2")?,
            centroid_m: validate_vec3(mp.centroid, "part.centroid_m")?,
            inertia_about_centroid: inertia,
            topo_id: solid.topo.id,
        })
    }

    pub fn validate(&self) -> Result<(), BomError> {
        validate_non_empty("part.part_number", &self.part_number)?;
        validate_non_empty("part.name", &self.name)?;
        validate_non_empty("part.revision", &self.revision)?;
        validate_non_empty("material.name", &self.material.name)?;
        if let Some(ref spec) = self.material.spec_ref {
            validate_non_empty("material.spec_ref", spec)?;
        }
        if self.quantity == 0 {
            return Err(BomError::InvalidField {
                field: "part.quantity",
                reason: "quantity must be at least 1",
            });
        }
        let _ = require_positive(self.material.density_kg_m3, "material.density_kg_m3")?;
        let _ = require_positive(self.volume_m3, "part.volume_m3")?;
        let _ = require_non_negative(self.surface_area_m2, "part.surface_area_m2")?;
        let _ = validate_vec3(self.centroid_m, "part.centroid_m")?;
        let _ = self.inertia_about_centroid.principal_moments()?;
        Ok(())
    }

    pub fn unit_mass_kg(&self) -> Result<f64, BomError> {
        let vol = require_positive(self.volume_m3, "part.volume_m3")?;
        let density = require_positive(self.material.density_kg_m3, "material.density_kg_m3")?;
        require_positive(vol * density, "part.unit_mass_kg")
    }

    pub fn total_mass_kg(&self) -> Result<f64, BomError> {
        let qty = u64_to_f64_exact(self.quantity, "part.quantity")?;
        require_positive(self.unit_mass_kg()? * qty, "part.total_mass_kg")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BomLine {
    pub part_number: String,
    pub name: String,
    pub revision: String,
    pub quantity: u64,
    pub material_name: String,
    pub spec_ref: Option<String>,
    pub density_kg_m3: f64,
    pub unit_volume_m3: f64,
    pub unit_mass_kg: f64,
    pub total_mass_kg: f64,
    pub surface_area_m2: f64,
    pub centroid_m: Vec3,
    pub principal_inertia_kg_m2: Vec3,
    pub topo_ids: Vec<TopoId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BomRollup {
    pub assembly_name: String,
    pub lines: Vec<BomLine>,
    pub total_part_count: u64,
    pub total_volume_m3: f64,
    pub total_surface_area_m2: f64,
    pub total_mass_kg: f64,
    pub center_of_mass_m: Vec3,
    pub inertia_about_com_kg_m2: InertiaTensor,
    pub principal_inertia_kg_m2: Vec3,
    pub blake3_digest: String,
}

fn jacobi_rotation(app: f64, aqq: f64, apq: f64) -> (f64, f64, f64) {
    let tau = (aqq - app) / (2.0 * apq);
    let root = tau.hypot(1.0);
    let t = if tau >= 0.0 {
        1.0 / (tau + root)
    } else {
        -1.0 / (-tau + root)
    };
    let c = 1.0 / t.hypot(1.0);
    let s = t * c;
    (c, s, t)
}

pub(crate) fn validate_non_empty(field: &'static str, value: &str) -> Result<(), BomError> {
    if value.trim().is_empty() {
        return Err(BomError::InvalidField { field, reason: "must not be empty" });
    }
    Ok(())
}

pub(crate) fn require_finite(value: f64, context: &'static str) -> Result<f64, BomError> {
    if !value.is_finite() {
        return Err(BomError::NonFiniteValue { context });
    }
    Ok(normalize_f64_zero(value))
}

pub(crate) fn require_positive(value: f64, context: &'static str) -> Result<f64, BomError> {
    let v = require_finite(value, context)?;
    if v <= 0.0 {
        return Err(BomError::NonPositiveValue { context, value: v });
    }
    Ok(v)
}

pub(crate) fn require_non_negative(value: f64, context: &'static str) -> Result<f64, BomError> {
    let v = require_finite(value, context)?;
    if v < 0.0 {
        return Err(BomError::NegativeValue { context, value: v });
    }
    Ok(v)
}

pub(crate) fn validate_vec3(v: Vec3, context: &'static str) -> Result<Vec3, BomError> {
    Ok(Vec3::new(
        require_finite(v.x, context)?,
        require_finite(v.y, context)?,
        require_finite(v.z, context)?,
    ))
}

pub(crate) fn u64_to_f64_exact(value: u64, context: &'static str) -> Result<f64, BomError> {
    const MAX_EXACT_U64: u64 = 1_u64 << 53;
    if value > MAX_EXACT_U64 {
        return Err(BomError::IntegerOverflow { context });
    }
    let mut out = 0.0_f64;
    let mut bit = 1.0_f64;
    let mut rem = value;
    while rem > 0 {
        if (rem & 1) == 1 {
            out += bit;
        }
        bit *= 2.0;
        rem >>= 1;
    }
    Ok(out)
}
