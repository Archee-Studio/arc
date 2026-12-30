use arc_kernel::solid::{Box3, V3};

use super::mesh::Mesh;

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub name: String,
    pub at: V3,
    pub way: V3,
    pub radius: Option<f64>,
    pub bounds: Box3,
}

pub(crate) struct Spot {
    pub nodes: [usize; 6],
    pub share: [f64; 6],
    pub at: V3,
    pub area: V3,
}

const THIRDS: [(f64, f64); 3] = [(1.0 / 6.0, 1.0 / 6.0), (2.0 / 3.0, 1.0 / 6.0), (1.0 / 6.0, 2.0 / 3.0)];

fn spots(nodes: &[V3], face: [usize; 6]) -> [Spot; 3] {
    let place = face.map(|node| nodes.get(node).copied().unwrap_or_default());
    let sum = |by: [f64; 6]| {
        place.iter().zip(by).fold(V3::default(), |sum, (p, by)| sum + *p * by)
    };
    THIRDS.map(|(b, c)| {
        let a = 1.0 - b - c;
        let share = [
            a * (2.0 * a - 1.0),
            b * (2.0 * b - 1.0),
            c * (2.0 * c - 1.0),
            4.0 * a * b,
            4.0 * b * c,
            4.0 * c * a,
        ];
        let first = [1.0 - 4.0 * a, 4.0 * b - 1.0, 0.0, 4.0 * (a - b), 4.0 * c, -4.0 * c];
        let second = [1.0 - 4.0 * a, 0.0, 4.0 * c - 1.0, -4.0 * b, 4.0 * b, 4.0 * (a - c)];
        Spot {
            nodes: face,
            share,
            at: sum(share),
            area: sum(first).cross(sum(second)) * (1.0 / 6.0),
        }
    })
}

impl Face {
    #[must_use]
    pub fn holds(&self, p: V3, near: f64) -> bool {
        self.bounds.holds(p, near) && {
            let rest = p - self.at;
            let along = rest.dot(self.way);
            let far = self.radius.map_or(along, |r| (rest - self.way * along).size() - r);
            far.abs() < near
        }
    }

    pub(crate) fn normal(&self, p: V3) -> V3 {
        if self.radius.is_none() {
            return self.way;
        }
        let rest = p - self.at;
        (rest - self.way * rest.dot(self.way)).unit()
    }

    pub(crate) fn spots(&self, mesh: &Mesh, near: f64) -> Vec<Spot> {
        let inside = |face: &&[usize; 6]| {
            let mut place = face.iter().filter_map(|node| mesh.nodes.get(*node));
            place.all(|p| self.holds(*p, near))
        };
        mesh.skin.iter().filter(inside).flat_map(|face| spots(&mesh.nodes, *face)).collect()
    }
}
