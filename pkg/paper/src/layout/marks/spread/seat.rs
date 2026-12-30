use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::measure::times;
use crate::layout::marks::pick::Shape;
use crate::layout::marks::place::Frame;
use crate::layout::marks::spread::Sketch;

const SAME: f64 = 0.05;

fn off(p: P2, (a, b): (P2, P2)) -> f64 {
    let long = a.to(b);
    if long < SAME {
        return p.to(a);
    }
    let way = a.way(b);
    let along = P2::new(p.x - a.x, p.y - a.y).dot(way).clamp(0.0, long);
    p.to(a.along(way, along))
}

impl Sketch {
    pub(crate) fn seat(
        &mut self,
        frame: &Frame,
        (from, to): (V3, V3),
        r: f64,
        label: &str,
    ) -> bool {
        let axis = (frame.flat(from), frame.flat(to));
        let mut taken = false;
        for pick in &mut self.choice.picks {
            let held = match &pick.shape {
                Shape::Ring {
                    at,
                    r: own,
                    whole: true,
                    ..
                } => (own - r).abs() < SAME && off(*at, axis) < SAME,
                Shape::Slant { a, b, .. } if pick.sign == "\u{2300}" => {
                    (pick.value - 2.0 * r).abs() < SAME && off(a.mix(*b, 0.5), axis) < SAME
                }
                _ => false,
            };
            if held && pick.hold.asked {
                pick.label = Some(format!("{}{label}", times(pick.count)));
                taken = true;
            }
        }
        taken
    }
}
