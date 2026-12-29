mod case;
mod coarse;
mod cut;
mod face;
mod grid;
mod mesh;
mod surface;
mod system;

use arc_kernel::solid::{Body, V3};

use crate::calculix::c3d10_elem::LameParams;
use crate::calculix::von_mises_stress;
use crate::error::SimError;
pub use case::{Found, Strength, strengths};
pub use face::Face;
use mesh::mesh;
use system::{Holds, Stiffness, solve, stresses};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    Force(V3),
    Pressure(f64),
    Torque(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub on: Vec<Face>,
    pub push: Push,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub body: Body,
    pub youngs_mpa: f64,
    pub poisson: f64,
    pub supports: Vec<Face>,
    pub loads: Vec<Load>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub stress_mpa: f64,
    pub stress_at: V3,
    pub moved_mm: f64,
    pub moved_at: V3,
    pub volume_mm3: f64,
    pub elements: usize,
    pub nodes: usize,
    pub poorest: f64,
    points: Vec<(V3, f64, V3)>,
}

impl Answer {
    #[must_use]
    pub fn points(&self) -> &[(V3, f64, V3)] {
        &self.points
    }
}

fn wrong(detail: String) -> SimError {
    SimError::InvalidSpec { field: "sim", detail }
}

impl Case {
    pub fn solve(&self, scale: f64) -> Result<Answer, SimError> {
        let near = self.body.bounds().map_or(0.0, |area| area.size().size()) * 1e-6;
        let mesh = mesh(&self.body, scale)
            .ok_or_else(|| wrong("the solid has no metal to divide".to_owned()))?;
        if mesh.poorest <= 0.0 {
            return Err(wrong("the mesh of this solid has a flat element".to_owned()));
        }
        if mesh.pieces > 1 {
            return Err(wrong(format!("the solid is in {} loose pieces", mesh.pieces)));
        }
        if self.supports.is_empty() {
            return Err(wrong("no face is held".to_owned()));
        }
        let on = |face: &Face| {
            let spots = face.spots(&mesh, near);
            if spots.is_empty() {
                Err(wrong(format!("`{}` has no metal on it", face.name)))
            } else {
                Ok(spots)
            }
        };
        let count = mesh.nodes.len();
        let mut holds = Holds::new(count);
        let mut ties = Vec::new();
        for face in &self.supports {
            let spots = on(face)?;
            let mut weights = vec![0.0; count];
            let (mut whole, mut middle) = (0.0, V3::default());
            for spot in &spots {
                let area = spot.area.size();
                whole += area;
                middle = middle + spot.at * area;
                for (node, share) in spot.nodes.iter().zip(spot.share) {
                    if let Some(slot) = weights.get_mut(*node) {
                        *slot += share * area;
                    }
                    if let Some(p) = mesh.nodes.get(*node) {
                        holds.stop(*node, face.normal(*p));
                    }
                }
            }
            ties.push((weights, middle * (1.0 / whole)));
        }
        for (weights, middle) in ties {
            for way in [V3::X, V3::Y, V3::Z] {
                holds.tie(weights.iter().map(|weight| way * *weight).collect());
                let turn = weights.iter().zip(&mesh.nodes);
                holds.tie(turn.map(|(weight, p)| way.cross(*p - middle) * *weight).collect());
            }
        }
        let mut load = vec![V3::default(); count];
        for each in &self.loads {
            let mut spots = Vec::new();
            for face in &each.on {
                spots.append(&mut on(face)?);
            }
            each.spread(&spots, &mut load);
        }
        let elastic = LameParams::new(self.youngs_mpa, self.poisson);
        let stiff = Stiffness::new(&mesh, elastic)?;
        let moved = solve(&stiff, &holds, &mesh.nodes, &load)?;
        let mut answer = Answer {
            stress_mpa: 0.0,
            stress_at: V3::default(),
            moved_mm: 0.0,
            moved_at: V3::default(),
            volume_mm3: mesh.volume,
            elements: mesh.tets.len(),
            nodes: count,
            poorest: mesh.poorest,
            points: Vec::with_capacity(count),
        };
        let stresses = stresses(&mesh, elastic, &moved)?;
        for ((p, stress), moved) in mesh.nodes.iter().zip(stresses).zip(moved) {
            let [x, y, z, xy, yz, xz] = stress;
            let stress = von_mises_stress(x, y, z, xy, yz, xz);
            if stress > answer.stress_mpa {
                (answer.stress_mpa, answer.stress_at) = (stress, *p);
            }
            if moved.size() > answer.moved_mm {
                (answer.moved_mm, answer.moved_at) = (moved.size(), *p);
            }
            answer.points.push((*p, stress, moved));
        }
        Ok(answer)
    }
}

impl Load {
    fn spread(&self, spots: &[face::Spot], out: &mut [V3]) {
        let whole: f64 = spots.iter().map(|spot| spot.area.size()).sum();
        let first = self.on.first();
        let axis = first.map_or(V3::X, |face| face.way);
        let middle = if let Some(round) = first.filter(|face| face.radius.is_some()) {
            round.at
        } else {
            spots.iter().fold(V3::default(), |sum, spot| sum + spot.at * spot.area.size())
                * (1.0 / whole)
        };
        let arm = |p: V3| axis.cross(p - middle);
        let second: f64 = spots
            .iter()
            .map(|spot| arm(spot.at).dot(arm(spot.at)) * spot.area.size())
            .sum();
        for spot in spots {
            let area = spot.area.size();
            let force = match self.push {
                Push::Force(force) => force * (area / whole),
                Push::Pressure(pressure) => spot.area * -pressure,
                Push::Torque(torque) => arm(spot.at) * (torque * area / second),
            };
            for (node, share) in spot.nodes.iter().zip(spot.share) {
                if let Some(slot) = out.get_mut(*node) {
                    *slot = *slot + force * share;
                }
            }
        }
    }
}
