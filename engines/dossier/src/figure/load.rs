use arc_design::{Node, Value};

use super::{held, library, number};

const CUTS: [&str; 4] = ["first", "second", "third", "fourth"];
const SMALL: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Cut {
    pub(super) before: f64,
    pub(super) after: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Support,
    Load,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub(super) at: f64,
    pub(super) role: Role,
    pub(super) wide: f64,
    pub(super) force: [f64; 2],
    pub(super) bend: [Cut; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Beam {
    pub(super) points: Vec<Point>,
    pub(super) torque: Option<(f64, f64, f64)>,
    pub(super) rod: Vec<[f64; 3]>,
}

fn turned(before: f64, turn: f64) -> Cut {
    Cut {
        before,
        after: before - turn,
    }
}

fn inner<'n>(node: &'n Node, name: &str) -> Option<&'n Node> {
    node.nodes.iter().find(|inner| inner.name == name)
}

fn rows(node: &Node) -> Option<&Vec<Value>> {
    let Some(Value::List(rows)) = node.fact("loads") else {
        return None;
    };
    let cut = ["start", "end", "first"].iter().all(|name| {
        let cut = inner(node, name);
        cut.is_some_and(|cut| cut.fact("up").is_some() && cut.fact("side").is_some())
    });
    (cut && number(node, "left_up").is_some()).then_some(rows)
}

fn stepped(node: &Node, span: f64, points: &[Point]) -> Option<Vec<[f64; 3]>> {
    let bent = inner(node, "bent")?;
    let size = |name: &str| number(bent, name);
    let (seat, one, next) = (size("seat_d")?, size("one_d")?, size("next_d")?);
    let half = number(node, "width")? / 2.0;
    let (at, hub) = (size("at_one")?, size("hub")?);
    let (from, middle) = (at - hub / 2.0, at + hub / 2.0);
    let far = size("collar")? + size("next_hub")?;
    let mut rod = vec![[-half, from, seat], [from, middle, one]];
    if far > SMALL {
        let seam = middle + size("collar")?;
        rod.push([middle, seam, one.min(next)]);
        rod.push([seam, middle + far, next]);
    }
    rod.push([middle + far, span + half, seat]);
    let thick = inner(node, "end").and_then(|end| number(end, "size"));
    let ends = points.iter().filter(|point| point.role == Role::End);
    for (end, thick) in ends.filter_map(|end| Some((end, thick?))) {
        let (low, high) = (end.at - end.wide / 2.0, end.at + end.wide / 2.0);
        if low < 0.0 {
            rod.push([low, -half, thick]);
        } else {
            rod.push([span + half, high, thick]);
        }
    }
    Some(rod)
}

fn decides(node: &Node, home: &Node) -> bool {
    let built = home.nodes.iter().any(|kid| kid.walk().any(|one| one.solid));
    let top = number(node, "moment").unwrap_or_default();
    let others = home.nodes.iter().filter(|kid| kid.path != node.path);
    let mut others = others.filter(|kid| rows(kid).is_some());
    built && others.all(|kid| number(kid, "moment").is_none_or(|moment| moment <= top))
}

impl Beam {
    pub(super) fn of(node: &Node, home: Option<&Node>) -> Option<Self> {
        if let Some(cuts) = node.fact("cuts") {
            return Self::planned(node, cuts);
        }
        if rows(node).is_some() {
            return home
                .filter(|home| !library(home) || decides(node, home))
                .and_then(|home| Self::plain(node, home));
        }
        let own = node.nodes.iter().find(|inner| rows(inner).is_some());
        let own = own.filter(|_| library(node));
        own.and_then(|own| Self::plain(own, node))
    }

    pub(super) fn idle(&self) -> bool {
        let still = |point: &Point| point.force.iter().all(|force| force.abs() < 1.0);
        self.points.iter().all(still)
    }

