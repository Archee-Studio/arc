use std::f64::consts::PI;

use crate::geom::brep::{BrepArena, SolidId, SolidKind};
use crate::geom::error::GeomError;
use crate::geom::math::Vec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    pub volume: f64,
    pub surface_area: f64,
    pub centroid: Vec3,
    pub inertia_diag: Vec3,
}

impl BrepArena {
    pub fn mass_properties(&self, solid_id: SolidId) -> Result<MassProperties, GeomError> {
        let solid = self.solid(solid_id)?;
        let (volume, surface_area, local_centroid, local_inertia) = match solid.kind {
            SolidKind::Box { size } => {
                let v = size.x * size.y * size.z;
                let a = 2.0 * (size.x * size.y + size.y * size.z + size.z * size.x);
                let ixx = v * (size.y * size.y + size.z * size.z) / 12.0;
                let iyy = v * (size.x * size.x + size.z * size.z) / 12.0;
                let izz = v * (size.x * size.x + size.y * size.y) / 12.0;
                (v, a, Vec3::ZERO, Vec3::new(ixx, iyy, izz))
            }
            SolidKind::Cylinder { radius, height } => {
                let r2 = radius * radius;
                let v = PI * r2 * height;
                let a = 2.0 * PI * r2 + 2.0 * PI * radius * height;
                let c = Vec3::new(0.0, 0.0, 0.5 * height);
                let ixy = v * (3.0 * r2 + height * height) / 12.0;
                let izz = 0.5 * v * r2;
                (v, a, c, Vec3::new(ixy, ixy, izz))
            }
            SolidKind::Tube { inner_radius, outer_radius, height } => {
                let ri2 = inner_radius * inner_radius;
                let ro2 = outer_radius * outer_radius;
                let v = PI * (ro2 - ri2) * height;
                let a = 2.0 * PI * (ro2 - ri2) + 2.0 * PI * (outer_radius + inner_radius) * height;
                let c = Vec3::new(0.0, 0.0, 0.5 * height);
                let ixy = v * (3.0 * (ro2 + ri2) + height * height) / 12.0;
                let izz = 0.5 * v * (ro2 + ri2);
                (v, a, c, Vec3::new(ixy, ixy, izz))
            }
            SolidKind::Frustum { base_radius, top_radius, height } => {
                let r1 = base_radius;
                let r2 = top_radius;
                let r1_sq = r1 * r1;
                let r2_sq = r2 * r2;
                let rr = r1 * r2;
                let q = r1_sq + rr + r2_sq;
                let v = PI * height * q / 3.0;
                let slant = height.hypot(r1 - r2);
                let a = PI * r1_sq + PI * r2_sq + PI * (r1 + r2) * slant;
                let zc = 0.25 * height * (r1_sq + 2.0 * rr + 3.0 * r2_sq) / q;
                let r1_4 = r1_sq * r1_sq;
                let r2_4 = r2_sq * r2_sq;
                let izz = PI * height * (r1_4 + r1_sq * rr + r1_sq * r2_sq + rr * r2_sq + r2_4) / 10.0;
                let i_base = 0.5 * izz
                    + PI * height * height * height * (r1_sq + 3.0 * rr + 6.0 * r2_sq) / 30.0;
                let ixy = i_base - v * zc * zc;
                (v, a, Vec3::new(0.0, 0.0, zc), Vec3::new(ixy, ixy, izz))
            }
        };

        let centroid = solid.pose.apply_point(local_centroid);
        let inertia_diag = solid.pose.rotate_diag_inertia(local_inertia);
        if !volume.is_finite()
            || !surface_area.is_finite()
            || !centroid.is_finite()
            || !inertia_diag.is_finite()
            || volume <= 0.0
            || surface_area <= 0.0
        {
            return Err(GeomError::InvalidMassProperty { solid: solid_id });
        }
        Ok(MassProperties { volume, surface_area, centroid, inertia_diag })
    }
}
