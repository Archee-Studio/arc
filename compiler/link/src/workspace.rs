use std::collections::BTreeMap;

use arc_air::{Connection, EffectProvide, GrantSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspacePolicy {
    pub approved_grants: BTreeMap<String, GrantSet>,
    pub workspace_provides: Vec<EffectProvide>,
    pub connections: Vec<Connection>,
}
