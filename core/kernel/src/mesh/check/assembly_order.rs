use std::collections::HashMap;

use rayon::prelude::*;

use crate::geom::{Aabb3, Vec3};

use crate::mesh::check::clash::{AssemblyBody, meant, transform_mesh};
use crate::mesh::check::ring::sprung;
use crate::mesh::check::sweep::{Leg, Mover, body_blocked_by, face_directions, main_directions};
use crate::mesh::error::MeshError;

const AXES: usize = 6;
const LEAST_LEG: f64 = 1e-3;
const FINE_LEG: f64 = 1e-4;
const MOST_STOPS: usize = 48;

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractionStep {
    pub step: usize,
    pub name: String,
    pub with: Vec<String>,
    pub part_type: String,
    pub first: Vec<(Vec3, f64)>,
    pub direction: Vec3,
    pub flexible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyOrderReport {
    pub order: Vec<ExtractionStep>,
    pub blocked: Vec<String>,
    pub checked_bodies: usize,
    pub skipped_bodies: usize,
    pub complete: bool,
    pub disclosure: String,
}

struct Yard<'a> {
    bodies: &'a [AssemblyBody],
    shared: &'a [Vec<String>],
    movers: Vec<Mover>,
    own: Vec<Vec<usize>>,
    rings: Vec<Vec<(usize, [usize; 2])>>,
    ways: Vec<Vec3>,
    main: usize,
    reach: f64,
    known: HashMap<(usize, usize, usize), bool>,
    order: Vec<ExtractionStep>,
    stuck: Vec<usize>,
}

struct Turn {
    legs: Vec<(Vec3, f64)>,
    way: usize,
}

impl<'a> Yard<'a> {
    fn new(bodies: &'a [AssemblyBody], shared: &'a [Vec<String>]) -> Result<Self, MeshError> {
        let ways = main_directions();
        let mut out = Self {
            bodies,
            shared,
            movers: Vec::with_capacity(bodies.len()),
            own: Vec::with_capacity(bodies.len()),
            rings: Vec::with_capacity(bodies.len()),
            main: ways.len(),
            ways,
            reach: 0.0,
            known: HashMap::new(),
            order: Vec::with_capacity(bodies.len()),
            stuck: Vec::new(),
        };
        let mut scene: Option<Aabb3> = None;
        let mut opened = Vec::with_capacity(bodies.len());
        let movers = bodies.par_iter().map(|body| Mover::new(transform_mesh(&body.mesh, &body.pose)?));
        for mover in movers.collect::<Result<Vec<_>, MeshError>>()? {
            scene = Some(scene.map_or(mover.aabb, |all| all.union(mover.aabb)));
            let main = out.ways.get(..out.main).unwrap_or_default().to_vec();
            let mut own = Vec::new();
            for way in face_directions(&mover.mesh, &main)? {
                own.push(out.way(way));
            }
            out.own.push(own);
            opened.push(sprung(&mover.mesh)?);
            out.movers.push(mover);
        }
        for ring in opened {
            let mut found = Vec::new();
            if let Some((axis, meshes)) = ring {
                let along = [out.way(axis), out.way(-axis)];
                for mesh in meshes {
                    found.push((out.movers.len(), along));
                    out.movers.push(Mover::new(mesh)?);
                }
            }
            out.rings.push(found);
        }
        out.reach = scene.map_or(0.0, |all| all.extents().norm()).max(1e-3) * 1.5;
        Ok(out)
    }

    fn way(&mut self, way: Vec3) -> usize {
        self.ways.iter().position(|known| *known == way).unwrap_or_else(|| {
            self.ways.push(way);
            self.ways.len() - 1
        })
    }

    fn name(&self, at: usize) -> String {
        self.bodies.get(at).map_or_else(String::new, |body| body.name.clone())
    }

    fn size(&self, own: usize) -> f64 {
        self.movers.get(own).map_or(0.0, |mover| mover.aabb.extents().norm())
    }

    fn stops(&self, own: usize, other: usize) -> bool {
        let pair = self.bodies.get(own).zip(self.bodies.get(other));
        own != other && pair.is_some_and(|(one, two)| !two.bends && !meant(self.shared, &one.name, &two.name))
    }

