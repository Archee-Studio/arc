use std::collections::BTreeMap;

use crate::mid::air::{AirError, Connection, Dims, HotUnitView, PortDomain, PortView};

use crate::mid::link::error::{LinkError, PortDimMismatch, PortDomainError};
use crate::mid::link::model::{ConservationNet, PortEndpoint, ToleranceConstraint};

#[derive(Clone, Copy)]
struct FlatPort<'a> {
    pkg_idx: usize,
    port_idx: usize,
    pkg_name: &'a str,
    port: PortView<'a>,
}

struct DisjointSet {
    parent: Vec<u32>,
}

impl DisjointSet {
    fn new(len: usize) -> Result<Self, AirError> {
        let mut parent = Vec::with_capacity(len);
        for i in 0..len {
            let id = u32::try_from(i)
                .map_err(|err| AirError::Codec(format!("port count overflow: {err}")))?;
            parent.push(id);
        }
        Ok(Self { parent })
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p_u32) = self.parent.get(x) {
            let p = usize::try_from(p_u32).unwrap_or(x);
            if p == x {
                break;
            }
            if let Some(&gp_u32) = self.parent.get(p)
                && let Some(slot) = self.parent.get_mut(x)
            {
                *slot = gp_u32;
            }
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        if ra < rb {
            if let Ok(ra_u32) = u32::try_from(ra)
                && let Some(slot) = self.parent.get_mut(rb)
            {
                *slot = ra_u32;
            }
        } else if let Ok(rb_u32) = u32::try_from(rb)
            && let Some(slot) = self.parent.get_mut(ra)
        {
            *slot = rb_u32;
        }
    }
}

