use super::ElementMatrices;
use super::geometry;
use crate::solver::error::SolverError;
use crate::solver::linalg::Matrix;
use crate::solver::model::{ElementKind, Material, Section};

pub(crate) fn matrices(
    element: usize,
    kind: ElementKind,
    start: [f64; 3],
    end: [f64; 3],
    material: &Material,
    section: &Section,
) -> Result<ElementMatrices, SolverError> {
    let (length, direction) = geometry(element, start, end)?;
    let [cosine, sine, _] = direction;
    let transform = rotation(cosine, sine);
    let local = match kind {
        ElementKind::Truss => truss(length, material, section),
        ElementKind::Beam => beam(length, material, section),
        ElementKind::Frame => {
            return Err(SolverError::ElementKindNotSupported {
                element,
                kind: kind.name(),
                space: "planar",
            });
        }
    };
    Ok(ElementMatrices { local, transform })
}

fn rotation(cosine: f64, sine: f64) -> Matrix {
    let mut transform = Matrix::zeros(6, 6);
    for block in [0, 3] {
        transform.set(block, block, cosine);
        transform.set(block, block + 1, sine);
        transform.set(block + 1, block, -sine);
        transform.set(block + 1, block + 1, cosine);
        transform.set(block + 2, block + 2, 1.0);
    }
    transform
}

fn truss(length: f64, material: &Material, section: &Section) -> Matrix {
    let axial = material.young * section.area / length;
    let mut local = Matrix::zeros(6, 6);
    local.set(0, 0, axial);
    local.set(0, 3, -axial);
    local.set(3, 0, -axial);
    local.set(3, 3, axial);
    local
}

fn beam(length: f64, material: &Material, section: &Section) -> Matrix {
    let axial = material.young * section.area / length;
    let bending = material.young * section.iz;
    let cube = length * length * length;
    let square = length * length;
    let shear_up = 12.0 * bending / cube;
    let shear_couple = 6.0 * bending / square;
    let rotation_near = 4.0 * bending / length;
    let rotation_far = 2.0 * bending / length;
    let mut local = Matrix::zeros(6, 6);
    local.set(0, 0, axial);
    local.set(0, 3, -axial);
    local.set(3, 0, -axial);
    local.set(3, 3, axial);
    local.set(1, 1, shear_up);
    local.set(1, 2, shear_couple);
    local.set(1, 4, -shear_up);
    local.set(1, 5, shear_couple);
    local.set(2, 1, shear_couple);
    local.set(2, 2, rotation_near);
    local.set(2, 4, -shear_couple);
    local.set(2, 5, rotation_far);
    local.set(4, 1, -shear_up);
    local.set(4, 2, -shear_couple);
    local.set(4, 4, shear_up);
    local.set(4, 5, -shear_couple);
    local.set(5, 1, shear_couple);
    local.set(5, 2, rotation_far);
    local.set(5, 4, -shear_couple);
    local.set(5, 5, rotation_near);
    local
}
