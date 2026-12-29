use std::collections::BTreeMap;

use crate::mid::air::{Connection, EffectProvide, GrantSet};

pub mod eco;
mod encode;
pub mod error;
pub mod linker;
pub mod model;
mod ports;

pub use eco::{ChangeKind, EcoChange, EcoImpact, EcoReport, SubjectKind, diff_interfaces};
pub use error::{LinkError, PortDimMismatch, PortDomainError};
pub use linker::link_units;
pub use model::{
    ConservationNet, FoldedBody, FoldedInstance, LinkMetrics, LinkedOutput, PortEndpoint,
    ResolvedLayer, ToleranceConstraint,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspacePolicy {
    pub approved_grants: BTreeMap<String, GrantSet>,
    pub workspace_provides: Vec<EffectProvide>,
    pub connections: Vec<Connection>,
}
