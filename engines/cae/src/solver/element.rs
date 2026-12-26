use super::error::SolverError;
use super::linalg::Matrix;
use super::model::{ElementKind, Material, Section, Space};

mod planar;
mod spatial;

#[derive(Debug, Clone)]
pub(crate) struct ElementMatrices {
    pub(crate) local: Matrix,
    pub(crate) transform: Matrix,
}

pub(crate) fn stiffness(
    space: Space,
    element: usize,
    kind: ElementKind,
    start: [f64; 3],
    end: [f64; 3],
    material: &Material,
    section: &Section,
) -> Result<ElementMatrices, SolverError> {
    match space {
        Space::Planar => planar::matrices(element, kind, start, end, material, section),
        Space::Spatial => spatial::matrices(element, kind, start, end, material, section),
    }
}

pub(crate) fn geometry(
    element: usize,
    start: [f64; 3],
    end: [f64; 3],
) -> Result<(f64, [f64; 3]), SolverError> {
    let [x1, y1, z1] = start;
    let [x2, y2, z2] = end;
    let delta = [x2 - x1, y2 - y1, z2 - z1];
    let [dx, dy, dz] = delta;
    let length = (dx * dx + dy * dy + dz * dz).sqrt();
    if length <= 0.0 {
        return Err(SolverError::DegenerateElement { element });
    }
    Ok((length, [dx / length, dy / length, dz / length]))
}