    fn built(mut points: Vec<Point>, span: f64, torque: Option<f64>) -> Self {
        points.sort_by(|a, b| a.at.total_cmp(&b.at));
        let loads = points.iter().filter(|point| point.role != Role::Support);
        let loads: Vec<f64> = loads.map(|point| point.at).collect();
        let ends = loads.first().zip(loads.last());
        let torque = torque.zip(ends).and_then(|(torque, (from, to))| {
            let kept = (to - from).abs() > SMALL && torque.abs() > SMALL && span > 0.0;
            kept.then_some((*from, *to, torque))
        });
        Self {
            points,
            torque,
            rod: Vec::new(),
        }
    }

    fn planned(node: &Node, cuts: &Value) -> Option<Self> {
        let home = inner(node, "sums").unwrap_or(node);
        let (flat, tilt) = (inner(home, "flat")?, inner(home, "tilt")?);
        let span = number(node, "span")?;
        let end = |name: &str, at: f64, cut: &str| {
            let side = number(flat, &format!("{name}_side"))?;
            let moved = number(tilt, &format!("{name}_up"))?;
            Some(Point {
                at,
                role: Role::Support,
                wide: 0.0,
                force: [number(flat, &format!("{name}_up"))?, side + moved],
                bend: ["up", "side"].map(|way| turned(held(cuts, &format!("{way}_{cut}")), 0.0)),
            })
        };
        let wheel = |name: &str, at: &str, wide: &str| {
            let load = node.fact(name)?;
            Some(Point {
                at: number(node, at)?,
                role: Role::Load,
                wide: number(node, wide)?,
                force: [held(load, "up"), held(load, "side")],
                bend: ["up", "side"].map(|way| {
                    let turn = held(cuts, &format!("{way}_{name}_turn"));
                    turned(held(cuts, &format!("{way}_{name}")), turn)
                }),
            })
        };
        let mut points = vec![
            end("left", 0.0, "start")?,
            end("right", span, "end")?,
            wheel("one", "at_one", "hub")?,
        ];
        if number(node, "next_hub").is_some_and(|wide| wide > 0.0) {
            points.push(wheel("next", "at_next", "next_hub")?);
        }
        let drive = node.fact("drive").and_then(Value::text);
        let ends: &[(&str, usize)] = match drive {
            Some("both") => &[("at_end", 2), ("at_back", 3)],
            Some("none") | None => &[],
            Some(_) => &[("at_end", 2)],
        };
        for &(at, row) in ends {
            let out = rows(flat).and_then(|rows| rows.get(row));
            points.push(Point {
                at: number(node, at)?,
                role: Role::End,
                wide: number(node, "long_end").unwrap_or_default(),
                force: ["up", "side"].map(|way| out.map_or(0.0, |row| held(row, way))),
                bend: [Cut::default(); 2],
            });
        }
        let rod = stepped(node, span, &points).unwrap_or_default();
        Some(Self {
            rod,
            ..Self::built(points, span, number(node, "torque"))
        })
    }

