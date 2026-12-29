use crate::geom::{Aabb3, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::triangle_unit_normal;

pub(crate) const CONTACT_M: f64 = 1.5e-4;
const NEAR: f64 = 1e-9;
const BACK: f64 = 1e-8;
const ASIDE: f64 = 1.7e-7;
const STEPS_OVER_REGION: f64 = 12.0;
const MOST_STEPS: u32 = 24;
const RAYS: [[f64; 3]; 3] = [
    [0.531, 0.697, 0.482],
    [-0.713, 0.241, 0.658],
    [0.284, -0.809, -0.514],
];

#[derive(Clone, Copy)]
pub(crate) struct Solid<'m> {
    pub(crate) mesh: &'m TriMesh,
    pub(crate) bvh: &'m Lbvh,
    pub(crate) aabb: Aabb3,
}

impl Solid<'_> {
    pub(crate) fn holds(&self, point: Vec3) -> Result<bool, MeshError> {
        let far = self.aabb.extents().norm() * 2.0 + 1.0;
        let mut votes = 0_u32;
        for [x, y, z] in RAYS {
            let dir = Vec3::new(x, y, z);
            let aside = Vec3::new(y, z, -x).scale(ASIDE);
            let start = point + aside - dir.scale(BACK);
            if self.bvh.layers(self.mesh, start, dir, far)? > 0 {
                votes += 1;
            }
        }
        Ok(votes >= 2)
    }

    pub(crate) fn depth(&self, point: Vec3) -> Result<f64, MeshError> {
        if !within(self.aabb, point) || !self.holds(point)? {
            return Ok(0.0);
        }
        Ok(self.bvh.min_distance_to_point(self.mesh, point)?.distance)
    }

    pub(crate) fn real(&self, tri: [Vec3; 3], spot: Vec3) -> Result<bool, MeshError> {
        let Some(normal) = triangle_unit_normal(tri) else {
            return Ok(false);
        };
        let by = normal.scale(CONTACT_M * 0.5);
        Ok(self.holds(spot - by)? && !self.holds(spot + by)?)
    }
}

fn within(area: Aabb3, p: Vec3) -> bool {
    p.x >= area.min.x
        && p.x <= area.max.x
        && p.y >= area.min.y
        && p.y <= area.max.y
        && p.z >= area.min.z
        && p.z <= area.max.z
}

fn common(a: Aabb3, b: Aabb3) -> Result<Option<Aabb3>, MeshError> {
    let low = Vec3::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y), a.min.z.max(b.min.z));
    let high = Vec3::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y), a.max.z.min(b.max.z));
    if low.x > high.x || low.y > high.y || low.z > high.z {
        return Ok(None);
    }
    Ok(Some(Aabb3::try_new(low, high)?))
}

fn steps(tri: [Vec3; 3], pace: f64) -> u32 {
    let [a, b, c] = tri;
    let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
    let mut count = 1_u32;
    while count < MOST_STEPS && long / f64::from(count) > pace {
        count += 1;
    }
    count
}

fn spots(tri: [Vec3; 3], count: u32) -> impl Iterator<Item = Vec3> {
    let [a, b, c] = tri;
    let whole = f64::from(count);
    (0..count).flat_map(move |i| {
        (0..count - i).map(move |j| {
            let u = (f64::from(i) + 1.0 / 3.0) / whole;
            let v = (f64::from(j) + 1.0 / 3.0) / whole;
            a + (b - a).scale(u) + (c - a).scale(v)
        })
    })
}

pub(crate) fn deepest(one: &Solid<'_>, two: &Solid<'_>) -> Result<Option<(f64, Vec3)>, MeshError> {
    let Some(area) = common(one.aabb, two.aabb)? else {
        return Ok(None);
    };
    let pace = (area.extents().norm() / STEPS_OVER_REGION).max(CONTACT_M);
    let mut best: Option<(f64, Vec3)> = None;
    for (own, other) in [(one, two), (two, one)] {
        for index in own.bvh.find_clashes_against(area) {
            let (tri, _) = own.mesh.triangle(index)?;
            for spot in spots(tri, steps(tri, pace)) {
                if !within(area, spot) {
                    continue;
                }
                let floor = best.map_or(NEAR, |(depth, _)| depth);
                let depth = other.depth(spot)?;
                if depth > floor && own.real(tri, spot)? {
                    best = Some((depth, spot));
                }
            }
        }
    }
    Ok(best)
}
