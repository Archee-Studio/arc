use std::collections::BTreeMap;

use crate::mid::air::{PortDirection, PortDomain};
use crate::front::syntax::{Expr, PartMember, Path, PortDecl, Span, TypeExpr};
use arc_kernel::units::Dims;

use crate::front::check::error::CheckError;
use crate::front::check::hir::{ResolvedPart, ResolvedPort};
use crate::front::check::resolve::SymbolTable;
use crate::front::check::typeck::types::resolve_type_expr;

fn parse_port_domain(port: &str, raw: &str, span: Span) -> Result<PortDomain, CheckError> {
    match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "mechanical" | "mech" => Ok(PortDomain::Mechanical),
        "fluid" => Ok(PortDomain::Fluid),
        "thermal" => Ok(PortDomain::Thermal),
        "electrical" | "elec" => Ok(PortDomain::Electrical),
        "signal" => Ok(PortDomain::Signal),
        _ => Err(CheckError::InvalidPortDomain {
            port: port.to_owned(),
            domain: raw.to_owned(),
            span,
        }),
    }
}

fn parse_port_direction(port: &str, raw: &str, span: Span) -> Result<PortDirection, CheckError> {
    match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "in" | "input" | "inlet" => Ok(PortDirection::In),
        "out" | "output" | "outlet" => Ok(PortDirection::Out),
        "bidirectional" | "bidi" | "inout" => Ok(PortDirection::Bidirectional),
        _ => Err(CheckError::InvalidPortDirection {
            port: port.to_owned(),
            direction: raw.to_owned(),
            span,
        }),
    }
}

fn extract_tag_value(field_default: Option<&Expr>, field_ty: &TypeExpr) -> Option<String> {
    if let Some(def) = field_default {
        match def {
            Expr::Str { value, .. } => return Some(value.clone()),
            Expr::Ident { name, .. } | Expr::DotVariant { name, .. } => return Some(name.clone()),
            _ => {}
        }
    }
    if let TypeExpr::Path { path, .. } = field_ty {
        return path.segments.last().cloned();
    }
    None
}

fn deterministic_topo_id(package: &str, port_name: &str) -> u64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.topo.0.1.0");
    hasher.update(package.as_bytes());
    hasher.update(b"::");
    hasher.update(port_name.as_bytes());
    let digest = hasher.finalize();
    let arr: [u8; 8] = digest
        .as_bytes()
        .get(0..8)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0; 8]);
    u64::from_le_bytes(arr)
}

pub(crate) fn check_port_decl(
    package: &str,
    decl: &PortDecl,
    is_pub: bool,
    table: &SymbolTable,
) -> Result<ResolvedPort, CheckError> {
    let mut domain = PortDomain::Mechanical;
    let mut direction = PortDirection::Bidirectional;
    let mut effort_dims = Dims::DIMENSIONLESS;
    let mut flow_dims = Dims::DIMENSIONLESS;
    let mut required = true;

    for field in &decl.fields {
        match field.name.as_str() {
            "domain" => {
                let raw = extract_tag_value(field.default.as_ref(), &field.ty).ok_or_else(|| {
                    CheckError::InvalidPortDomain {
                        port: decl.name.clone(),
                        domain: "<missing>".to_owned(),
                        span: field.span,
                    }
                })?;
                domain = parse_port_domain(&decl.name, &raw, field.span)?;
            }
            "dir" | "direction" => {
                let raw = extract_tag_value(field.default.as_ref(), &field.ty).ok_or_else(|| {
                    CheckError::InvalidPortDirection {
                        port: decl.name.clone(),
                        direction: "<missing>".to_owned(),
                        span: field.span,
                    }
                })?;
                direction = parse_port_direction(&decl.name, &raw, field.span)?;
            }
            "effort" => {
                effort_dims = resolve_type_expr(&field.ty, table)?
                    .dims()
                    .unwrap_or(Dims::DIMENSIONLESS);
            }
            "flow" => {
                flow_dims = resolve_type_expr(&field.ty, table)?
                    .dims()
                    .unwrap_or(Dims::DIMENSIONLESS);
            }
            "required" => {
                if let Some(Expr::Bool { value, .. }) = field.default {
                    required = value;
                }
            }
            _ => {
                let _ = resolve_type_expr(&field.ty, table)?;
            }
        }
    }

    Ok(ResolvedPort {
        name: decl.name.clone(),
        is_pub,
        domain,
        direction,
        effort_dims,
        flow_dims,
        required,
        topo_id: deterministic_topo_id(package, &decl.name),
        span: decl.span,
    })
}

fn conn_err(from: &Path, reason: String, span: Span) -> CheckError {
    CheckError::InvalidPortConnection {
        from: from.segments.join("."),
        to: String::new(),
        reason,
        span,
    }
}

enum EndpointSig {
    Local(ResolvedPort),
    Imported(String),
}

fn lookup_endpoint_sig(
    path: &Path,
    ptype: &str,
    ports: &BTreeMap<String, ResolvedPort>,
    table: &SymbolTable,
    span: Span,
) -> Result<EndpointSig, CheckError> {
    if let Some(sig) = ports.get(ptype) {
        return Ok(EndpointSig::Local(sig.clone()));
    }
    if table.imported.contains_key(ptype) {
        return Ok(EndpointSig::Imported(ptype.to_owned()));
    }
    Err(conn_err(path, format!("unknown port type `{ptype}`"), span))
}