    fn plain(node: &Node, home: &Node) -> Option<Self> {
        let span = number(node, "span")?;
        let cut = |name: &str, turn: f64| {
            let cut = inner(node, name)?;
            let up = turned(number(cut, "up")?, turn);
            Some([up, turned(number(cut, "side")?, 0.0)])
        };
        let end = |name: &str, at: f64, spot: &str| {
            let force = [format!("{name}_up"), format!("{name}_side")];
            Some(Point {
                at,
                role: Role::Support,
                wide: 0.0,
                force: [number(node, &force[0])?, number(node, &force[1])?],
                bend: cut(spot, 0.0)?,
            })
        };
        let mut points = vec![end("left", 0.0, "start")?, end("right", span, "end")?];
        for (row, name) in rows(node)?.iter().zip(CUTS) {
            points.push(Point {
                at: held(row, "at"),
                role: Role::Load,
                wide: 0.0,
                force: [held(row, "up"), held(row, "side")],
                bend: cut(name, held(row, "turn"))?,
            });
        }
        let top = number(node, "moment");
        let judged = home.nodes.iter().find(|inner| {
            let own = number(inner, "moment").zip(top);
            let same = own.is_some_and(|(own, top)| own > 0.0 && (own - top).abs() <= SMALL * top);
            same && inner.path != node.path
        });
        let torque = judged.and_then(|judged| number(judged, "torque"));
        Some(Self::built(points, span, torque))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use arc_design::{Design, Library, Node};

    use super::{Beam, Cut, number};

    const RIG: &str = "arc 0.1.0

use std/sizing
use std/strength

part rig {
  cad = { language = \"LANGUAGE\" }
  one = mesh_load { torque = 90 Nm, pitch_d = 200 mm, helix = 12 deg, toward = 70 deg, driven = true, clockwise = true }
  two = mesh_load { torque = 90 Nm, pitch_d = 60 mm, helix = 9 deg, toward = 200 deg, driven = false, clockwise = true, thrust = \"front\" }
  middle = shaft_plan { inside = 160 mm, hub = 50 mm, one = one.load, next_hub = 60 mm, next = two.load, torque = 90 Nm, speed = 300 rpm, hours = 8000 h }
  last = shaft_plan { inside = 160 mm, hub = 50 mm, one = one.load, torque = 90 Nm, speed = 300 rpm, hours = 8000 h, drive = \"front\", end_up = 900 N }
  bare = shaft_loads { span = 600 mm, loads = [{ n = 1, at = 200 mm, up = -4 kN, side = 1.2 kN }, { n = 2, at = 700 mm, up = -1.5 kN, side = 0 kN, turn = 60 Nm }] }
  core = shaft_least { moment = bare.moment, torque = 350 Nm, tensile = 600 MPa }
}
";

    pub(in super::super) fn built(language: &str) -> Design {
        let text = RIG.replace("LANGUAGE", language);
        let library = Library::load("rig.arcl", &|_| Some(text.clone())).unwrap();
        arc_design::design(&library, None).unwrap().0
    }

    fn node<'d>(design: &'d Design, path: &str) -> &'d Node {
        design.root.find(path).unwrap()
    }

    #[test]
    fn the_diagram_holds_the_moments_the_sums_use() {
        let design = built("en");
        for name in ["middle", "last"] {
            let beam = Beam::of(node(&design, name), None).unwrap();
            for (index, way) in ["up", "side"].into_iter().enumerate() {
                let plane = node(&design, &format!("{name}.bent.{way}"));
                let got = |fact: &str| number(plane, fact).unwrap();
                let at = |x: f64| {
                    let point = beam.points.iter().find(|point| (point.at - x).abs() < 1e-9);
                    point.unwrap().bend[index]
                };
                let span = got("span");
                assert_eq!(at(0.0).after.to_bits(), got("start").to_bits());
                assert_eq!(at(span).before.to_bits(), got("end").to_bits());
                let first = Cut {
                    before: got("one"),
                    after: got("one") - got("one_turn"),
                };
                assert_eq!(at(got("at_one")), first);
                if got("next_hub") > 0.0 {
                    let second = Cut {
                        before: got("next"),
                        after: got("next") - got("next_turn"),
                    };
                    assert_eq!(at(number(node(&design, name), "at_next").unwrap()), second);
                }
            }
        }
    }

    #[test]
    fn the_forces_balance() {
        let design = built("en");
        for name in ["middle", "last", "bare"] {
            let beam = Beam::of(node(&design, name), Some(&design.root)).unwrap();
            assert!(beam.torque.is_some(), "{name}");
            for index in 0..2 {
                let sum: f64 = beam.points.iter().map(|point| point.force[index]).sum();
                assert!(sum.abs() < 1e-3, "{name} {index}: {sum}");
                let mut moment = 0.0;
                for pair in beam.points.windows(2) {
                    let shear: f64 = beam
                        .points
                        .iter()
                        .filter(|p| p.at <= pair[0].at)
                        .map(|p| p.force[index])
                        .sum();
                    moment = shear.mul_add(pair[1].at - pair[0].at, moment);
                    assert!(
                        (moment - pair[1].bend[index].before).abs() < 1.0,
                        "{name} {index}"
                    );
                    moment = pair[1].bend[index].after;
                }
            }
        }
    }
}
