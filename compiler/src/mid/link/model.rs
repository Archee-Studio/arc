use crate::mid::air::{AirPacket, Digest, Dims, Interval, LinkedPhase, PortDomain};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PortEndpoint {
    pub package: String,
    pub port: String,
    pub topo_id: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToleranceConstraint {
    pub from: PortEndpoint,
    pub to: PortEndpoint,
    pub from_tol: Interval,
    pub to_tol: Interval,
    pub overlaps: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConservationNet {
    pub net_id: u32,
    pub domain: PortDomain,
    pub effort_dims: Dims,
    pub flow_dims: Dims,
    pub endpoints: Vec<PortEndpoint>,
    pub tolerance_constraints: Vec<ToleranceConstraint>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoldedInstance {
    pub package: String,
    pub name: String,
    pub transform: [f64; 16],
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoldedBody {
    pub body_digest: Digest,
    pub instances: Vec<FoldedInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedLayer {
    pub service: String,
    pub layer: String,
    pub digest: Digest,
    pub source_package: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkMetrics {
    pub packages: usize,
    pub hot_bytes_read: usize,
    pub total_input_bytes: usize,
    pub total_ports: usize,
    pub conservation_nets: usize,
    pub total_body_instances: usize,
    pub unique_folded_bodies: usize,
    pub folded_duplicates: usize,
}

#[derive(Clone, Debug)]
pub struct LinkedOutput {
    pub world_digest: Digest,
    pub packet: AirPacket<LinkedPhase>,
    pub conservation_nets: Vec<ConservationNet>,
    pub resolved_layers: Vec<ResolvedLayer>,
    pub folded_bodies: Vec<FoldedBody>,
    pub metrics: LinkMetrics,
}
