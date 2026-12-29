pub(crate) use crate::ink::flat::P2;
use crate::layout::marks::pick::Shape;

impl Shape {
    pub(crate) fn same(&self, other: &Self) -> bool {
        let gap = |p: P2, q: P2, way: P2| P2::new(p.x - q.x, p.y - q.y).dot(way).abs();
        let ends = |(a, b): (P2, P2), (c, d): (P2, P2), way: P2| {
            (gap(a, c, way) < 0.05 && gap(b, d, way) < 0.05)
                || (gap(a, d, way) < 0.05 && gap(b, c, way) < 0.05)
        };
        match (self, other) {
            (
                Self::Along { a, b, upright, .. },
                Self::Along {
                    a: c,
                    b: d,
                    upright: turned,
                    ..
                },
            ) => {
                let way = if *upright {
                    P2::new(0.0, 1.0)
                } else {
                    P2::new(1.0, 0.0)
                };
                upright == turned && ends((*a, *b), (*c, *d), way)
            }
            (
                Self::Slant { a, b, way },
                Self::Slant {
                    a: c,
                    b: d,
                    way: next,
                },
            ) => way.dot(*next).abs() > 1.0 - 1e-6 && ends((*a, *b), (*c, *d), *way),
            (
                Self::Ring { at, r, .. },
                Self::Ring {
                    at: spot, r: size, ..
                },
            ) => at.to(*spot) < 0.05 && (r - size).abs() < 0.05,
            (
                Self::Angle { at, arms, .. },
                Self::Angle {
                    at: spot,
                    arms: (c, d),
                    ..
                },
            ) => {
                let like = |p: P2, q: P2| at.way(p).dot(spot.way(q)).abs() > 1.0 - 1e-6;
                at.to(*spot) < 0.05
                    && ((like(arms.0, *c) && like(arms.1, *d))
                        || (like(arms.0, *d) && like(arms.1, *c)))
            }
            _ => false,
        }
    }
}
