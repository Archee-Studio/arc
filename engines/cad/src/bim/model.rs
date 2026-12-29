use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use arc_kernel::geom::{Aabb3, BrepArena, SolidId, TopoId, Transform3, Vec3};

use crate::bim::error::BimError;
use crate::bim::guid::{derive_element_topo, derive_ifc_guid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementKind {
    Column,
    Beam,
    Brace,
    Slab,
    Footing,
    Pipe,
}

impl ElementKind {
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Column => "column",
            Self::Beam => "beam",
            Self::Brace => "brace",
            Self::Slab => "slab",
            Self::Footing => "footing",
            Self::Pipe => "pipe",
        }
    }

    #[must_use]
    pub const fn ifc_entity(self) -> &'static str {
        match self {
            Self::Column => "IFCCOLUMN",
            Self::Beam => "IFCBEAM",
            Self::Brace => "IFCMEMBER",
            Self::Slab => "IFCSLAB",
            Self::Footing => "IFCFOOTING",
            Self::Pipe => "IFCPIPESEGMENT",
        }
    }

    #[must_use]
    pub const fn default_slenderness_limit(self) -> f64 {
        match self {
            Self::Column => 120.0,
            Self::Brace => 150.0,
            Self::Beam => 180.0,
            Self::Slab | Self::Footing | Self::Pipe => 200.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MaterialGrade {
    S355,
    Q345,
    CT38,
    C3037,
    C4050,
}

impl MaterialGrade {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::S355 => "S355",
            Self::Q345 => "Q345",
            Self::CT38 => "CT38",
            Self::C3037 => "C30/37",
            Self::C4050 => "C40/50",
        }
    }

    #[must_use]
    pub const fn is_steel(self) -> bool {
        matches!(self, Self::S355 | Self::Q345 | Self::CT38)
    }

    const fn spec(self) -> &'static arc_std::norms::materials::MaterialSpec {
        match self {
            Self::S355 => &arc_std::norms::materials::S355,
            Self::Q345 => &arc_std::norms::materials::Q345,
            Self::CT38 => &arc_std::norms::materials::CT38,
            Self::C3037 => &arc_std::norms::materials::C30_37,
            Self::C4050 => &arc_std::norms::materials::C40_50,
        }
    }

    #[must_use]
    pub const fn density_kg_m3(self) -> f64 {
        self.spec().density_kg_m3
    }

    #[must_use]
    pub const fn yield_mpa(self) -> f64 {
        self.spec().yield_mpa
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrossSection {
    HSection {
        depth_m: f64,
        width_m: f64,
        web_t_m: f64,
        flange_t_m: f64,
    },
    CircularHollow {
        outer_d_m: f64,
        wall_t_m: f64,
    },
    RectSolid {
        width_m: f64,
        depth_m: f64,
    },
}

fn require_pos(field: &'static str, value: f64) -> Result<f64, BimError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(BimError::InvalidDimension { field, value });
    }
    Ok(value)
}

impl CrossSection {
    pub fn validate(self) -> Result<(), BimError> {
        match self {
            Self::HSection { depth_m, width_m, web_t_m, flange_t_m } => {
                let d = require_pos("depth_m", depth_m)?;
                let w = require_pos("width_m", width_m)?;
                let tw = require_pos("web_t_m", web_t_m)?;
                let tf = require_pos("flange_t_m", flange_t_m)?;
                if 2.0 * tf >= d {
                    return Err(BimError::InvalidDimension { field: "flange_t_m", value: tf });
                }
                if tw >= w {
                    return Err(BimError::InvalidDimension { field: "web_t_m", value: tw });
                }
                Ok(())
            }
            Self::CircularHollow { outer_d_m, wall_t_m } => {
                let d = require_pos("outer_d_m", outer_d_m)?;
                let t = require_pos("wall_t_m", wall_t_m)?;
                if 2.0 * t >= d {
                    return Err(BimError::InvalidDimension { field: "wall_t_m", value: t });
                }
                Ok(())
            }
            Self::RectSolid { width_m, depth_m } => {
                let _w = require_pos("width_m", width_m)?;
                let _d = require_pos("depth_m", depth_m)?;
                Ok(())
            }
        }
    }

    pub fn area_m2(self) -> Result<f64, BimError> {
        self.validate()?;
        let area = match self {
            Self::HSection { depth_m, width_m, web_t_m, flange_t_m } => {
                2.0 * width_m * flange_t_m + (depth_m - 2.0 * flange_t_m) * web_t_m
            }
            Self::CircularHollow { outer_d_m, wall_t_m } => {
                let inner_d = outer_d_m - 2.0 * wall_t_m;
                0.25 * PI * (outer_d_m * outer_d_m - inner_d * inner_d)
            }
            Self::RectSolid { width_m, depth_m } => width_m * depth_m,
        };
        Ok(area)
    }

