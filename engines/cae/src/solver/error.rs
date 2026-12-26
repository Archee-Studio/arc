use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SolverError {
    #[error("model has no nodes")]
    NoNodes,
    #[error("model has no elements")]
    NoElements,
    #[error("element {element} references unknown node {node}")]
    UnknownNode { element: usize, node: usize },
    #[error("support or load references unknown node {node}")]
    UnknownNodeReference { node: usize },
    #[error("element {element} has zero length")]
    DegenerateElement { element: usize },
    #[error("element {element} has a non-positive section property")]
    InvalidSection { element: usize },
    #[error("element {element} has a non-positive material property")]
    InvalidMaterial { element: usize },
    #[error("element {element} is a {kind} element but the model space is {space}")]
    ElementKindNotSupported {
        element: usize,
        kind: &'static str,
        space: &'static str,
    },
    #[error("node {node} restrains or loads a degree of freedom outside the model space")]
    DofOutsideSpace { node: usize },
    #[error("node {node} has a non-finite load component")]
    NonFiniteLoad { node: usize },
    #[error("structure is unstable: no positive pivot at free degree of freedom {dof}")]
    UnstableStructure { dof: usize },
    #[error("matrix is {rows}x{columns}, expected a square matrix")]
    NotSquare { rows: usize, columns: usize },
    #[error("right-hand side has {actual} entries, expected {expected}")]
    DimensionMismatch { expected: usize, actual: usize },
}
