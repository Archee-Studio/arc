mod direct;
mod element;
mod error;
pub(crate) mod frame;
pub(crate) mod linalg;
mod model;
mod results;

pub use crate::parts::Dof;
pub use direct::DirectStiffness;
pub use error::SolverError;
pub use frame::{FrameSolution, SolvedMember, SolvedReaction, StationStress};
pub use model::{
    Element, ElementId, ElementKind, Material, Model, NodalLoad, Node, NodeId, Section, Space,
    Support,
};
pub use results::Results;

pub trait SolverBackend {
    fn name(&self) -> &'static str;

    fn solve(&self, model: &Model) -> Result<Results, SolverError>;
}

pub fn solve<B: SolverBackend>(backend: &B, model: &Model) -> Result<Results, SolverError> {
    backend.solve(model)
}
