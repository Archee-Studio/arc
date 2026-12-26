use std::f64::consts::TAU;

const NONE: f64 = 1e-12;

pub(super) type P = (f64, f64);

pub(super) fn add(a: P, b: P, by: f64) -> P {
    (b.0.mul_add(by, a.0), b.1.mul_add(by, a.1))
}

pub(super) fn dot(a: P, b: P) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1)
}

pub(super) fn cross(a: P, b: P) -> f64 {
    a.0.mul_add(b.1, -(a.1 * b.0))
}

pub(super) fn unit(a: P) -> P {
    let size = a.0.hypot(a.1).max(NONE);
    (a.0 / size, a.1 / size)
}

const fn left(a: P) -> P {
    (-a.1, a.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Elem {
    Line { at: P, way: P },
    Arc { center: P, r: f64 },
}

fn bulge(from: P, to: P, center: P) -> f64 {
    let (a, b) = (add(from, center, -1.0), add(to, center, -1.0));
    (cross(a, b).atan2(dot(a, b)) / 4.0).tan()
}

impl Elem {
    pub(super) fn way(&self, k: P) -> P {
        match self {
            Self::Line { way, .. } => *way,
            Self::Arc { center, .. } => left(unit(add(k, *center, -1.0))),
        }
    }

    pub(super) fn inner(&self, k: P, into: P) -> P {
        let out = left(self.way(k));
        if dot(out, into) < 0.0 {
            (-out.0, -out.1)
        } else {
            out
        }
    }

    pub(super) fn shifted(&self, by: P) -> Self {
        match self {
            Self::Line { at, way } => Self::Line {
                at: add(*at, by, 1.0),
                way: *way,
            },
            Self::Arc { center, r } => Self::Arc {
                center: add(*center, by, 1.0),
                r: *r,
            },
        }
    }

    pub(super) fn flipped(&self) -> Self {
        match self {
            Self::Line { at, way } => Self::Line {
                at: (-at.0, at.1),
                way: (-way.0, way.1),
            },
            Self::Arc { center, r } => Self::Arc {
                center: (-center.0, center.1),
                r: *r,
            },
        }
    }

    fn grown(&self, k: P, into: P, by: f64) -> Option<Self> {
        let normal = self.inner(k, into);
        match self {
            Self::Line { at, way } => Some(Self::Line {
                at: add(*at, normal, by),
                way: *way,
            }),
            Self::Arc { center, r } => {
                let side = dot(normal, add(k, *center, -1.0)).signum();
                let r = side.mul_add(by, *r);
                (r > NONE).then_some(Self::Arc { center: *center, r })
            }
        }
    }

    pub(super) fn off(&self, p: P) -> f64 {
        match self {
            Self::Line { at, way } => cross(add(p, *at, -1.0), *way).abs(),
            Self::Arc { center, r } => {
                let out = add(p, *center, -1.0);
                (out.0.hypot(out.1) - r).abs()
            }
        }
    }

    pub(super) fn foot(&self, p: P) -> P {
        match self {
            Self::Line { at, way } => add(*at, *way, dot(add(p, *at, -1.0), *way)),
            Self::Arc { center, r } => add(*center, unit(add(p, *center, -1.0)), *r),
        }
    }

    pub(super) fn walk(&self, k: P, toward: P, by: f64) -> P {
        match self {
            Self::Line { .. } => add(k, toward, by),
            Self::Arc { center, r } => {
                let turn = (by / r) * cross(add(k, *center, -1.0), toward).signum();
                let (sin, cos) = turn.sin_cos();
                let out = add(k, *center, -1.0);
                let spun = (
                    out.0.mul_add(cos, -(out.1 * sin)),
                    out.0.mul_add(sin, out.1 * cos),
                );
                add(*center, spun, 1.0)
            }
        }
    }

    pub(super) fn bulge(&self, from: P, to: P) -> f64 {
        match self {
            Self::Line { .. } => 0.0,
            Self::Arc { center, .. } => bulge(from, to, *center),
        }
    }

    pub(super) fn mix(&self, k: P, to: P, part: f64) -> P {
        self.foot(add(k, add(to, k, -1.0), part))
    }

    pub(super) fn meets(&self, other: &Self) -> Vec<P> {
        match (self, other) {
            (Self::Line { at, way }, Self::Line { at: b, way: v }) => {
                let turn = cross(*way, *v);
                if turn.abs() < 1e-9 {
                    return Vec::new();
                }
                vec![add(*at, *way, cross(add(*b, *at, -1.0), *v) / turn)]
            }
            (Self::Line { at, way }, Self::Arc { center, r })
            | (Self::Arc { center, r }, Self::Line { at, way }) => {
                let foot = add(*at, *way, dot(add(*center, *at, -1.0), *way));
                let off = add(foot, *center, -1.0);
                let wide = r.mul_add(*r, -dot(off, off));
                if wide <= 0.0 {
                    return Vec::new();
                }
                let half = wide.sqrt();
                vec![add(foot, *way, half), add(foot, *way, -half)]
            }
            (Self::Arc { center, r }, Self::Arc { center: b, r: s }) => {
                let way = add(*b, *center, -1.0);
                let far = way.0.hypot(way.1);
                if far < 1e-9 {
                    return Vec::new();
                }
                let along = far.mul_add(far, r.mul_add(*r, -(s * s))) / (2.0 * far);
                let wide = r.mul_add(*r, -(along * along));
                if wide <= 0.0 {
                    return Vec::new();
                }
                let way = unit(way);
                let middle = add(*center, way, along);
                let half = wide.sqrt();
                vec![add(middle, left(way), half), add(middle, left(way), -half)]
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Wedge {
    pub(super) k: P,
    pub(super) a: Elem,
    pub(super) b: Elem,
    pub(super) toward: (P, P),
    pub(super) into: P,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Feet {
    pub(super) a: P,
    pub(super) b: P,
    pub(super) bulge: f64,
}

fn near(k: P, spots: Vec<P>) -> Option<P> {
    let far = |p: &P| (p.0 - k.0).hypot(p.1 - k.1);
    spots.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)))
}

impl Wedge {
    pub(super) fn angle(&self) -> f64 {
        let (a, b) = self.toward;
        cross(a, b).abs().atan2(dot(a, b))
    }

    pub(super) fn round(&self, r: f64) -> Option<Feet> {
        let one = self.a.grown(self.k, self.into, r)?;
        let two = self.b.grown(self.k, self.into, r)?;
        let ahead = |foot: P, way: P| dot(add(foot, self.k, -1.0), way) > 0.0;
        let mut spots = one.meets(&two);
        spots.retain(|c| {
            ahead(self.a.foot(*c), self.toward.0) && ahead(self.b.foot(*c), self.toward.1)
        });
        let center = near(self.k, spots)?;
        let (a, b) = (self.a.foot(center), self.b.foot(center));
        Some(Feet {
            a,
            b,
            bulge: bulge(a, b, center),
        })
    }

    pub(super) fn bevel(&self, along: f64, deep: f64) -> Feet {
        Feet {
            a: self.a.walk(self.k, self.toward.0, along),
            b: self.b.walk(self.k, self.toward.1, deep),
            bulge: 0.0,
        }
    }

    pub(super) fn region(&self, feet: &Feet, over: f64) -> Option<Vec<(P, f64)>> {
        if over <= 0.0 {
            return Some(vec![
                (self.k, self.a.bulge(self.k, feet.a)),
                (feet.a, feet.bulge),
                (feet.b, self.b.bulge(feet.b, self.k)),
            ]);
        }
        let one = self.a.grown(self.k, self.into, -over)?;
        let two = self.b.grown(self.k, self.into, -over)?;
        let k = near(self.k, one.meets(&two))?;
        let a = add(feet.a, self.a.inner(feet.a, self.into), -over);
        let b = add(feet.b, self.b.inner(feet.b, self.into), -over);
        Some(vec![
            (a, 0.0),
            (feet.a, feet.bulge),
            (feet.b, 0.0),
            (b, two.bulge(b, k)),
            (k, one.bulge(k, a)),
        ])
    }
}

pub(super) fn sorted(one: P, two: P) -> [(P, usize); 4] {
    let back = |p: P| (-p.0, -p.1);
    let mut rays = [(one, 0), (two, 1), (back(one), 0), (back(two), 1)];
    rays.sort_by(|a, b| turn(a.0).total_cmp(&turn(b.0)));
    rays
}

pub(super) fn turn(p: P) -> f64 {
    p.1.atan2(p.0).rem_euclid(TAU)
}
