use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::P2;

pub(crate) const VIEWS: [&str; 16] = [
    "front",
    "back",
    "top",
    "left",
    "right",
    "bottom",
    "section",
    "section_top",
    "section_front",
    "section_left",
    "section_right",
    "half",
    "half_left",
    "half_right",
    "half_top",
    "iso",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    pub(crate) right: V3,
    pub(crate) up: V3,
    pub(crate) toward: V3,
}

impl Camera {
    #[must_use]
    pub(crate) fn along(&self, p: V3) -> f64 {
        let way = self.toward;
        p.dot(V3::new(way.x.abs(), way.y.abs(), way.z.abs()))
    }

    const fn new(right: V3, up: V3, toward: V3) -> Self {
        Self { right, up, toward }
    }

    #[must_use]
    pub(crate) fn named(name: &str) -> Option<Self> {
        let minus = |v: V3| V3::new(-v.x, -v.y, -v.z);
        Some(match name {
            "front" | "section" | "section_front" | "half" => Self::new(V3::X, V3::Z, minus(V3::Y)),
            "back" => Self::new(minus(V3::X), V3::Z, V3::Y),
            "top" | "section_top" | "half_top" => Self::new(V3::X, V3::Y, V3::Z),
            "bottom" => Self::new(V3::X, minus(V3::Y), minus(V3::Z)),
            "left" | "section_left" | "half_left" => Self::new(minus(V3::Y), V3::Z, minus(V3::X)),
            "right" | "section_right" | "half_right" => Self::new(V3::Y, V3::Z, V3::X),
            "iso" => {
                let toward = V3::new(-1.0, -1.0, 1.0).unit();
                let right = V3::new(1.0, -1.0, 0.0).unit();
                Self::new(right, toward.cross(right), toward)
            }
            _ => return None,
        })
    }

    #[must_use]
    pub(crate) fn turned(&self) -> Self {
        Self::new(-self.right, self.up, -self.toward)
    }

    #[must_use]
    pub(crate) fn rolled(&self, quarters: i32) -> Self {
        let mut out = *self;
        let steps = quarters.rem_euclid(4);
        for _ in 0..steps {
            out = Self::new(-out.up, out.right, out.toward);
        }
        out
    }

    #[must_use]
    pub(crate) fn flat(&self, p: V3) -> P2 {
        P2::new(self.right.dot(p), self.up.dot(p))
    }
}
