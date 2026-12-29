use crate::front::provenance::error::ProvenanceError;
use crate::front::provenance::origin::Origin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvenanceGraph {
    pub(crate) origins: Vec<Origin>,
    pub(crate) upstream_offsets: Vec<u32>,
    pub(crate) upstream_edges: Vec<ProvId>,
    pub(crate) downstream_offsets: Vec<u32>,
    pub(crate) downstream_edges: Vec<ProvId>,
}

impl Default for ProvenanceGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl ProvenanceGraph {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origins: Vec::new(),
            upstream_offsets: vec![0],
            upstream_edges: Vec::new(),
            downstream_offsets: vec![0],
            downstream_edges: Vec::new(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.origins.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.origins.is_empty()
    }

    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.upstream_edges.len()
    }

    #[must_use]
    pub fn origin(&self, id: ProvId) -> Option<&Origin> {
        let idx = usize::try_from(id.0).ok()?;
        self.origins.get(idx)
    }

    #[must_use]
    pub fn upstream(&self, id: ProvId) -> &[ProvId] {
        csr_slice(&self.upstream_offsets, &self.upstream_edges, id)
    }

    #[must_use]
    pub fn downstream(&self, id: ProvId) -> &[ProvId] {
        csr_slice(&self.downstream_offsets, &self.downstream_edges, id)
    }

    pub fn add_node(&mut self, origin: Origin) -> Result<ProvId, ProvenanceError> {
        self.add_node_with_deps(origin, &[])
    }

    pub fn add_node_with_deps(
        &mut self,
        origin: Origin,
        deps: &[ProvId],
    ) -> Result<ProvId, ProvenanceError> {
        let raw_id =
            u32::try_from(self.origins.len()).map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
        let node_id = ProvId(raw_id);

        let mut canonical = Vec::with_capacity(deps.len());
        for &dep in deps {
            self.validate_id(dep)?;
            canonical.push(dep);
        }
        canonical.sort_unstable();
        canonical.dedup();

        let new_edge_count = self
            .upstream_edges
            .len()
            .checked_add(canonical.len())
            .ok_or(ProvenanceError::EdgeCapacityExceeded)?;
        let new_edge_u32 =
            u32::try_from(new_edge_count).map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;

        self.origins.push(origin);
        self.upstream_edges.extend(canonical);
        self.upstream_offsets.push(new_edge_u32);
        self.rebuild_downstream()?;
        Ok(node_id)
    }

    pub fn add_dep(&mut self, node: ProvId, upstream: ProvId) -> Result<(), ProvenanceError> {
        self.validate_id(node)?;
        self.validate_id(upstream)?;
        if node == upstream {
            return Err(ProvenanceError::SelfDependency(node.0));
        }

        let current = self.upstream(node);
        if current.binary_search(&upstream).is_ok() {
            return Ok(());
        }

        let node_idx = usize::try_from(node.0)
            .map_err(|_overflow| ProvenanceError::InvalidNodeId(node.0, self.origins.len()))?;
        let node_count = self.origins.len();

        let mut lists: Vec<Vec<ProvId>> = Vec::with_capacity(node_count);
        for raw in 0..node_count {
            let id = u32::try_from(raw)
                .map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
            let mut deps = self.upstream(ProvId(id)).to_vec();
            if raw == node_idx {
                deps.push(upstream);
                deps.sort_unstable();
                deps.dedup();
            }
            lists.push(deps);
        }

        let (up_offsets, up_edges) = pack_csr(&lists)?;
        let (dn_offsets, dn_edges) = build_downstream(node_count, &up_offsets, &up_edges)?;
        verify_acyclic_kahn(node_count, &up_offsets, &dn_offsets, &dn_edges)?;

        self.upstream_offsets = up_offsets;
        self.upstream_edges = up_edges;
        self.downstream_offsets = dn_offsets;
        self.downstream_edges = dn_edges;
        Ok(())
    }

    pub(crate) fn from_canonical_csr(
        origins: Vec<Origin>,
        upstream_offsets: Vec<u32>,
        upstream_edges: Vec<ProvId>,
    ) -> Result<Self, ProvenanceError> {
        let node_count = origins.len();
        let (dn_offsets, dn_edges) = build_downstream(node_count, &upstream_offsets, &upstream_edges)?;
        verify_acyclic_kahn(node_count, &upstream_offsets, &dn_offsets, &dn_edges)?;
        Ok(Self {
            origins,
            upstream_offsets,
            upstream_edges,
            downstream_offsets: dn_offsets,
            downstream_edges: dn_edges,
        })
    }

    fn validate_id(&self, id: ProvId) -> Result<(), ProvenanceError> {
        let idx = usize::try_from(id.0)
            .map_err(|_overflow| ProvenanceError::InvalidNodeId(id.0, self.origins.len()))?;
        if idx >= self.origins.len() {
            return Err(ProvenanceError::InvalidNodeId(id.0, self.origins.len()));
        }
        Ok(())
    }

    fn rebuild_downstream(&mut self) -> Result<(), ProvenanceError> {
        let (dn_offsets, dn_edges) =
            build_downstream(self.origins.len(), &self.upstream_offsets, &self.upstream_edges)?;
        self.downstream_offsets = dn_offsets;
        self.downstream_edges = dn_edges;
        Ok(())
    }
}

