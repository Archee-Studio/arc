use std::f64::consts::{FRAC_PI_2, PI};

pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::bond::sum;
use crate::layout::marks::form::{CLOSE, Edge, Form, Part};
use crate::layout::marks::pick::{Plan, Shape, even, neat};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Joint {
    Sharp,
    Fillet,
}

fn joint(form: &Form, index: usize, other: usize) -> Option<Joint> {
    let (Some(edge), Some(next)) = (form.edges.get(index), form.edges.get(other)) else {
        return None;
    };
    let touch = |p: P2, e: &Edge| p.to(e.a) < CLOSE || p.to(e.b) < CLOSE;
    if touch(edge.a, next) || touch(edge.b, next) {
        return Some(Joint::Sharp);
    }
    let bridged = form.bits.iter().any(|bit| {
        if !matches!(bit.part, Part::Round(_)) {
            return false;
        }
        let Some((p, q)) = bit.ends else {
            return false;
        };
        (touch(p, edge) && touch(q, next)) || (touch(q, edge) && touch(p, next))
    });
    bridged.then_some(Joint::Fillet)
}

impl Plan<'_> {
    pub(crate) fn slants(&mut self) {
        let form = self.form;
        for (index, edge) in form.edges.iter().enumerate() {
            if !edge.slanted() {
                continue;
            }
            for (other, next) in form.edges.iter().enumerate() {
                if form.net_of(Part::Edge(index)) != form.net_of(Part::Edge(other))
                    || other == index
                {
                    continue;
                }
                let turn = edge
                    .normal
                    .x
                    .mul_add(next.normal.y, -(edge.normal.y * next.normal.x));
                if turn.abs() > 1e-3 {
                    self.corner(index, other);
                    continue;
                }
                if other < index {
                    continue;
                }
                let off = edge.off(next.a);
                if off.abs() < 0.1 {
                    continue;
                }
                let way = edge.a.way(edge.b);
                let along = |p: P2| P2::new(p.x - edge.a.x, p.y - edge.a.y).dot(way);
                let long = edge.a.to(edge.b);
                let (s, t) = (along(next.a), along(next.b));
                let (low, high) = (s.min(t).max(0.0), s.max(t).min(long));
                if high - low < CLOSE {
                    continue;
                }
                let foot = edge.a.along(way, if low > CLOSE { high } else { low });
                let tip = foot.along(edge.normal, off);
                let mid = edge.a.along(way, f64::midpoint(low, high));
                let void = !(self.solid)(mid.along(edge.normal, off / 2.0));
                let row = sum(&[
                    (1.0, &self.model.pull(form, other, next, tip)),
                    (-1.0, &self.model.pull(form, index, edge, foot)),
                ]);
                let cost = if void { 50.0 } else { 56.0 } + neat(off.abs());
                self.put(
                    Shape::Slant {
                        a: foot,
                        b: tip,
                        way: foot.way(tip),
                    },
                    off.abs(),
                    cost,
                    row,
                );
            }
            let ends = [edge.a, edge.b].map(|p| {
                let corner = form.corners.iter().find(|corner| corner.at.to(p) < CLOSE)?;
                self.model.corner(form, corner.parts, corner.at)
            });
            if let [Some((ax, ay)), Some((bx, by))] = ends {
                let way = edge.a.way(edge.b);
                let row = sum(&[(way.x, &bx), (way.y, &by), (-way.x, &ax), (-way.y, &ay)]);
                let long = edge.a.to(edge.b);
                let dx = (edge.b.x - edge.a.x).abs();
                let dy = (edge.b.y - edge.a.y).abs();
                let base = if neat(dx) > 1.0 || neat(dy) > 1.0 {
                    52.0
                } else {
                    105.0
                };
                let shape = Shape::Slant {
                    a: edge.a,
                    b: edge.b,
                    way,
                };
                self.put(shape, long, base + neat(long), row);
            }
            let m = edge.middle();
            let level = P2::new(1.0, 0.0);
            let way = edge.normal.left();
            let way = if way.y < 0.0 {
                P2::new(-way.x, -way.y)
            } else {
                way
            };
            let turn = way.y.atan2(way.x);
            let (arm, turn) = if turn > FRAC_PI_2 {
                (P2::new(-1.0, 0.0), PI - turn)
            } else {
                (level, turn)
            };
            let low = if edge.a.y < edge.b.y { edge.a } else { edge.b };
            let shape = Shape::Angle {
                at: low,
                arms: (low.along(arm, 10.0), low.along(way, 10.0)),
                starts: (0.0, low.to(m)),
                ray: false,
            };
            let row = self.model.tilt(index);
            self.put(shape, turn.to_degrees(), 100.0 + even(turn), row);
        }
    }

    fn corner(&mut self, index: usize, other: usize) {
        let form = self.form;
        let (Some(edge), Some(next)) = (form.edges.get(index), form.edges.get(other)) else {
            return;
        };
        if next.slanted() && other < index {
            return;
        }
        let Some(meet) = joint(form, index, other) else {
            return;
        };
        let det = edge
            .normal
            .x
            .mul_add(next.normal.y, -(edge.normal.y * next.normal.x));
        let (p, q) = (edge.normal.dot(edge.a), next.normal.dot(next.a));
        let at = P2::new(
            p.mul_add(next.normal.y, -(q * edge.normal.y)) / det,
            edge.normal.x.mul_add(q, -(next.normal.x * p)) / det,
        );
        let away = |e: &Edge| {
            let (near, far) = if at.to(e.a) < at.to(e.b) {
                (e.a, e.b)
            } else {
                (e.b, e.a)
            };
            (near, far, at.to(near))
        };
        let (one, two) = (away(edge), away(next));
        let blend = one.2.max(two.2);
        if blend > 0.15 * self.size || one.2 > at.to(one.1) || two.2 > at.to(two.1) {
            return;
        }
        let (u, v) = (at.way(one.1), at.way(two.1));
        let open = u.dot(v).clamp(-1.0, 1.0).acos();
        let bisect = P2::default().way(P2::new(u.x + v.x, u.y + v.y));
        let step = (0.02 * self.size).max(0.2) + blend;
        let filled = (self.solid)(at.along(bisect, step));
        let (arm, sweep) = if filled {
            let arm = if next.slanted() || one.1.to(at) < 0.0 {
                u
            } else {
                v
            };
            (P2::new(-arm.x, -arm.y), PI - open)
        } else {
            (P2::default(), open)
        };
        let turned = if next.slanted() { v } else { u };
        let arms = if filled { (arm, turned) } else { (v, u) };
        let reach = |way: P2, long: f64, near: f64| {
            if way.dot(u) > 1.0 - 1e-9 || way.dot(v) > 1.0 - 1e-9 {
                long
            } else {
                -near.max(0.1)
            }
        };
        let starts = (reach(arms.0, at.to(two.1), 0.0), at.to(one.1));
        let shape = Shape::Angle {
            at,
            arms: (at.along(arms.0, 10.0), at.along(arms.1, 10.0)),
            starts,
            ray: false,
        };
        let row = sum(&[
            (1.0, &self.model.tilt(index)),
            (-1.0, &self.model.tilt(other)),
        ]);
        if meet == Joint::Fillet && even(sweep) > 10.0 {
            return;
        }
        let frac = if even(sweep) > 10.0 { 60.0 } else { 0.0 };
        let cost = 60.0 + even(sweep) / 4.0 + frac + 20.0 * blend / self.size;
        self.put(shape, sweep.to_degrees(), cost, row);
    }
}
