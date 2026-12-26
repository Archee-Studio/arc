use std::collections::BTreeMap;

use super::flat::Flat;
use super::joined::{Joined, centre, within};
use super::mate::{Axis, Body, Edge};
use super::point::{Hit, Numbered, Seat, Seen};
use super::teeth::{edged, rimmed};
use super::{plain, toothed};

const LISTED: usize = 40;

#[derive(Clone, Default)]
pub(super) struct Met {
    pub(super) edges: Vec<Edge>,
    pub(super) axis: Option<Axis>,
    pub(super) line: Option<[f64; 4]>,
    pub(super) home: Option<usize>,
    pub(super) flats: Vec<usize>,
}

impl Seen<'_> {
    fn sides(&self, flats: &[usize]) -> Vec<Edge> {
        let flats = flats.iter().filter_map(|at| self.all.get(*at));
        let ends = flats.filter_map(Flat::ends);
        ends.map(|(a, b)| [[a.x, a.y], [b.x, b.y]]).collect()
    }

    pub(super) fn met(&self, sets: &[Joined], own: &Joined, spot: [f64; 2]) -> Met {
        let flats: Vec<&Flat> = own
            .flats
            .iter()
            .filter_map(|at| self.all.get(*at))
            .collect();
        let line = centre(sets, self.all, own).and_then(|line| line.own.axis(self.all));
        let tight = if line.is_none() || edged(self.cuts, &flats) > 1 {
            own.face(self.all, spot)
        } else {
            None
        };
        Met {
            edges: tight.map_or_else(|| self.sides(&own.flats), |(_, rims)| rims),
            axis: line.map(Axis::along),
            line,
            home: own.home,
            flats: own.flats.clone(),
        }
    }

    fn rest(&self, sets: &[Joined], own: &Met, claimed: &[&Met]) -> Vec<Edge> {
        let (Some(home), Some(line)) = (own.home, own.line) else {
            return Vec::new();
        };
        let free = sets.iter().filter(|set| {
            let taken = claimed
                .iter()
                .any(|met| met.home == Some(home) && met.flats == set.flats);
            set.home == Some(home) && set.centred(line) && !taken
        });
        free.flat_map(|set| self.sides(&set.flats)).collect()
    }

    pub(super) fn bodies(&self, sets: &[Joined], hits: &[(&Numbered, Vec<Seat>)]) -> Vec<Body> {
        let seen = || {
            hits.iter()
                .flat_map(|(own, seats)| seats.iter().map(move |(_, hit)| (own, hit)))
                .filter_map(|(own, hit)| Some((own, hit.as_ref()?)))
        };
        let claimed: Vec<&Met> = seen().filter_map(|(_, hit)| hit.met()).collect();
        let wide = |met: &Met, edges: &[Edge]| Axis::breadth(met.axis, edges);
        let takes = |met: &Met, rest: &[Edge]| wide(met, &met.edges) * 2.0 >= wide(met, rest);
        let mut out: Vec<Body> = Vec::new();
        for (own, hit) in seen() {
            let (mut edges, axis) = match hit {
                Hit::Section(row) | Hit::Beside(row) => (row.edges.clone(), row.axis),
                other => match other.met() {
                    Some(met) => (met.edges.clone(), met.axis),
                    None => continue,
                },
            };
            let mut home = None;
            if let Hit::Joined(Some((block, handle)), _, met) = hit {
                home = met.home;
                let rest = self.rest(sets, met, &claimed);
                let taken = claimed.iter().any(|other| {
                    other.home == met.home && other.axis == met.axis && takes(other, &rest)
                });
                if takes(met, &rest) {
                    edges.extend(rest);
                } else if !taken {
                    out.push(Body {
                        name: format!("the rest of block {handle} {block:?}"),
                        numbered: true,
                        edges: rest,
                        axis,
                        home,
                    });
                }
            }
            out.push(Body {
                name: own.number.to_string(),
                numbered: true,
                edges,
                axis,
                home,
            });
        }
        let balls = self.found.iter().map(|own| {
            let [x, y] = own.at.map(plain);
            let name = format!("the {} centred {x},{y}", own.about);
            (name, own.frame.edges(&own.ring), own.frame.axis())
        });
        let rows = self.rows.iter().map(|own| {
            let name = format!("the {} {}", toothed(), own.place());
            (name, own.edges.clone(), own.axis)
        });
        for (name, edges, axis) in balls.chain(rows) {
            let own = Body {
                name,
                numbered: false,
                edges,
                axis,
                home: None,
            };
            if !out.iter().any(|other| other.same(&own)) {
                out.push(own);
            }
        }
        out
    }

    fn outline(&self, own: &Joined, spot: [f64; 2]) -> String {
        let flats: Vec<&Flat> = own
            .flats
            .iter()
            .filter_map(|at| self.all.get(*at))
            .collect();
        let place = |area: [f64; 4]| {
            let [x0, y0, x1, y1] = area.map(plain);
            format!("x{x0}..{x1} y{y0}..{y1}")
        };
        let whole = || format!("{}: {}", place(own.area), own.handles.join(" "));
        let Some((area, rims)) = own.face(self.all, spot) else {
            return format!("the lines joined end to end {}", whole());
        };
        let mut held: BTreeMap<&str, bool> = BTreeMap::new();
        for flat in &flats {
            *held.entry(&flat.handle).or_insert(true) &= rimmed(flat, area, &rims);
        }
        let (on, off): (Vec<_>, Vec<_>) = held.into_iter().partition(|(_, on)| *on);
        let [on, off] =
            [on, off].map(|own| own.into_iter().map(|(own, _)| own).collect::<Vec<_>>());
        let said = if on.is_empty() {
            "no line of it ends with it".to_owned()
        } else {
            on.join(" ")
        };
        let more = if off.is_empty() {
            String::new()
        } else if edged(self.cuts, &flats) > 1 || off.len() > LISTED {
            format!(
                ", joined end to end to {} lines, other parts among them",
                off.len()
            )
        } else {
            format!(", joined end to end to {}", off.join(" "))
        };
        format!("the closed outline {}: {said}{more}", place(area))
    }

    pub(super) fn gathered(&self, sets: &[Joined], own: &Joined, spot: [f64; 2]) -> String {
        let listed = |sets: &[&Joined]| {
            let handles: Vec<&str> = sets
                .iter()
                .flat_map(|own| own.handles.iter().map(AsRef::as_ref))
                .collect();
            if handles.len() <= LISTED {
                handles.join(" ")
            } else {
                format!("{} lines", handles.len())
            }
        };
        let mut out = vec![self.outline(own, spot)];
        let inner: Vec<&Joined> = sets
            .iter()
            .filter(|other| {
                other.home == own.home
                    && other.handles != own.handles
                    && within(other.area, own.area)
            })
            .collect();
        if !inner.is_empty() {
            out.push(format!("inside them {}", listed(&inner)));
        }
        if let Some(line) = centre(sets, self.all, own) {
            out.push(format!("centre line {}", line.own.handles.join(" ")));
            let along: Vec<&Joined> = line
                .along
                .into_iter()
                .filter(|other| !within(other.area, own.area))
                .collect();
            if !along.is_empty() {
                out.push(format!("also centred on it {}", listed(&along)));
            }
        }
        out.join(", ")
    }
}
