use super::SolverBackend;
use super::element;
use super::error::SolverError;
use super::linalg::{Matrix, cholesky, congruence, multiply, solve_cholesky};
use super::model::{Model, NodeId, Space};
use super::results::Results;
use crate::parts::Dof;

#[derive(Debug, Clone, Copy, Default)]
pub struct DirectStiffness;

impl SolverBackend for DirectStiffness {
    fn name(&self) -> &'static str {
        "direct"
    }

    fn solve(&self, model: &Model) -> Result<Results, SolverError> {
        solve_direct(model)
    }
}

fn connectivity(space: Space, nodes: (NodeId, NodeId)) -> Vec<usize> {
    let per_node = space.dofs_per_node();
    let mut dofs = Vec::with_capacity(2 * per_node);
    for node in [nodes.0, nodes.1] {
        for component in 0..per_node {
            dofs.push(
                node.index()
                    .saturating_mul(per_node)
                    .saturating_add(component),
            );
        }
    }
    dofs
}

struct Assembled {
    stiffness: Matrix,
    load: Vec<f64>,
    elements: Vec<(element::ElementMatrices, Vec<usize>)>,
}

fn assemble(model: &Model) -> Result<Assembled, SolverError> {
    let dofs = model
        .nodes
        .len()
        .saturating_mul(model.space.dofs_per_node());
    let mut stiffness = Matrix::zeros(dofs, dofs);
    let mut load = vec![0.0; dofs];
    let mut elements = Vec::with_capacity(model.elements.len());
    for (index, element) in model.elements.iter().enumerate() {
        let start = model.position(element.nodes.0)?;
        let end = model.position(element.nodes.1)?;
        let matrices = element::stiffness(
            model.space,
            index,
            element.kind,
            start,
            end,
            &element.material,
            &element.section,
        )?;
        let global = congruence(&matrices.transform, &matrices.local);
        let map = connectivity(model.space, element.nodes);
        for (local_row, global_row) in map.iter().enumerate() {
            for (local_column, global_column) in map.iter().enumerate() {
                stiffness.add(
                    *global_row,
                    *global_column,
                    global.get(local_row, local_column),
                );
            }
        }
        elements.push((matrices, map));
    }
    for nodal in &model.loads {
        let base = nodal
            .node
            .index()
            .saturating_mul(model.space.dofs_per_node());
        for (component, value) in nodal.force.iter().enumerate() {
            let local = Dof::from_index(component).and_then(|dof| model.space.dof_index(dof));
            if let Some(local) = local
                && let Some(slot) = load.get_mut(base.saturating_add(local))
            {
                *slot += value;
            }
        }
    }
    Ok(Assembled {
        stiffness,
        load,
        elements,
    })
}

fn solve_direct(model: &Model) -> Result<Results, SolverError> {
    model.validate()?;
    let Assembled {
        stiffness,
        load,
        elements,
    } = assemble(model)?;
    let dofs = stiffness.rows();
    let mut restrained = vec![false; dofs];
    let per_node = model.space.dofs_per_node();
    for support in &model.supports {
        let base = support.node.index().saturating_mul(per_node);
        for (component, fixed) in support.restraints.iter().enumerate() {
            if !*fixed {
                continue;
            }
            let local = Dof::from_index(component).and_then(|dof| model.space.dof_index(dof));
            if let Some(local) = local
                && let Some(slot) = restrained.get_mut(base.saturating_add(local))
            {
                *slot = true;
            }
        }
    }
    let free: Vec<usize> = (0..dofs)
        .filter(|index| !restrained.get(*index).copied().unwrap_or(false))
        .collect();
    let mut reduced = Matrix::zeros(free.len(), free.len());
    let mut rhs = vec![0.0; free.len()];
    for (row, global_row) in free.iter().enumerate() {
        if let Some(slot) = rhs.get_mut(row) {
            *slot = load.get(*global_row).copied().unwrap_or(0.0);
        }
        for (column, global_column) in free.iter().enumerate() {
            reduced.set(row, column, stiffness.get(*global_row, *global_column));
        }
    }
    let solution = if free.is_empty() {
        Vec::new()
    } else {
        let factor = cholesky(&reduced)?;
        solve_cholesky(&factor, &rhs)?
    };
    let mut displacements = vec![0.0; dofs];
    for (local, global) in free.iter().enumerate() {
        if let Some(slot) = displacements.get_mut(*global) {
            *slot = solution.get(local).copied().unwrap_or(0.0);
        }
    }
    let internal = multiply(&stiffness, &displacements);
    let mut reactions = vec![0.0; dofs];
    for (index, fixed) in restrained.iter().enumerate() {
        if *fixed && let Some(slot) = reactions.get_mut(index) {
            *slot = internal.get(index).copied().unwrap_or(0.0)
                - load.get(index).copied().unwrap_or(0.0);
        }
    }
    let residual = free
        .iter()
        .map(|index| {
            (internal.get(*index).copied().unwrap_or(0.0)
                - load.get(*index).copied().unwrap_or(0.0))
            .abs()
        })
        .fold(0.0_f64, f64::max);
    let mut end_forces = Vec::with_capacity(elements.len());
    for (matrices, map) in &elements {
        let local_displacements: Vec<f64> = (0..matrices.transform.rows())
            .map(|row| {
                (0..matrices.transform.columns())
                    .map(|column| {
                        matrices.transform.get(row, column)
                            * map
                                .get(column)
                                .and_then(|global| displacements.get(*global))
                                .copied()
                                .unwrap_or(0.0)
                    })
                    .sum()
            })
            .collect();
        let forces: Vec<f64> = (0..matrices.local.rows())
            .map(|row| {
                (0..matrices.local.columns())
                    .map(|column| {
                        matrices.local.get(row, column)
                            * local_displacements.get(column).copied().unwrap_or(0.0)
                    })
                    .sum()
            })
            .collect();
        end_forces.push(forces);
    }
    Ok(Results::new(
        model.space,
        displacements,
        reactions,
        end_forces,
        residual,
    ))
}