    pub fn min_inertia_m4(self) -> Result<f64, BimError> {
        self.validate()?;
        let inertia = match self {
            Self::HSection { depth_m, width_m, web_t_m, flange_t_m } => {
                let web_h = depth_m - 2.0 * flange_t_m;
                let i_y = (width_m * depth_m.powi(3) - (width_m - web_t_m) * web_h.powi(3)) / 12.0;
                let i_z = (2.0 * flange_t_m * width_m.powi(3) + web_h * web_t_m.powi(3)) / 12.0;
                i_y.min(i_z)
            }
            Self::CircularHollow { outer_d_m, wall_t_m } => {
                let inner_d = outer_d_m - 2.0 * wall_t_m;
                PI * (outer_d_m.powi(4) - inner_d.powi(4)) / 64.0
            }
            Self::RectSolid { width_m, depth_m } => {
                let lo = width_m.min(depth_m);
                let hi = width_m.max(depth_m);
                hi * lo.powi(3) / 12.0
            }
        };
        Ok(inertia)
    }

    pub fn radius_of_gyration_m(self) -> Result<f64, BimError> {
        let area = self.area_m2()?;
        let i_min = self.min_inertia_m4()?;
        Ok((i_min / area).sqrt())
    }

    pub fn perimeter_m(self) -> Result<f64, BimError> {
        self.validate()?;
        let p = match self {
            Self::HSection { depth_m, width_m, web_t_m, .. } => {
                4.0 * width_m + 2.0 * depth_m - 2.0 * web_t_m
            }
            Self::CircularHollow { outer_d_m, .. } => PI * outer_d_m,
            Self::RectSolid { width_m, depth_m } => 2.0 * (width_m + depth_m),
        };
        Ok(p)
    }

