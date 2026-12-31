mod case;
mod coarse;
mod cut;
mod face;
mod grid;
mod mesh;
mod surface;
mod system;

use arc_kernel::solid::{Body, V3};

use crate::calculix::brittle::assess_brittle_stress;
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
    pub bearings: Vec<Face>,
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
    pub von_mises_mpa: Option<f64>,
    pub brittle_fi: Option<f64>,
    pub brittle_sf: Option<f64>,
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

fn shares(spots: &[face::Spot], count: usize) -> (Vec<f64>, V3) {
    let mut weights = vec![0.0; count];
    let (mut whole, mut middle) = (0.0, V3::default());
    for spot in spots {
        let area = spot.area.size();
        whole += area;
        middle = middle + spot.at * area;
        for (node, share) in spot.nodes.iter().zip(spot.share) {
            if let Some(slot) = weights.get_mut(*node) {
                *slot += share * area;
            }
        }
    }
    (weights, middle * (1.0 / whole))
}

fn turning(weights: &[f64], nodes: &[V3], way: V3, middle: V3) -> Vec<V3> {
    let all = weights.iter().zip(nodes);
    all.map(|(weight, p)| way.cross(*p - middle) * *weight).collect()
}

impl Case {
    pub fn solve(&self, scale: f64) -> Result<Answer, SimError> {
        self.solve_inner(scale, None)
    }

    pub fn solve_brittle(
        &self,
        scale: f64,
        s_ut_mpa: f64,
        s_uc_mpa: f64,
    ) -> Result<Answer, SimError> {
        self.solve_inner(scale, Some((s_ut_mpa, s_uc_mpa)))
    }

    fn solve_inner(
        &self,
        scale: f64,
        brittle: Option<(f64, f64)>,
    ) -> Result<Answer, SimError> {
        let near = self.body.bounds().map_or(0.0, |area| area.size().size()) * 1e-6;
        let mesh = mesh(&self.body, scale)
            .ok_or_else(|| wrong("the solid has no metal to divide".to_owned()))?;
        if mesh.poorest <= 0.0 {
            return Err(wrong("the mesh of this solid has a flat element".to_owned()));
        }
        if mesh.pieces > 1 {
            return Err(wrong(format!("the solid is in {} loose pieces", mesh.pieces)));
        }
        if self.supports.is_empty() && self.bearings.len() < 2 {
            return Err(wrong(if self.bearings.is_empty() {
                "no face is held".to_owned()
            } else {
                "one bearing alone lets the part tilt; name a second one".to_owned()
            }));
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
            for spot in &spots {
                for node in spot.nodes {
                    if let Some(p) = mesh.nodes.get(node) {
                        holds.stop(node, face.normal(*p));
                    }
                }
            }
            ties.push(shares(&spots, count));
        }
        for (weights, middle) in ties {
            for way in [V3::X, V3::Y, V3::Z] {
                holds.tie(weights.iter().map(|weight| way * *weight).collect());
                holds.tie(turning(&weights, &mesh.nodes, way, middle));
            }
        }
        for (index, face) in self.bearings.iter().enumerate() {
            let (weights, middle) = shares(&on(face)?, count);
            let across = face.way.normal();
            for way in [across, face.way.cross(across)] {
                holds.tie(weights.iter().map(|weight| way * *weight).collect());
            }
            if index == 0 && self.supports.is_empty() {
                holds.tie(weights.iter().map(|weight| face.way * *weight).collect());
                holds.tie(turning(&weights, &mesh.nodes, face.way, middle));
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
        if let (true, Some(face)) = (self.supports.is_empty(), self.bearings.first()) {
            let turns = load.iter().zip(&mesh.nodes).map(|(f, p)| (*p - face.at).cross(*f).dot(face.way));
            let (left, gross) = turns.fold((0.0, 0.0), |(sum, all), turn| (sum + turn, all + turn.abs()));
            if left.abs() > gross * 1e-3 {
                return Err(wrong(format!(
                    "the loads turn the part in its bearings: {:.1} Nm has nothing against it",
                    left * 1e-3
                )));
            }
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
            von_mises_mpa: Some(0.0),
            brittle_fi: brittle.map(|_| 0.0),
            brittle_sf: brittle.map(|_| f64::INFINITY),
            points: Vec::with_capacity(count),
        };
        let mut max_vm = 0.0_f64;
        let mut max_fi = 0.0_f64;
        let stresses = stresses(&mesh, elastic, &moved)?;
        for ((p, stress), moved) in mesh.nodes.iter().zip(stresses).zip(moved) {
            let [x, y, z, xy, yz, xz] = stress;
            let vm = von_mises_stress(x, y, z, xy, yz, xz);
            if vm > max_vm {
                max_vm = vm;
            }
            let reported = match brittle {
                Some((s_ut, s_uc)) => {
                    let assess = assess_brittle_stress([x, y, z, xy, yz, xz], s_ut, s_uc)?;
                    if assess.failure_index > max_fi {
                        max_fi = assess.failure_index;
                    }
                    assess.failure_index * s_ut
                }
                None => vm,
            };
            if reported > answer.stress_mpa {
                (answer.stress_mpa, answer.stress_at) = (reported, *p);
            }
            if moved.size() > answer.moved_mm {
                (answer.moved_mm, answer.moved_at) = (moved.size(), *p);
            }
            answer.points.push((*p, reported, moved));
        }
        answer.von_mises_mpa = Some(max_vm);
        if brittle.is_some() {
            answer.brittle_fi = Some(max_fi);
            answer.brittle_sf = Some(if max_fi > 0.0 { 1.0 / max_fi } else { f64::INFINITY });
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
