use std::collections::{BTreeMap, BTreeSet};

use crate::air::{PortDirection, PortDomain};
use crate::syntax::{Expr, JoinKind, PartMember, Path, PortDecl, PortField, Span, TypeExpr};
use arc_kernel::units::Dims;

use crate::check::error::CheckError;
use crate::check::hir::{ResolvedPart, ResolvedPort, Ty};
use crate::check::resolve::SymbolTable;
use crate::check::typeck::Checker;
use crate::check::typeck::foreign::type_in;
use crate::check::typeck::inputs::{Given, Input, Takes};
use crate::check::typeck::types::resolve_type_expr;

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

fn endpoint_path(expr: &Expr) -> Option<Path> {
    match expr {
        Expr::Ident { name, span } => Some(Path {
            segments: vec![name.clone()],
            span: *span,
        }),
        Expr::SelfRef { span } => Some(Path {
            segments: vec!["self".to_owned()],
            span: *span,
        }),
        Expr::Field { target, name, span } => {
            let mut path = endpoint_path(target)?;
            path.segments.push(name.clone());
            path.span = *span;
            Some(path)
        }
        Expr::Index { target, .. } | Expr::Anchor { target, .. } => endpoint_path(target),
        Expr::Paren { inner, .. } => endpoint_path(inner),
        _ => None,
    }
}

fn is_port_path(owner: &str, path: &Path, resolved_parts: &BTreeMap<String, ResolvedPart>) -> bool {
    let Some(part) = resolved_parts.get(owner) else {
        return false;
    };
    match path.segments.as_slice() {
        [port] => part.ports.contains_key(port),
        [inst, port] if inst == "self" => part.ports.contains_key(port),
        [inst, port] => part
            .child_parts
            .get(inst)
            .and_then(|child| resolved_parts.get(child))
            .is_some_and(|child| child.ports.contains_key(port)),
        _ => false,
    }
}

fn mismatch(from: &EndpointSig, to: &EndpointSig, inner: bool) -> Option<String> {
    match (from, to) {
        (EndpointSig::Local(a), EndpointSig::Local(b)) => {
            if a.domain != b.domain {
                Some(format!("domain mismatch: {:?} vs {:?}", a.domain, b.domain))
            } else if a.effort_dims != b.effort_dims || a.flow_dims != b.flow_dims {
                Some(format!(
                    "effort/flow dimension mismatch: ({}, {}) vs ({}, {})",
                    a.effort_dims, a.flow_dims, b.effort_dims, b.flow_dims
                ))
            } else if inner
                && !a.direction.can_connect(b.direction)
                && !b.direction.can_connect(a.direction)
            {
                Some(format!(
                    "incompatible directions: {:?} and {:?}",
                    a.direction, b.direction
                ))
            } else {
                None
            }
        }
        (EndpointSig::Imported(a), EndpointSig::Imported(b)) => {
            (a != b).then(|| format!("imported port type mismatch: `{a}` vs `{b}`"))
        }
        (EndpointSig::Local(lp), EndpointSig::Imported(ip))
        | (EndpointSig::Imported(ip), EndpointSig::Local(lp)) => {
            Some(format!("port type mismatch: `{}` vs `{ip}`", lp.name))
        }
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
            PartMember::Join {
                targets,
                kind: JoinKind::Chain,
                span,
                ..
            } => {
                let paths: Vec<Path> = targets.iter().filter_map(endpoint_path).collect();
                if !paths
                    .iter()
                    .any(|path| is_port_path(part_name, path, resolved_parts))
                {
                    continue;
                }
                let Some((from, rest)) = paths.split_first() else {
                    continue;
                };
                let (from_sig, from_self) = resolve_connection_endpoint(
                    part_name,
                    from,
                    resolved_parts,
                    ports,
                    table,
                    *span,
                )?;
                for to in rest {
                    let (to_sig, to_self) = resolve_connection_endpoint(
                        part_name,
                        to,
                        resolved_parts,
                        ports,
                        table,
                        *span,
                    )?;
                    if let Some(reason) = mismatch(&from_sig, &to_sig, !from_self && !to_self) {
                        return Err(CheckError::InvalidPortConnection {
                            from: from.segments.join("."),
                            to: to.segments.join("."),
                            reason,
                            span: *span,
                        });
                    }
                }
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

impl Checker<'_> {
    pub(crate) fn port_usual(&mut self, file: &str, name: &str, decl: &PortDecl) -> Result<(), CheckError> {
        let mut given = Vec::new();
        for field in &decl.fields {
            if let Some(usual) = &field.default {
                given.push(Given {
                    name: Some(&field.name),
                    ty: self.check_expr(file, name, usual, &BTreeMap::new())?,
                    expr: Some(usual),
                    span: usual.span(),
                });
            }
        }
        self.port(name, &given, decl.span)
    }

    pub(crate) fn port(&mut self, name: &str, given: &[Given<'_>], span: Span) -> Result<(), CheckError> {
        let Some(program) = self.program else {
            return Ok(());
        };
        let Some((home, decl)) = program.find_port(0, name) else {
            return Ok(());
        };
        let input = |field: &PortField| Input {
            name: field.name.clone(),
            ty: type_in(program, home, &field.ty, &BTreeSet::new(), 0),
            need: false,
        };
        let takes = Takes {
            name: name.to_owned(),
            inputs: decl.fields.iter().map(input).collect(),
            gives: Ty::Unknown,
        };
        self.bind(&takes, given, false, span)
    }
}
