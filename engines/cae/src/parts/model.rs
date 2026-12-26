use std::collections::BTreeSet;
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::case::{LoadCase, Support, check_loads, check_supports};
use super::{Id, PartError, finite, positive};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub nodes: Vec<Node>,
    pub materials: Vec<Material>,
    pub sections: Vec<Section>,
    pub members: Vec<Member>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<Vec<Support>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_cases: Option<Vec<LoadCase>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: Id,
    pub x_m: f64,
    pub y_m: f64,
    pub z_m: f64,
}

impl Node {
    #[must_use]
    pub fn at(&self) -> [f64; 3] {
        [self.x_m, self.y_m, self.z_m]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub id: Id,
    #[serde(rename = "E_Pa")]
    pub e_pa: f64,
    pub nu: f64,
    #[serde(rename = "yield_Pa", default, skip_serializing_if = "Option::is_none")]
    pub yield_pa: Option<f64>,
    #[serde(
        rename = "density_kg_m3",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub density_kg_m3: Option<f64>,
}

impl Material {
    #[must_use]
    pub fn shear_pa(&self) -> f64 {
        self.e_pa / (2.0 * (1.0 + self.nu))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum Profile {
    Rect {
        height_m: f64,
        width_m: f64,
    },
    Box {
        height_m: f64,
        width_m: f64,
        t_m: f64,
    },
    Pipe {
        d_m: f64,
        t_m: f64,
    },
    Circle {
        d_m: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionProperties {
    pub area_m2: f64,
    pub iy_m4: f64,
    pub iz_m4: f64,
    pub j_m4: f64,
    pub shear_area_m2: f64,
    pub shear_area_y_m2: f64,
    pub shear_area_z_m2: f64,
    pub cy_m: f64,
    pub cz_m: f64,
    pub twist_m3: Option<f64>,
    pub axisymmetric: bool,
}

impl Profile {
    pub fn properties(&self) -> Result<SectionProperties, PartError> {
        match self {
            Self::Rect { height_m, width_m } => {
                let h = positive(*height_m, "frame", "sections.profile.height_m")?;
                let w = positive(*width_m, "frame", "sections.profile.width_m")?;
                let (long, short) = if h >= w { (h, w) } else { (w, h) };
                let shear = RECT_SHEAR * h * w;
                Ok(SectionProperties {
                    area_m2: h * w,
                    iy_m4: h * w.powi(3) / 12.0,
                    iz_m4: w * h.powi(3) / 12.0,
                    j_m4: rect_torsion(long, short),
                    shear_area_m2: shear,
                    shear_area_y_m2: shear,
                    shear_area_z_m2: shear,
                    cy_m: h / 2.0,
                    cz_m: w / 2.0,
                    twist_m3: Some(rect_twist(long, short)),
                    axisymmetric: false,
                })
            }
            Self::Box {
                height_m,
                width_m,
                t_m,
            } => {
                let h = positive(*height_m, "frame", "sections.profile.height_m")?;
                let w = positive(*width_m, "frame", "sections.profile.width_m")?;
                let t = positive(*t_m, "frame", "sections.profile.t_m")?;
                let (hi, wi) = (h - 2.0 * t, w - 2.0 * t);
                if hi <= 0.0 || wi <= 0.0 {
                    return Err(PartError::Invalid {
                        part: "frame",
                        field: "sections.profile.t_m",
                        reason: format!("a wall {t} leaves no material in {h} x {w}"),
                    });
                }
                let mean = [(h - t), (w - t)];
                let [along_h, along_w] = mean;
                let enclosed = along_h * along_w;
                let path: f64 = mean.iter().sum();
                let j = 2.0 * t * enclosed.powi(2) / path;
                let stress = 1.0 / (2.0 * enclosed * t) + t / j;
                let thin = t <= THIN_WALL * along_h.min(along_w);
                let shear_y = 2.0 * t * h;
                let shear_z = 2.0 * t * w;
                Ok(SectionProperties {
                    area_m2: h * w - hi * wi,
                    iy_m4: (h * w.powi(3) - hi * wi.powi(3)) / 12.0,
                    iz_m4: (w * h.powi(3) - wi * hi.powi(3)) / 12.0,
                    j_m4: j,
                    shear_area_m2: shear_y.min(shear_z),
                    shear_area_y_m2: shear_y,
                    shear_area_z_m2: shear_z,
                    cy_m: h / 2.0,
                    cz_m: w / 2.0,
                    twist_m3: thin.then_some(1.0 / stress),
                    axisymmetric: false,
                })
            }
            Self::Pipe { d_m, t_m } => {
                let d = positive(*d_m, "frame", "sections.profile.d_m")?;
                let t = positive(*t_m, "frame", "sections.profile.t_m")?;
                let di = d - 2.0 * t;
                if di <= 0.0 {
                    return Err(PartError::Invalid {
                        part: "frame",
                        field: "sections.profile.t_m",
                        reason: format!("a wall {t} leaves no bore in a {d} pipe"),
                    });
                }
                let inertia = PI / 64.0 * (d.powi(4) - di.powi(4));
                let area = PI / 4.0 * (d * d - di * di);
                let shear = TUBE_SHEAR * area;
                Ok(SectionProperties {
                    area_m2: area,
                    iy_m4: inertia,
                    iz_m4: inertia,
                    j_m4: 2.0 * inertia,
                    shear_area_m2: shear,
                    shear_area_y_m2: shear,
                    shear_area_z_m2: shear,
                    cy_m: d / 2.0,
                    cz_m: d / 2.0,
                    twist_m3: Some(4.0 * inertia / d),
                    axisymmetric: true,
                })
            }
            Self::Circle { d_m } => {
                let d = positive(*d_m, "frame", "sections.profile.d_m")?;
                let inertia = PI / 64.0 * d.powi(4);
                let area = PI / 4.0 * d * d;
                let shear = CIRCLE_SHEAR * area;
                Ok(SectionProperties {
                    area_m2: area,
                    iy_m4: inertia,
                    iz_m4: inertia,
                    j_m4: 2.0 * inertia,
                    shear_area_m2: shear,
                    shear_area_y_m2: shear,
                    shear_area_z_m2: shear,
                    cy_m: d / 2.0,
                    cz_m: d / 2.0,
                    twist_m3: Some(4.0 * inertia / d),
                    axisymmetric: true,
                })
            }
        }
    }
}

const RECT_SHEAR: f64 = 5.0 / 6.0;

const TUBE_SHEAR: f64 = 0.5;

const CIRCLE_SHEAR: f64 = 0.9;

const THIN_WALL: f64 = 0.2;

fn rect_twist(a: f64, b: f64) -> f64 {
    let ratio = b / a;
    let rise = ratio
        .mul_add(0.91, -1.8023)
        .mul_add(ratio, 0.8865)
        .mul_add(ratio, 0.6095)
        .mul_add(ratio, 1.0);
    a * b * b / (3.0 * rise)
}

fn rect_torsion(a: f64, b: f64) -> f64 {
    let ratio = b / a;
    a * b.powi(3) * (1.0 / 3.0 - 0.21 * ratio * (1.0 - ratio.powi(4) / 12.0))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: Id,
    pub profile: Profile,
}

impl Section {
    pub fn properties(&self) -> Result<SectionProperties, PartError> {
        self.profile.properties()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    #[default]
    Frame,
    Truss,
}

impl ElementKind {
    #[must_use]
    pub const fn is_frame(&self) -> bool {
        matches!(self, Self::Frame)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeamTheory {
    #[default]
    EulerBernoulli,
    Timoshenko,
}

impl BeamTheory {
    #[must_use]
    pub const fn is_euler_bernoulli(&self) -> bool {
        matches!(self, Self::EulerBernoulli)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub id: Id,
    pub n1: Id,
    pub n2: Id,
    pub section: Id,
    pub material: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "ElementKind::is_frame")]
    pub kind: ElementKind,
    #[serde(default, skip_serializing_if = "BeamTheory::is_euler_bernoulli")]
    pub theory: BeamTheory,
}

impl Frame {
    pub fn validate(&self) -> Result<(), PartError> {
        if self.nodes.len() < 2 {
            return Err(invalid(
                "frame",
                "nodes",
                "a frame needs at least two nodes",
            ));
        }
        if self.materials.is_empty() || self.sections.is_empty() || self.members.is_empty() {
            return Err(invalid(
                "frame",
                "materials/sections/members",
                "a frame needs a material, a section and a member",
            ));
        }
        unique("frame", "nodes.id", self.nodes.iter().map(|n| &n.id))?;
        unique(
            "frame",
            "materials.id",
            self.materials.iter().map(|m| &m.id),
        )?;
        unique("frame", "sections.id", self.sections.iter().map(|s| &s.id))?;
        unique("frame", "members.id", self.members.iter().map(|m| &m.id))?;
        for node in &self.nodes {
            finite(node.x_m, "frame", "nodes.x_m")?;
            finite(node.y_m, "frame", "nodes.y_m")?;
            finite(node.z_m, "frame", "nodes.z_m")?;
        }
        for material in &self.materials {
            positive(material.e_pa, "frame", "materials.E_Pa")?;
            if !(material.nu > 0.0 && material.nu < 0.5) {
                return Err(invalid(
                    "frame",
                    "materials.nu",
                    "Poisson's ratio must lie in (0, 0.5)",
                ));
            }
            if let Some(yield_pa) = material.yield_pa {
                positive(yield_pa, "frame", "materials.yield_Pa")?;
            }
            if let Some(density) = material.density_kg_m3 {
                positive(density, "frame", "materials.density_kg_m3")?;
            }
        }
        for section in &self.sections {
            section.properties()?;
        }
        let nodes: BTreeSet<&Id> = self.nodes.iter().map(|n| &n.id).collect();
        let sections: BTreeSet<&Id> = self.sections.iter().map(|s| &s.id).collect();
        let materials: BTreeSet<&Id> = self.materials.iter().map(|m| &m.id).collect();
        let at: std::collections::BTreeMap<&Id, [f64; 3]> =
            self.nodes.iter().map(|n| (&n.id, n.at())).collect();
        for member in &self.members {
            if !nodes.contains(&member.n1) || !nodes.contains(&member.n2) {
                return Err(invalid(
                    "frame",
                    "members.n1/n2",
                    &format!("member {} names an unknown node", member.id),
                ));
            }
            if !sections.contains(&member.section) || !materials.contains(&member.material) {
                return Err(invalid(
                    "frame",
                    "members.section/material",
                    &format!("member {} names an unknown section or material", member.id),
                ));
            }
            let (Some(a), Some(b)) = (at.get(&member.n1), at.get(&member.n2)) else {
                return Err(invalid("frame", "members.n1/n2", "unknown node"));
            };
            let [ax, ay, az] = *a;
            let [bx, by, bz] = *b;
            let axis = [bx - ax, by - ay, bz - az];
            let length = axis.iter().map(|c| c * c).sum::<f64>().sqrt();
            if length <= 0.0 {
                return Err(invalid(
                    "frame",
                    "members.n1/n2",
                    &format!("member {} has zero length", member.id),
                ));
            }
            if let Some(normal) = member.normal {
                let [ax, ay, az] = axis;
                let [nx, ny, nz] = normal;
                let cross = [ay * nz - az * ny, az * nx - ax * nz, ax * ny - ay * nx];
                let magnitude = cross.iter().map(|c| c * c).sum::<f64>().sqrt();
                if magnitude <= 1e-12 * length {
                    return Err(invalid(
                        "frame",
                        "members.normal",
                        &format!("member {} normal is zero or parallel to it", member.id),
                    ));
                }
            }
        }
        if let Some(supports) = &self.supports {
            check_supports("frame", supports)?;
            for support in supports {
                if !nodes.contains(&support.node) {
                    return Err(invalid(
                        "frame",
                        "supports.node",
                        &format!("support names unknown node {}", support.node),
                    ));
                }
            }
        }
        if let Some(load_cases) = &self.load_cases {
            unique(
                "frame",
                "load_cases.id",
                load_cases.iter().map(|case| &case.id),
            )?;
            for case in load_cases {
                check_loads("frame", &case.loads)?;
                for load in &case.loads {
                    if !nodes.contains(&load.node) {
                        return Err(invalid(
                            "frame",
                            "load_cases.loads.node",
                            &format!("load case {} names unknown node {}", case.id, load.node),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn node(&self, id: &Id) -> Option<&Node> {
        self.nodes.iter().find(|node| &node.id == id)
    }

    #[must_use]
    pub fn section(&self, id: &Id) -> Option<&Section> {
        self.sections.iter().find(|section| &section.id == id)
    }

    #[must_use]
    pub fn material(&self, id: &Id) -> Option<&Material> {
        self.materials.iter().find(|material| &material.id == id)
    }
}

fn invalid(part: &'static str, field: &'static str, reason: &str) -> PartError {
    PartError::Invalid {
        part,
        field,
        reason: reason.to_owned(),
    }
}

fn unique<'a>(
    part: &'static str,
    field: &'static str,
    ids: impl Iterator<Item = &'a Id>,
) -> Result<(), PartError> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(invalid(part, field, &format!("duplicate id {id}")));
        }
    }
    Ok(())
}