pub(crate) fn find_pkg_idx(units: &[HotUnitView<'_>], name: &str) -> Option<usize> {
    units.binary_search_by(|u| u.package.cmp(name)).ok()
}

fn find_port_offset(unit: &HotUnitView<'_>, port_name: &str) -> Option<usize> {
    unit.ports
        .binary_search_by(|p| p.name.cmp(port_name))
        .ok()
        .or_else(|| unit.ports.iter().position(|p| p.name == port_name))
}

pub(crate) fn build_conservation_nets<'a>(
    units: &[HotUnitView<'a>],
    connections: &[Connection],
) -> Result<(Vec<ConservationNet>, usize), LinkError> {
    let total_ports: usize = units.iter().map(|u| u.ports.len()).sum();
    let mut pkg_base = Vec::with_capacity(units.len());
    let mut flat_ports: Vec<FlatPort<'a>> = Vec::with_capacity(total_ports);

    for (pkg_idx, unit) in units.iter().enumerate() {
        pkg_base.push(flat_ports.len());
        for (port_idx, &port) in unit.ports.iter().enumerate() {
            if let Some(tol) = port.tolerance
                && !tol.is_valid()
            {
                return Err(LinkError::InvalidPortTolerance {
                    package: unit.package.to_owned(),
                    port: port.name.to_owned(),
                });
            }
            flat_ports.push(FlatPort {
                pkg_idx,
                port_idx,
                pkg_name: unit.package,
                port,
            });
        }
    }

    let mut dsu = DisjointSet::new(total_ports)?;
    let mut connected = vec![false; total_ports];
    let mut pair_tolerances: Vec<(usize, ToleranceConstraint)> = Vec::new();

    for Connection {
        from_pkg,
        from_port,
        to_pkg,
        to_port,
    } in connections
    {
        let from_pkg_idx = find_pkg_idx(units, from_pkg)
            .ok_or_else(|| LinkError::UnknownConnectionPackage(from_pkg.clone()))?;
        let to_pkg_idx = find_pkg_idx(units, to_pkg)
            .ok_or_else(|| LinkError::UnknownConnectionPackage(to_pkg.clone()))?;

        let Some(from_unit) = units.get(from_pkg_idx) else {
            return Err(LinkError::UnknownConnectionPackage(from_pkg.clone()));
        };
        let Some(to_unit) = units.get(to_pkg_idx) else {
            return Err(LinkError::UnknownConnectionPackage(to_pkg.clone()));
        };

        let from_local = find_port_offset(from_unit, from_port).ok_or_else(|| {
            LinkError::UnknownPort {
                package: from_pkg.clone(),
                port: from_port.clone(),
            }
        })?;
        let to_local =
            find_port_offset(to_unit, to_port).ok_or_else(|| LinkError::UnknownPort {
                package: to_pkg.clone(),
                port: to_port.clone(),
            })?;

        let Some(&from_base) = pkg_base.get(from_pkg_idx) else {
            return Err(LinkError::UnknownConnectionPackage(from_pkg.clone()));
        };
        let Some(&to_base) = pkg_base.get(to_pkg_idx) else {
            return Err(LinkError::UnknownConnectionPackage(to_pkg.clone()));
        };

        let from_id = from_base.saturating_add(from_local);
        let to_id = to_base.saturating_add(to_local);
        if from_id == to_id {
            return Err(LinkError::SelfPortConnection {
                package: from_pkg.clone(),
                port: from_port.clone(),
            });
        }
        let Some(&fp) = flat_ports.get(from_id) else {
            return Err(LinkError::UnknownPort {
                package: from_pkg.clone(),
                port: from_port.clone(),
            });
        };
        let Some(&tp) = flat_ports.get(to_id) else {
            return Err(LinkError::UnknownPort {
                package: to_pkg.clone(),
                port: to_port.clone(),
            });
        };

        if fp.port.domain != tp.port.domain {
            return Err(LinkError::PortDomainMismatch(Box::new(PortDomainError {
                from_pkg: from_pkg.clone(),
                from_port: from_port.clone(),
                from_domain: fp.port.domain,
                to_pkg: to_pkg.clone(),
                to_port: to_port.clone(),
                to_domain: tp.port.domain,
            })));
        }
        if fp.port.effort_dims != tp.port.effort_dims || fp.port.flow_dims != tp.port.flow_dims {
            return Err(LinkError::PortDimensionMismatch(Box::new(
                PortDimMismatch {
                    from_pkg: from_pkg.clone(),
                    from_port: from_port.clone(),
                    from_effort: fp.port.effort_dims,
                    from_flow: fp.port.flow_dims,
                    to_pkg: to_pkg.clone(),
                    to_port: to_port.clone(),
                    to_effort: tp.port.effort_dims,
                    to_flow: tp.port.flow_dims,
                },
            )));
        }
        if !fp.port.direction.can_connect(tp.port.direction) {
            return Err(LinkError::PortDirectionMismatch {
                from_pkg: from_pkg.clone(),
                from_port: from_port.clone(),
                to_pkg: to_pkg.clone(),
                to_port: to_port.clone(),
            });
        }

        dsu.union(from_id, to_id);
        if let Some(slot) = connected.get_mut(from_id) {
            *slot = true;
        }
        if let Some(slot) = connected.get_mut(to_id) {
            *slot = true;
        }

        if let (Some(from_tol), Some(to_tol)) = (fp.port.tolerance, tp.port.tolerance) {
            pair_tolerances.push((
                from_id,
                ToleranceConstraint {
                    from: PortEndpoint {
                        package: fp.pkg_name.to_owned(),
                        port: fp.port.name.to_owned(),
                        topo_id: fp.port.topo_id,
                    },
                    to: PortEndpoint {
                        package: tp.pkg_name.to_owned(),
                        port: tp.port.name.to_owned(),
                        topo_id: tp.port.topo_id,
                    },
                    from_tol,
                    to_tol,
                    overlaps: from_tol.overlaps(to_tol),
                },
            ));
        }
    }

    let mut root_to_net: Vec<u32> = vec![u32::MAX; total_ports];
    let mut net_members: Vec<(PortDomain, Dims, Dims, Vec<usize>)> = Vec::new();

    for (idx, fp) in flat_ports.iter().enumerate() {
        let is_conn = connected.get(idx).copied().unwrap_or(false);
        if fp.port.required && !is_conn {
            return Err(LinkError::UnconnectedRequiredPort {
                package: fp.pkg_name.to_owned(),
                port: fp.port.name.to_owned(),
            });
        }
        if !is_conn {
            continue;
        }
        let root = dsu.find(idx);
        let slot_val = root_to_net.get(root).copied().unwrap_or(u32::MAX);
        let net_slot = if slot_val == u32::MAX {
            let new_idx = net_members.len();
            let new_u32 = u32::try_from(new_idx)
                .map_err(|err| AirError::Codec(format!("net count overflow: {err}")))?;
            if let Some(cell) = root_to_net.get_mut(root) {
                *cell = new_u32;
            }
            net_members.push((
                fp.port.domain,
                fp.port.effort_dims,
                fp.port.flow_dims,
                Vec::with_capacity(2),
            ));
            new_idx
        } else {
            usize::try_from(slot_val).unwrap_or(0)
        };
        if let Some(entry) = net_members.get_mut(net_slot) {
            entry.3.push(idx);
        }
    }

    let mut grouped_tols: BTreeMap<usize, Vec<ToleranceConstraint>> = BTreeMap::new();
    for (idx, tc) in pair_tolerances {
        let root = dsu.find(idx);
        let net_u32 = root_to_net.get(root).copied().unwrap_or(u32::MAX);
        if let Ok(net_idx) = usize::try_from(net_u32) {
            grouped_tols.entry(net_idx).or_default().push(tc);
        }
    }

    let mut nets = Vec::with_capacity(net_members.len());
    for (net_idx, (domain, effort_dims, flow_dims, members)) in net_members.into_iter().enumerate() {
        let mut endpoints: Vec<PortEndpoint> = Vec::with_capacity(members.len());
        for m in members {
            if let Some(fp) = flat_ports.get(m) {
                let _ = (fp.pkg_idx, fp.port_idx);
                endpoints.push(PortEndpoint {
                    package: fp.pkg_name.to_owned(),
                    port: fp.port.name.to_owned(),
                    topo_id: fp.port.topo_id,
                });
            }
        }
        let net_id = u32::try_from(net_idx)
            .map_err(|err| AirError::Codec(format!("net id overflow: {err}")))?;
        nets.push(ConservationNet {
            net_id,
            domain,
            effort_dims,
            flow_dims,
            endpoints,
            tolerance_constraints: grouped_tols.remove(&net_idx).unwrap_or_default(),
        });
    }

    Ok((nets, total_ports))
}