fn resolve_connection_endpoint(
    owner: &str,
    path: &Path,
    resolved_parts: &BTreeMap<String, ResolvedPart>,
    ports: &BTreeMap<String, ResolvedPort>,
    table: &SymbolTable,
    span: Span,
) -> Result<(EndpointSig, bool), CheckError> {
    let part = resolved_parts
        .get(owner)
        .ok_or_else(|| conn_err(path, format!("unknown owning part `{owner}`"), span))?;
    match path.segments.as_slice() {
        [pname] => {
            let ptype = part
                .ports
                .get(pname)
                .ok_or_else(|| conn_err(path, format!("port `{pname}` not on `{owner}`"), span))?;
            Ok((lookup_endpoint_sig(path, ptype, ports, table, span)?, true))
        }
        [inst, pname] if inst == "self" => {
            let single = Path {
                segments: vec![pname.clone()],
                span: path.span,
            };
            resolve_connection_endpoint(owner, &single, resolved_parts, ports, table, span)
        }
        [inst, pname] => {
            let child_name = part
                .child_parts
                .get(inst)
                .ok_or_else(|| conn_err(path, format!("unknown instance `{inst}` in `{owner}`"), span))?;
            let child = resolved_parts
                .get(child_name)
                .ok_or_else(|| conn_err(path, format!("unknown child part `{child_name}`"), span))?;
            let ptype = child
                .ports
                .get(pname)
                .ok_or_else(|| conn_err(path, format!("port `{pname}` not on `{child_name}`"), span))?;
            Ok((lookup_endpoint_sig(path, ptype, ports, table, span)?, false))
        }
        _ => Err(conn_err(path, "port path must be `port` or `instance.port`".to_owned(), span)),
    }
}

pub(crate) fn validate_part_connections(
    part_name: &str,
    members: &[PartMember],
    resolved_parts: &BTreeMap<String, ResolvedPart>,
    ports: &BTreeMap<String, ResolvedPort>,
    table: &SymbolTable,
) -> Result<(), CheckError> {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                validate_part_connections(
                    part_name,
                    std::slice::from_ref(member.as_ref()),
                    resolved_parts,
                    ports,
                    table,
                )?;
            }
            PartMember::Connect {
                from,
                targets,
                span,
            } => {
                let (fp, from_self) = resolve_connection_endpoint(
                    part_name,
                    &from.path,
                    resolved_parts,
                    ports,
                    table,
                    *span,
                )?;
                let from_s = from.path.segments.join(".");
                for to in targets {
                    let (tp, to_self) = resolve_connection_endpoint(
                        part_name,
                        &to.path,
                        resolved_parts,
                        ports,
                        table,
                        *span,
                    )?;
                    let to_s = to.path.segments.join(".");
                    match (&fp, tp) {
                        (EndpointSig::Local(fp), EndpointSig::Local(tp)) => {
                            if fp.domain != tp.domain {
                                return Err(CheckError::InvalidPortConnection {
                                    from: from_s,
                                    to: to_s,
                                    reason: format!(
                                        "domain mismatch: {:?} vs {:?}",
                                        fp.domain, tp.domain
                                    ),
                                    span: *span,
                                });
                            }
                            if fp.effort_dims != tp.effort_dims || fp.flow_dims != tp.flow_dims {
                                return Err(CheckError::InvalidPortConnection {
                                    from: from_s,
                                    to: to_s,
                                    reason: format!(
                                        "effort/flow dimension mismatch: ({}, {}) vs ({}, {})",
                                        fp.effort_dims, fp.flow_dims, tp.effort_dims, tp.flow_dims
                                    ),
                                    span: *span,
                                });
                            }
                            if !from_self && !to_self && !fp.direction.can_connect(tp.direction) {
                                return Err(CheckError::InvalidPortConnection {
                                    from: from_s,
                                    to: to_s,
                                    reason: format!(
                                        "incompatible directions: {:?} -> {:?}",
                                        fp.direction, tp.direction
                                    ),
                                    span: *span,
                                });
                            }
                        }
                        (EndpointSig::Imported(a), EndpointSig::Imported(b)) => {
                            if *a != b {
                                return Err(CheckError::InvalidPortConnection {
                                    from: from_s,
                                    to: to_s,
                                    reason: format!(
                                        "imported port type mismatch: `{a}` vs `{b}`"
                                    ),
                                    span: *span,
                                });
                            }
                        }
                        (EndpointSig::Local(lp), EndpointSig::Imported(ip)) => {
                            return Err(CheckError::InvalidPortConnection {
                                from: from_s,
                                to: to_s,
                                reason: format!("port type mismatch: `{}` vs `{ip}`", lp.name),
                                span: *span,
                            });
                        }
                        (EndpointSig::Imported(ip), EndpointSig::Local(lp)) => {
                            return Err(CheckError::InvalidPortConnection {
                                from: from_s,
                                to: to_s,
                                reason: format!("port type mismatch: `{}` vs `{ip}`", lp.name),
                                span: *span,
                            });
                        }
                    }
                }
            }
            PartMember::Case { members, .. } | PartMember::Sweep { members, .. } => {
                validate_part_connections(part_name, members, resolved_parts, ports, table)?;
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                validate_part_connections(part_name, then_members, resolved_parts, ports, table)?;
                validate_part_connections(part_name, else_members, resolved_parts, ports, table)?;
            }
            _ => {}
        }
    }
    Ok(())
}
