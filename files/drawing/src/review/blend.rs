use arc_cad::{Ink, P2, Path2};

use super::look::{CLOSE, Look};

fn corner((a, b): (P2, P2), (c, d): (P2, P2)) -> Option<P2> {
    let (u, v) = (a.way(b), c.way(d));
    let turn = u.x.mul_add(v.y, -(u.y * v.x));
    let gap = P2::new(c.x - a.x, c.y - a.y);
    let along = gap.x.mul_add(v.y, -(gap.y * v.x)) / turn;
    (turn.abs() > 1e-6).then(|| a.along(u, along))
}

pub(super) struct Blend {
    pub(super) sharp: P2,
    pub(super) ends: [P2; 2],
}

pub(super) fn blends(look: &Look<'_>) -> Vec<Blend> {
    let side = |center: P2, tip: P2| {
        look.lines.iter().find_map(|(ink, path)| {
            let Path2::Line(a, b) = path else {
                return None;
            };
            let long = a.to(*b);
            if *ink == Ink::Center || long < CLOSE {
                return None;
            }
            let way = a.way(*b);
            let along = P2::new(tip.x - a.x, tip.y - a.y).dot(way);
            let on = a.along(way, along.clamp(0.0, long)).to(tip) < CLOSE;
            let square =
                P2::new(tip.x - center.x, tip.y - center.y).dot(way).abs() < 0.02 * center.to(tip);
            (on && square).then_some((*a, *b))
        })
    };
    let own = look.lines.iter().filter_map(|(ink, path)| {
        let Path2::Arc { center, .. } = path else {
            return None;
        };
        if *ink == Ink::Center || path.closed() {
            return None;
        }
        let ends = [path.at(0.0), path.at(1.0)];
        let [from, to] = ends;
        let sharp = corner(side(*center, from)?, side(*center, to)?)?;
        Some(Blend { sharp, ends })
    });
    own.collect()
}