    #[must_use]
    pub const fn envelope_dims(self) -> (f64, f64) {
        match self {
            Self::HSection { depth_m, width_m, .. } => (width_m, depth_m),
            Self::CircularHollow { outer_d_m, .. } => (outer_d_m, outer_d_m),
            Self::RectSolid { width_m, depth_m } => (width_m, depth_m),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    pub guid: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Building {
    pub name: String,
    pub guid: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Storey {
    pub id: u64,
    pub name: String,
    pub guid: String,
    pub elevation_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ElementSpec {
    pub id: u64,
    pub storey_id: u64,
    pub name: String,
    pub kind: ElementKind,
    pub material: MaterialGrade,
    pub section: CrossSection,
    pub start: Vec3,
    pub end: Vec3,
    pub k_eff: f64,
    pub axial_force_n: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructuralElement {
    pub id: u64,
    pub storey_id: u64,
    pub name: String,
    pub guid: String,
    pub topo_id: TopoId,
    pub kind: ElementKind,
    pub material: MaterialGrade,
    pub section: CrossSection,
    pub start: Vec3,
    pub end: Vec3,
    pub axis_z: Vec3,
    pub ref_x: Vec3,
    pub length_m: f64,
    pub k_eff: f64,
    pub axial_force_n: f64,
    pub solid_id: SolidId,
    pub aabb: Aabb3,
}

#[derive(Debug, Clone)]
pub struct BuildingModel {
    pub project_name: String,
    pub project_guid: String,
    pub site: Site,
    pub building: Building,
    pub storeys: Vec<Storey>,
    pub elements: Vec<StructuralElement>,
    pub arena: BrepArena,
    pub connections: BTreeSet<(u64, u64)>,
    storey_index: BTreeMap<u64, usize>,
    element_index: BTreeMap<u64, usize>,
}

fn basis_rows(u_x: Vec3, u_y: Vec3, u_z: Vec3) -> [Vec3; 3] {
    [
        Vec3::new(u_x.x, u_y.x, u_z.x),
        Vec3::new(u_x.y, u_y.y, u_z.y),
        Vec3::new(u_x.z, u_y.z, u_z.z),
    ]
}

fn normalize_pair(a: u64, b: u64) -> (u64, u64) {
    if a <= b { (a, b) } else { (b, a) }
}

impl BuildingModel {
    pub fn new(project_name: &str, site_name: &str, building_name: &str) -> Result<Self, BimError> {
        let project_guid = derive_ifc_guid("project", project_name, project_name)?;
        let site_guid = derive_ifc_guid("site", project_name, site_name)?;
        let building_guid = derive_ifc_guid("building", project_name, building_name)?;
        Ok(Self {
            project_name: project_name.to_owned(),
            project_guid,
            site: Site { name: site_name.to_owned(), guid: site_guid },
            building: Building { name: building_name.to_owned(), guid: building_guid },
            storeys: Vec::new(),
            elements: Vec::new(),
            arena: BrepArena::new(),
            connections: BTreeSet::new(),
            storey_index: BTreeMap::new(),
            element_index: BTreeMap::new(),
        })
    }

    pub fn add_storey(&mut self, id: u64, name: &str, elevation_m: f64) -> Result<(), BimError> {
        if !elevation_m.is_finite() {
            return Err(BimError::InvalidDimension { field: "elevation_m", value: elevation_m });
        }
        if self.storey_index.contains_key(&id) {
            return Err(BimError::DuplicateStoreyId { id });
        }
        let guid = derive_ifc_guid("storey", &self.project_name, &format!("{id}:{name}"))?;
        let idx = self.storeys.len();
        self.storeys.push(Storey { id, name: name.to_owned(), guid, elevation_m });
        let _prev = self.storey_index.insert(id, idx);
        Ok(())
    }

    pub fn add_element(&mut self, spec: ElementSpec) -> Result<usize, BimError> {
        if !self.storey_index.contains_key(&spec.storey_id) {
            return Err(BimError::UnknownStoreyId { id: spec.storey_id });
        }
        if self.element_index.contains_key(&spec.id) {
            return Err(BimError::DuplicateElementId { id: spec.id });
        }
        spec.section.validate()?;
        if !spec.k_eff.is_finite() || spec.k_eff <= 0.0 {
            return Err(BimError::InvalidDimension { field: "k_eff", value: spec.k_eff });
        }
        if !spec.axial_force_n.is_finite() {
            return Err(BimError::InvalidDimension {
                field: "axial_force_n",
                value: spec.axial_force_n,
            });
        }
        let delta = spec.end - spec.start;
        let length_m = delta.norm();
        if !length_m.is_finite() || length_m <= 1e-9 {
            return Err(BimError::InvalidDimension { field: "length_m", value: length_m });
        }
        let axis_z = delta.try_normalize()?;
        let (ref_x, axis_y) = if axis_z.z.abs() > 0.99 {
            let ay = axis_z.cross(Vec3::UNIT_X).try_normalize()?;
            let rx = ay.cross(axis_z).try_normalize()?;
            (rx, ay)
        } else {
            Vec3::orthonormal_basis(axis_z)?
        };
        let rot = basis_rows(ref_x, axis_y, axis_z);
        let op_id = format!("{}:{}:{}", self.project_name, spec.id, spec.name);
        let solid_id = match spec.section {
            CrossSection::CircularHollow { outer_d_m, .. } => {
                let pose = Transform3::try_new(rot, spec.start)?;
                self.arena.make_cylinder(&op_id, 0.5 * outer_d_m, length_m, pose)?
            }
            CrossSection::HSection { .. } | CrossSection::RectSolid { .. } => {
                let (w, d) = spec.section.envelope_dims();
                let center = (spec.start + spec.end).scale(0.5);
                let pose = Transform3::try_new(rot, center)?;
                self.arena.make_box(&op_id, Vec3::new(w, d, length_m), pose)?
            }
        };
        let aabb = self.arena.solid(solid_id)?.aabb;
        let guid = derive_ifc_guid(
            spec.kind.tag(),
            &self.project_name,
            &format!("{}:{}", spec.id, spec.name),
        )?;
        let topo_id = derive_element_topo(&self.project_name, spec.kind.tag(), &format!("{}:{}", spec.id, spec.name))?;
        let idx = self.elements.len();
        self.elements.push(StructuralElement {
            id: spec.id,
            storey_id: spec.storey_id,
            name: spec.name,
            guid,
            topo_id,
            kind: spec.kind,
            material: spec.material,
            section: spec.section,
            start: spec.start,
            end: spec.end,
            axis_z,
            ref_x,
            length_m,
            k_eff: spec.k_eff,
            axial_force_n: spec.axial_force_n,
            solid_id,
            aabb,
        });
        let _prev = self.element_index.insert(spec.id, idx);
        Ok(idx)
    }

    pub fn connect(&mut self, id_a: u64, id_b: u64) -> Result<(), BimError> {
        if !self.element_index.contains_key(&id_a) {
            return Err(BimError::UnknownElementId { id: id_a });
        }
        if !self.element_index.contains_key(&id_b) {
            return Err(BimError::UnknownElementId { id: id_b });
        }
        if id_a != id_b {
            let _inserted = self.connections.insert(normalize_pair(id_a, id_b));
        }
        Ok(())
    }

    #[must_use]
    pub fn are_connected(&self, id_a: u64, id_b: u64) -> bool {
        self.connections.contains(&normalize_pair(id_a, id_b))
    }

    pub fn element_by_id(&self, id: u64) -> Result<&StructuralElement, BimError> {
        let idx = self
            .element_index
            .get(&id)
            .copied()
            .ok_or(BimError::UnknownElementId { id })?;
        self.elements.get(idx).ok_or(BimError::UnknownElementId { id })
    }
}
