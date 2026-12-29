use crate::geom::Vec3;

pub(crate) mod lbvh;
pub(crate) mod morton;

use lbvh::{DistanceHit, Lbvh, RayHit};

pub trait SpatialQuery {
    fn raycast(&self, origin: Vec3, dir: Vec3, max_t: f64) -> Option<RayHit>;
    fn closest_point(&self, point: Vec3) -> Option<DistanceHit>;
}

impl SpatialQuery for Lbvh {
    fn raycast(&self, origin: Vec3, dir: Vec3, max_t: f64) -> Option<RayHit> {
        let mesh = self.attached_mesh()?;
        Self::raycast(self, mesh, origin, dir, max_t).unwrap_or_default()
    }

    fn closest_point(&self, point: Vec3) -> Option<DistanceHit> {
        let mesh = self.attached_mesh()?;
        Self::min_distance_to_point(self, mesh, point).ok()
    }
}
