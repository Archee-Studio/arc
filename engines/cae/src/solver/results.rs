use super::model::{NodeId, Space};
use crate::parts::Dof;

#[derive(Debug, Clone, PartialEq)]
pub struct Results {
    space: Space,
    displacements: Vec<f64>,
    reactions: Vec<f64>,
    end_forces: Vec<Vec<f64>>,
    residual: f64,
}

impl Results {
    pub(crate) fn new(
        space: Space,
        displacements: Vec<f64>,
        reactions: Vec<f64>,
        end_forces: Vec<Vec<f64>>,
        residual: f64,
    ) -> Self {
        Self {
            space,
            displacements,
            reactions,
            end_forces,
            residual,
        }
    }

    #[must_use]
    pub fn displacement(&self, node: NodeId, dof: Dof) -> f64 {
        self.at(&self.displacements, node, dof)
    }

    #[must_use]
    pub fn reaction(&self, node: NodeId, dof: Dof) -> f64 {
        self.at(&self.reactions, node, dof)
    }

    fn at(&self, values: &[f64], node: NodeId, dof: Dof) -> f64 {
        let Some(local) = self.space.dof_index(dof) else {
            return 0.0;
        };
        let index = node
            .index()
            .saturating_mul(self.space.dofs_per_node())
            .saturating_add(local);
        values.get(index).copied().unwrap_or(0.0)
    }

    #[must_use]
    pub fn end_force(&self, element: usize, local: usize) -> Option<f64> {
        self.end_forces
            .get(element)
            .and_then(|forces| forces.get(local))
            .copied()
    }

    #[must_use]
    pub fn residual(&self) -> f64 {
        self.residual
    }

    #[must_use]
    pub fn report(&self) -> String {
        let per_node = self.space.dofs_per_node();
        let mut lines = Vec::new();
        for (index, value) in self.displacements.iter().enumerate() {
            let node = index / per_node;
            let name = self.space.dof_at(index % per_node).map_or("?", Dof::as_str);
            lines.push(format!("d node {node} {name} {value:.12e}"));
        }
        for (index, value) in self.reactions.iter().enumerate() {
            let node = index / per_node;
            let name = self.space.dof_at(index % per_node).map_or("?", Dof::as_str);
            lines.push(format!("r node {node} {name} {value:.12e}"));
        }
        for (element, forces) in self.end_forces.iter().enumerate() {
            for (local, value) in forces.iter().enumerate() {
                lines.push(format!("f element {element} local {local} {value:.12e}"));
            }
        }
        lines.push(format!("residual {:.12e}", self.residual));
        lines.join("\n")
    }
}