pub(crate) fn csr_slice<'a>(offsets: &[u32], edges: &'a [ProvId], id: ProvId) -> &'a [ProvId] {
    let Ok(idx) = usize::try_from(id.0) else {
        return &[];
    };
    let Some(&start_u32) = offsets.get(idx) else {
        return &[];
    };
    let Some(next_idx) = idx.checked_add(1) else {
        return &[];
    };
    let Some(&end_u32) = offsets.get(next_idx) else {
        return &[];
    };
    let (Ok(start), Ok(end)) = (usize::try_from(start_u32), usize::try_from(end_u32)) else {
        return &[];
    };
    edges.get(start..end).unwrap_or(&[])
}

fn pack_csr(lists: &[Vec<ProvId>]) -> Result<(Vec<u32>, Vec<ProvId>), ProvenanceError> {
    let mut offsets = Vec::with_capacity(lists.len().saturating_add(1));
    let mut edges = Vec::new();
    offsets.push(0);
    for deps in lists {
        edges.extend_from_slice(deps);
        let len_u32 = u32::try_from(edges.len())
            .map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;
        offsets.push(len_u32);
    }
    Ok((offsets, edges))
}

fn build_downstream(
    node_count: usize,
    up_offsets: &[u32],
    up_edges: &[ProvId],
) -> Result<(Vec<u32>, Vec<ProvId>), ProvenanceError> {
    let mut counts = vec![0u32; node_count];
    for &upstream in up_edges {
        let up_idx = usize::try_from(upstream.0)
            .map_err(|_overflow| ProvenanceError::InvalidNodeId(upstream.0, node_count))?;
        let slot = counts
            .get_mut(up_idx)
            .ok_or(ProvenanceError::InvalidNodeId(upstream.0, node_count))?;
        *slot = slot
            .checked_add(1)
            .ok_or(ProvenanceError::EdgeCapacityExceeded)?;
    }

    let mut dn_offsets = Vec::with_capacity(node_count.saturating_add(1));
    dn_offsets.push(0);
    let mut running = 0u32;
    for &count in &counts {
        running = running
            .checked_add(count)
            .ok_or(ProvenanceError::EdgeCapacityExceeded)?;
        dn_offsets.push(running);
    }

    let total_edges =
        usize::try_from(running).map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;
    let mut cursor = dn_offsets
        .get(..node_count)
        .ok_or(ProvenanceError::NodeCapacityExceeded)?
        .to_vec();
    let mut dn_edges = vec![ProvId(0); total_edges];

    for child_idx in 0..node_count {
        let child_id = ProvId(
            u32::try_from(child_idx)
                .map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?,
        );
        for &upstream in csr_slice(up_offsets, up_edges, child_id) {
            let up_idx = usize::try_from(upstream.0)
                .map_err(|_overflow| ProvenanceError::InvalidNodeId(upstream.0, node_count))?;
            let pos_slot = cursor
                .get_mut(up_idx)
                .ok_or(ProvenanceError::InvalidNodeId(upstream.0, node_count))?;
            let write_idx = usize::try_from(*pos_slot)
                .map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;
            let target = dn_edges
                .get_mut(write_idx)
                .ok_or(ProvenanceError::EdgeCapacityExceeded)?;
            *target = child_id;
            *pos_slot = pos_slot
                .checked_add(1)
                .ok_or(ProvenanceError::EdgeCapacityExceeded)?;
        }
    }

    Ok((dn_offsets, dn_edges))
}

fn verify_acyclic_kahn(
    node_count: usize,
    up_offsets: &[u32],
    dn_offsets: &[u32],
    dn_edges: &[ProvId],
) -> Result<(), ProvenanceError> {
    let mut indeg = Vec::with_capacity(node_count);
    let mut queue = std::collections::VecDeque::new();
    for idx in 0..node_count {
        let start = up_offsets
            .get(idx)
            .copied()
            .ok_or(ProvenanceError::InvalidCsrOffsets(idx))?;
        let end = up_offsets
            .get(idx.saturating_add(1))
            .copied()
            .ok_or(ProvenanceError::InvalidCsrOffsets(idx.saturating_add(1)))?;
        let degree = end
            .checked_sub(start)
            .ok_or(ProvenanceError::InvalidCsrOffsets(idx))?;
        indeg.push(degree);
        if degree == 0 {
            let id = ProvId(
                u32::try_from(idx).map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?,
            );
            queue.push_back(id);
        }
    }

    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited = visited.saturating_add(1);
        for &next in csr_slice(dn_offsets, dn_edges, node) {
            let next_idx = usize::try_from(next.0)
                .map_err(|_overflow| ProvenanceError::InvalidNodeId(next.0, node_count))?;
            let slot = indeg
                .get_mut(next_idx)
                .ok_or(ProvenanceError::InvalidNodeId(next.0, node_count))?;
            *slot = slot.saturating_sub(1);
            if *slot == 0 {
                queue.push_back(next);
            }
        }
    }

    if visited != node_count {
        for (idx, &degree) in indeg.iter().enumerate() {
            if degree > 0 {
                let raw = u32::try_from(idx)
                    .map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
                return Err(ProvenanceError::CycleDetected(raw));
            }
        }
        return Err(ProvenanceError::CycleDetected(0));
    }
    Ok(())
}