    fn blocked(&mut self, own: usize, mover: usize, other: usize, way: usize) -> Result<bool, MeshError> {
        if !self.stops(own, other) {
            return Ok(false);
        }
        if let Some(known) = self.known.get(&(mover, other, way)) {
            return Ok(*known);
        }
        let (Some(moved), Some(still), Some(dir)) = (self.movers.get(mover), self.movers.get(other), self.ways.get(way)) else {
            return Ok(false);
        };
        let found = body_blocked_by(moved, still, Leg { from: Vec3::ZERO, dir: *dir, long: self.reach })?;
        self.known.insert((mover, other, way), found);
        Ok(found)
    }

    fn open(&self, own: usize, among: &[usize], leg: Leg) -> Result<bool, MeshError> {
        let Some(moved) = self.movers.get(own) else {
            return Ok(false);
        };
        for &other in among.iter().filter(|other| self.stops(own, **other)) {
            if let Some(still) = self.movers.get(other)
                && body_blocked_by(moved, still, leg)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn farthest(&self, own: usize, among: &[usize], from: Vec3, dir: Vec3) -> Result<f64, MeshError> {
        let (mut free, mut shut) = (0.0, LEAST_LEG);
        while shut < self.reach && self.open(own, among, Leg { from, dir, long: shut })? {
            free = shut;
            shut *= 2.0;
        }
        while free > 0.0 && shut - free > FINE_LEG {
            let long = f64::midpoint(free, shut);
            if self.open(own, among, Leg { from, dir, long })? {
                free = long;
            } else {
                shut = long;
            }
        }
        Ok(free)
    }

    fn round_corners(&self, own: usize, among: &[usize]) -> Result<Option<Turn>, MeshError> {
        let faces = self.own.get(own).into_iter().flatten().copied();
        let ways: Vec<usize> = (0..AXES).chain(faces).collect();
        let mut stops: Vec<(Vec3, Vec<(Vec3, f64)>)> = vec![(Vec3::ZERO, Vec::new())];
        let mut at = 0;
        while let Some((from, legs)) = stops.get(at).cloned() {
            for &way in &ways {
                let Some(&dir) = self.ways.get(way) else { continue };
                if self.open(own, among, Leg { from, dir, long: self.reach })? {
                    return Ok(Some(Turn { legs, way }));
                }
                let long = self.farthest(own, among, from, dir)?;
                let stop = from + dir.scale(long);
                let fresh = stops.iter().all(|(known, _)| known.distance(stop) >= LEAST_LEG);
                if fresh && stops.len() < MOST_STOPS {
                    stops.push((stop, legs.iter().copied().chain([(dir, long)]).collect()));
                }
            }
            at += 1;
        }
        Ok(None)
    }

    fn clear(&mut self, own: usize, mover: usize, among: &[usize], way: usize) -> Result<bool, MeshError> {
        for &other in among {
            if self.blocked(own, mover, other, way)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn free(&mut self, own: usize, among: &[usize]) -> Result<Option<usize>, MeshError> {
        let faces = self.own.get(own).cloned().unwrap_or_default();
        for way in (0..self.main).chain(faces) {
            if self.clear(own, own, among, way)? {
                return Ok(Some(way));
            }
        }
        for (mover, along) in self.rings.get(own).cloned().unwrap_or_default() {
            for way in along {
                if self.clear(own, mover, among, way)? {
                    return Ok(Some(way));
                }
            }
        }
        let bends = self.bodies.get(own).is_some_and(|body| body.bends);
        Ok(bends.then_some(0))
    }

    fn carried(&mut self, first: usize, among: &[usize], way: usize, most: usize) -> Result<Option<Vec<usize>>, MeshError> {
        let mut group = vec![first];
        let mut at = 0;
        while let Some(&own) = group.get(at) {
            for &other in among {
                if !group.contains(&other) && self.blocked(own, own, other, way)? {
                    group.push(other);
                    if group.len() >= most {
                        return Ok(None);
                    }
                }
            }
            at += 1;
        }
        Ok(Some(group))
    }

    fn group(&mut self, among: &[usize]) -> Result<Option<(usize, Vec<usize>)>, MeshError> {
        let mut best: Option<(usize, Vec<usize>)> = None;
        let faces = among.iter().filter_map(|own| self.own.get(*own)).flatten().copied();
        let mut ways: Vec<usize> = faces.collect();
        ways.sort_unstable();
        ways.dedup();
        for way in (0..AXES).chain(ways) {
            for &first in among {
                let most = best.as_ref().map_or(among.len(), |(_, group)| group.len());
                if let Some(group) = self.carried(first, among, way, most)? {
                    best = Some((way, group));
                }
            }
        }
        Ok(best)
    }

    fn step(&mut self, own: usize, with: Vec<String>, way: usize) {
        let body = self.bodies.get(own);
        self.order.push(ExtractionStep {
            step: self.order.len(),
            name: self.name(own),
            with,
            first: Vec::new(),
            part_type: body.map_or_else(String::new, |body| body.part_type.clone()),
            direction: self.ways.get(way).copied().unwrap_or(Vec3::UNIT_Z),
            flexible: body.is_some_and(|body| body.bends),
        });
    }

    fn take_apart(&mut self, mut among: Vec<usize>) -> Result<(), MeshError> {
        while !among.is_empty() {
            let before = among.len();
            for own in among.clone() {
                if let Some(way) = self.free(own, &among)? {
                    among.retain(|other| *other != own);
                    self.step(own, Vec::new(), way);
                }
            }
            if among.len() < before {
                continue;
            }
            let Some((way, group)) = self.group(&among)? else {
                among.sort_by(|a, b| self.size(*a).total_cmp(&self.size(*b)));
                for own in among.clone() {
                    if let Some(turn) = self.round_corners(own, &among)? {
                        among.retain(|other| *other != own);
                        self.step(own, Vec::new(), turn.way);
                        if let Some(step) = self.order.last_mut() {
                            step.first = turn.legs;
                        }
                    }
                }
                if among.len() == before {
                    self.stuck.append(&mut among);
                }
                continue;
            };
            among.retain(|other| !group.contains(other));
            if let Some(largest) = group.iter().copied().max_by(|a, b| self.size(*a).total_cmp(&self.size(*b))) {
                let with = group.iter().filter(|own| **own != largest).map(|own| self.name(*own)).collect();
                self.step(largest, with, way);
            }
            self.take_apart(group)?;
        }
        Ok(())
    }
}

fn build_disclosure(
    total: usize,
    checked: usize,
    skipped: usize,
    blocked: usize,
    dirs_count: usize,
) -> String {
    if skipped > 0 {
        format!(
            "checked {checked} of {total} bodies with {dirs_count} directions and their own faces, alone, in groups or around corners; {skipped} skipped due to max_bodies limit; {blocked} blocked"
        )
    } else {
        format!(
            "checked all {checked} bodies with {dirs_count} directions and their own faces, alone, in groups or around corners; 0 skipped; {blocked} blocked"
        )
    }
}

pub fn solve_assembly_order(
    bodies: &[AssemblyBody],
    max_bodies: Option<usize>,
    shared: &[Vec<String>],
) -> Result<AssemblyOrderReport, MeshError> {
    let total = bodies.len();
    let checked = match max_bodies {
        Some(limit) => limit.min(total),
        None => total,
    };
    let skipped = total.saturating_sub(checked);

    let some = bodies.get(..checked).unwrap_or(bodies);
    let mut yard = Yard::new(some, shared)?;
    yard.take_apart((0..checked).collect())?;
    yard.stuck.sort_unstable();
    let blocked: Vec<String> = yard.stuck.iter().map(|own| yard.name(*own)).collect();
    let disclosure = build_disclosure(total, checked, skipped, blocked.len(), yard.main);
    Ok(AssemblyOrderReport {
        order: yard.order,
        complete: blocked.is_empty() && skipped == 0,
        blocked,
        checked_bodies: checked,
        skipped_bodies: skipped,
        disclosure,
    })
}
