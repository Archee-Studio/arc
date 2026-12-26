use super::error::SolverError;
use crate::parts::Dof;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Planar,
    Spatial,
}

impl Space {
    #[must_use]
    pub fn dofs_per_node(self) -> usize {
        match self {
            Self::Planar => 3,
            Self::Spatial => 6,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Planar => "planar",
            Self::Spatial => "spatial",
        }
    }

    #[must_use]
    pub fn dof_index(self, dof: Dof) -> Option<usize> {
        match self {
            Self::Planar => match dof {
                Dof::Ux => Some(0),
                Dof::Uy => Some(1),
                Dof::Rz => Some(2),
                Dof::Uz | Dof::Rx | Dof::Ry => None,
            },
            Self::Spatial => Some(dof.index()),
        }
    }

    #[must_use]
    pub fn dof_at(self, index: usize) -> Option<Dof> {
        match self {
            Self::Planar => [Dof::Ux, Dof::Uy, Dof::Rz].get(index).copied(),
            Self::Spatial => Dof::from_index(index),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeId(usize);

impl NodeId {
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self(index)
    }

    #[must_use]
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ElementId(usize);

impl ElementId {
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self(index)
    }

    #[must_use]
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub position: [f64; 3],
}

impl Node {
    #[must_use]
    pub fn new(position: [f64; 3]) -> Self {
        Self { position }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub young: f64,
    pub shear: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub area: f64,
    pub iy: f64,
    pub iz: f64,
    pub torsion: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    Truss,
    Beam,
    Frame,
}

impl ElementKind {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Truss => "truss",
            Self::Beam => "beam",
            Self::Frame => "frame",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Element {
    pub nodes: (NodeId, NodeId),
    pub kind: ElementKind,
    pub material: Material,
    pub section: Section,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Support {
    pub node: NodeId,
    pub restraints: [bool; 6],
}

impl Support {
    #[must_use]
    pub fn fixed(node: NodeId) -> Self {
        Self {
            node,
            restraints: [true; 6],
        }
    }

    #[must_use]
    pub fn restrain(node: NodeId, dofs: &[Dof]) -> Self {
        let mut restraints = [false; 6];
        for dof in dofs {
            if let Some(slot) = restraints.get_mut(dof.index()) {
                *slot = true;
            }
        }
        Self { node, restraints }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodalLoad {
    pub node: NodeId,
    pub force: [f64; 6],
}

impl NodalLoad {
    #[must_use]
    pub fn component(node: NodeId, dof: Dof, value: f64) -> Self {
        let mut force = [0.0; 6];
        if let Some(slot) = force.get_mut(dof.index()) {
            *slot = value;
        }
        Self { node, force }
    }

    #[must_use]
    pub fn vector(node: NodeId, force: [f64; 6]) -> Self {
        Self { node, force }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub space: Space,
    pub nodes: Vec<Node>,
    pub elements: Vec<Element>,
    pub supports: Vec<Support>,
    pub loads: Vec<NodalLoad>,
}

impl Model {
    #[must_use]
    pub fn new(space: Space) -> Self {
        Self {
            space,
            nodes: Vec::new(),
            elements: Vec::new(),
            supports: Vec::new(),
            loads: Vec::new(),
        }
    }

    pub fn position(&self, node: NodeId) -> Result<[f64; 3], SolverError> {
        self.nodes
            .get(node.index())
            .map(|entry| entry.position)
            .ok_or(SolverError::UnknownNodeReference { node: node.index() })
    }

    pub fn validate(&self) -> Result<(), SolverError> {
        if self.nodes.is_empty() {
            return Err(SolverError::NoNodes);
        }
        if self.elements.is_empty() {
            return Err(SolverError::NoElements);
        }
        for (index, element) in self.elements.iter().enumerate() {
            self.validate_element(index, element)?;
        }
        for support in &self.supports {
            if support.node.index() >= self.nodes.len() {
                return Err(SolverError::UnknownNodeReference {
                    node: support.node.index(),
                });
            }
        }
        for load in &self.loads {
            if load.node.index() >= self.nodes.len() {
                return Err(SolverError::UnknownNodeReference {
                    node: load.node.index(),
                });
            }
            for (component, value) in load.force.iter().enumerate() {
                if !value.is_finite() {
                    return Err(SolverError::NonFiniteLoad {
                        node: load.node.index(),
                    });
                }
                if value.abs() <= 0.0 {
                    continue;
                }
                let outside = Dof::from_index(component)
                    .is_none_or(|dof| self.space.dof_index(dof).is_none());
                if outside {
                    return Err(SolverError::DofOutsideSpace {
                        node: load.node.index(),
                    });
                }
            }
        }
        Ok(())
    }

    fn validate_element(&self, index: usize, element: &Element) -> Result<(), SolverError> {
        for node in [element.nodes.0, element.nodes.1] {
            if node.index() >= self.nodes.len() {
                return Err(SolverError::UnknownNode {
                    element: index,
                    node: node.index(),
                });
            }
        }
        let length = self.length(element)?;
        if element.nodes.0 == element.nodes.1 || !length.is_finite() || length <= 0.0 {
            return Err(SolverError::DegenerateElement { element: index });
        }
        match (element.kind, self.space) {
            (ElementKind::Beam, Space::Spatial) | (ElementKind::Frame, Space::Planar) => {
                return Err(SolverError::ElementKindNotSupported {
                    element: index,
                    kind: element.kind.name(),
                    space: self.space.name(),
                });
            }
            _ => {}
        }
        let section = element.section;
        let section_ok = section.area.is_finite()
            && section.area > 0.0
            && match element.kind {
                ElementKind::Truss => true,
                ElementKind::Beam => section.iz.is_finite() && section.iz > 0.0,
                ElementKind::Frame => {
                    section.iy.is_finite()
                        && section.iy > 0.0
                        && section.iz.is_finite()
                        && section.iz > 0.0
                        && section.torsion.is_finite()
                        && section.torsion > 0.0
                }
            };
        if !section_ok {
            return Err(SolverError::InvalidSection { element: index });
        }
        let material = element.material;
        let material_ok = material.young.is_finite()
            && material.young > 0.0
            && (element.kind != ElementKind::Frame
                || (material.shear.is_finite() && material.shear > 0.0));
        if !material_ok {
            return Err(SolverError::InvalidMaterial { element: index });
        }
        Ok(())
    }

    fn length(&self, element: &Element) -> Result<f64, SolverError> {
        let start = self.position(element.nodes.0)?;
        let end = self.position(element.nodes.1)?;
        let [x1, y1, z1] = start;
        let [x2, y2, z2] = end;
        let dx = x2 - x1;
        let dy = y2 - y1;
        let dz = z2 - z1;
        Ok((dx * dx + dy * dy + dz * dz).sqrt())
    }
}
