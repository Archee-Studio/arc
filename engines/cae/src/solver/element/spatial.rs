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
    let axes = local_axes(direction);
    let transform = rotation(axes);
    let local = match kind {
        ElementKind::Truss => truss(length, material, section),
        ElementKind::Frame => frame(length, material, section),
        ElementKind::Beam => {
            return Err(SolverError::ElementKindNotSupported {
                element,
                kind: kind.name(),
                space: "spatial",
            });
        }
    };
    Ok(ElementMatrices { local, transform })
}

fn local_axes(direction: [f64; 3]) -> [[f64; 3]; 3] {
    let [ex, ey, ez] = direction;
    let reference = if ez.abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let y = normalize(cross(reference, direction));
    let z = cross(direction, y);
    [[ex, ey, ez], y, z]
}

fn cross(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = left;
    let [bx, by, bz] = right;
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn normalize(vector: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = vector;
    let norm = (x * x + y * y + z * z).sqrt();
    if norm <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [x / norm, y / norm, z / norm]
}

fn rotation(axes: [[f64; 3]; 3]) -> Matrix {
    let mut transform = Matrix::zeros(12, 12);
    for (row, axis) in axes.iter().enumerate() {
        let [x, y, z] = *axis;
        for block in [0, 3, 6, 9] {
            transform.set(block + row, block, x);
            transform.set(block + row, block + 1, y);
            transform.set(block + row, block + 2, z);
        }
    }
    transform
}

fn truss(length: f64, material: &Material, section: &Section) -> Matrix {
    let axial = material.young * section.area / length;
    let mut local = Matrix::zeros(12, 12);
    local.set(0, 0, axial);
    local.set(0, 6, -axial);
    local.set(6, 0, -axial);
    local.set(6, 6, axial);
    local
}

fn frame(length: f64, material: &Material, section: &Section) -> Matrix {
    let cube = length * length * length;
    let square = length * length;
    let axial = material.young * section.area / length;
    let torsion = material.shear * section.torsion / length;
    let bend_z = material.young * section.iz;
    let bend_y = material.young * section.iy;
    let shear_z = 12.0 * bend_z / cube;
    let couple_z = 6.0 * bend_z / square;
    let near_z = 4.0 * bend_z / length;
    let far_z = 2.0 * bend_z / length;
    let shear_y = 12.0 * bend_y / cube;
    let couple_y = 6.0 * bend_y / square;
    let near_y = 4.0 * bend_y / length;
    let far_y = 2.0 * bend_y / length;
    let mut local = Matrix::zeros(12, 12);
    local.set(0, 0, axial);
    local.set(0, 6, -axial);
    local.set(6, 0, -axial);
    local.set(6, 6, axial);
    local.set(3, 3, torsion);
    local.set(3, 9, -torsion);
    local.set(9, 3, -torsion);
    local.set(9, 9, torsion);
    local.set(1, 1, shear_z);
    local.set(1, 5, couple_z);
    local.set(1, 7, -shear_z);
    local.set(1, 11, couple_z);
    local.set(5, 1, couple_z);
    local.set(5, 5, near_z);
    local.set(5, 7, -couple_z);
    local.set(5, 11, far_z);
    local.set(7, 1, -shear_z);
    local.set(7, 5, -couple_z);
    local.set(7, 7, shear_z);
    local.set(7, 11, -couple_z);
    local.set(11, 1, couple_z);
    local.set(11, 5, far_z);
    local.set(11, 7, -couple_z);
    local.set(11, 11, near_z);
    local.set(2, 2, shear_y);
    local.set(2, 4, -couple_y);
    local.set(2, 8, -shear_y);
    local.set(2, 10, -couple_y);
    local.set(4, 2, -couple_y);
    local.set(4, 4, near_y);
    local.set(4, 8, couple_y);
    local.set(4, 10, far_y);
    local.set(8, 2, -shear_y);
    local.set(8, 4, couple_y);
    local.set(8, 8, shear_y);
    local.set(8, 10, couple_y);
    local.set(10, 2, -couple_y);
    local.set(10, 4, far_y);
    local.set(10, 8, couple_y);
    local.set(10, 10, near_y);
    local
}
