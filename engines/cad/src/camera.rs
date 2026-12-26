use arc_solid::V3;

use crate::flat::P2;

pub const VIEWS: [&str; 15] = [
    "front",
    "back",
    "top",
    "left",
    "right",
    "bottom",
    "section",
    "section_top",
    "section_front",
    "half",
    "iso",
    "iso_se",
    "iso_ne",
    "iso_nw",
    "iso_sw",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub right: V3,
    pub up: V3,
    pub toward: V3,
}

fn finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

impl Camera {
    const fn new(right: V3, up: V3, toward: V3) -> Self {
        Self { right, up, toward }
    }

    #[must_use]
    pub fn looking_from(dir: V3, up: V3) -> Option<Self> {
        if !finite(dir) {
            return None;
        }
        let len = dir.size();
        if !len.is_finite() || len < 1e-12 {
            return None;
        }
        let toward = dir * (1.0 / len);
        let fallback = if toward.z > 0.9 {
            V3::Y
        } else if toward.z < -0.9 {
            -V3::Y
        } else {
            V3::Z
        };
        let side = if finite(up) && up.size() >= 1e-12 {
            let candidate = up.cross(toward);
            if candidate.size() >= 1e-6 {
                candidate
            } else {
                fallback.cross(toward)
            }
        } else {
            fallback.cross(toward)
        };
        let right = side.unit();
        let ortho_up = toward.cross(right).unit();
        Some(Self::new(right, ortho_up, toward))
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let minus = |v: V3| V3::new(-v.x, -v.y, -v.z);
        match name {
            "front" | "section" | "section_front" | "half" => {
                Some(Self::new(V3::X, V3::Z, minus(V3::Y)))
            }
            "back" => Some(Self::new(minus(V3::X), V3::Z, V3::Y)),
            "top" | "section_top" => Some(Self::new(V3::X, V3::Y, V3::Z)),
            "bottom" => Some(Self::new(V3::X, minus(V3::Y), minus(V3::Z))),
            "left" => Some(Self::new(minus(V3::Y), V3::Z, minus(V3::X))),
            "right" => Some(Self::new(V3::Y, V3::Z, V3::X)),
            "iso" | "iso_sw" => Self::looking_from(V3::new(-1.0, -1.0, 1.0), V3::Z),
            "iso_se" => Self::looking_from(V3::new(1.0, -1.0, 1.0), V3::Z),
            "iso_ne" => Self::looking_from(V3::new(1.0, 1.0, 1.0), V3::Z),
            "iso_nw" => Self::looking_from(V3::new(-1.0, 1.0, 1.0), V3::Z),
            _ => None,
        }
    }

    #[must_use]
    pub fn flat(&self, p: V3) -> P2 {
        P2::new(self.right.dot(p), self.up.dot(p))
    }
}

#[cfg(test)]
#[path = "camera.test.rs"]
mod tests;
