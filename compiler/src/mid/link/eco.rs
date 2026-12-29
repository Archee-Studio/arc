use std::collections::BTreeMap;
use std::fmt;

use crate::mid::air::{Digest, ExportedSymbol, PackageInterface, PortSignature};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EcoImpact {
    Unchanged,
    Patch,
    Minor,
    Major,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectKind {
    Port,
    Symbol,
    EffectNeed,
    EffectProvide,
    Grant,
}

impl fmt::Display for SubjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port => f.write_str("port"),
            Self::Symbol => f.write_str("symbol"),
            Self::EffectNeed => f.write_str("needs"),
            Self::EffectProvide => f.write_str("provides"),
            Self::Grant => f.write_str("grants"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed(&'static str),
    GrantExpanded(u32),
}

impl fmt::Display for ChangeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Added => f.write_str("added"),
            Self::Removed => f.write_str("removed"),
            Self::Changed(field) => write!(f, "{field} changed"),
            Self::GrantExpanded(bits) => write!(f, "grant bits added (0x{bits:x})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcoChange {
    pub impact: EcoImpact,
    pub subject: SubjectKind,
    pub name: String,
    pub kind: ChangeKind,
}

impl fmt::Display for EcoChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.subject, self.name, self.kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcoReport {
    pub package: String,
    pub old_seal: Digest,
    pub new_seal: Digest,
    pub impact: EcoImpact,
    pub changes: Vec<EcoChange>,
}

fn push_change(
    changes: &mut Vec<EcoChange>,
    max_impact: &mut EcoImpact,
    impact: EcoImpact,
    subject: SubjectKind,
    name: &str,
    kind: ChangeKind,
) {
    *max_impact = (*max_impact).max(impact);
    changes.push(EcoChange {
        impact,
        subject,
        name: name.to_owned(),
        kind,
    });
}

fn diff_port(
    old: &PortSignature,
    new: &PortSignature,
    changes: &mut Vec<EcoChange>,
    impact: &mut EcoImpact,
) {
    let PortSignature {
        name,
        domain: old_domain,
        direction: old_direction,
        effort_dims: old_effort,
        flow_dims: old_flow,
        tolerance: old_tol,
        required: old_req,
        topo_id: old_topo,
    } = old;
    let PortSignature {
        name: _,
        domain: new_domain,
        direction: new_direction,
        effort_dims: new_effort,
        flow_dims: new_flow,
        tolerance: new_tol,
        required: new_req,
        topo_id: new_topo,
    } = new;

    let mut field = |changed: bool, lvl: EcoImpact, label: &'static str| {
        if changed {
            push_change(changes, impact, lvl, SubjectKind::Port, name, ChangeKind::Changed(label));
        }
    };

    field(old_domain != new_domain, EcoImpact::Major, "domain");
    field(old_direction != new_direction, EcoImpact::Major, "direction");
    field(old_effort != new_effort, EcoImpact::Major, "effort_dims");
    field(old_flow != new_flow, EcoImpact::Major, "flow_dims");
    field(old_tol != new_tol, EcoImpact::Major, "tolerance");
    field(old_topo != new_topo, EcoImpact::Major, "topo_id");
    field(!*old_req && *new_req, EcoImpact::Major, "required");
    field(*old_req && !*new_req, EcoImpact::Minor, "required");
}

fn diff_symbol(
    old: &ExportedSymbol,
    new: &ExportedSymbol,
    changes: &mut Vec<EcoChange>,
    impact: &mut EcoImpact,
) {
    let ExportedSymbol {
        name,
        kind: old_kind,
        dims: old_dims,
        tolerance: old_tol,
        envelope_mm: old_env,
    } = old;
    let ExportedSymbol {
        name: _,
        kind: new_kind,
        dims: new_dims,
        tolerance: new_tol,
        envelope_mm: new_env,
    } = new;

    let mut field = |changed: bool, label: &'static str| {
        if changed {
            push_change(
                changes,
                impact,
                EcoImpact::Major,
                SubjectKind::Symbol,
                name,
                ChangeKind::Changed(label),
            );
        }
    };

    field(old_kind != new_kind, "kind");
    field(old_dims != new_dims, "dims");
    field(old_tol != new_tol, "tolerance");
    field(old_env != new_env, "envelope_mm");
}

#[must_use]
pub fn diff_interfaces(
    old: &PackageInterface,
    new: &PackageInterface,
    old_seal: Digest,
    new_seal: Digest,
) -> EcoReport {
    if old_seal == new_seal {
        return EcoReport {
            package: new.package.clone(),
            old_seal,
            new_seal,
            impact: EcoImpact::Unchanged,
            changes: Vec::new(),
        };
    }

    let mut changes = Vec::new();
    let mut impact = EcoImpact::Patch;

    let old_ports: BTreeMap<&str, _> = old.ports.iter().map(|p| (p.name.as_str(), p)).collect();
    let new_ports: BTreeMap<&str, _> = new.ports.iter().map(|p| (p.name.as_str(), p)).collect();

    for (&name, old_p) in &old_ports {
        match new_ports.get(name) {
            None => push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Major,
                SubjectKind::Port,
                name,
                ChangeKind::Removed,
            ),
            Some(new_p) => diff_port(old_p, new_p, &mut changes, &mut impact),
        }
    }
    for (&name, new_p) in &new_ports {
        if !old_ports.contains_key(name) {
            let lvl = if new_p.required {
                EcoImpact::Major
            } else {
                EcoImpact::Minor
            };
            push_change(
                &mut changes,
                &mut impact,
                lvl,
                SubjectKind::Port,
                name,
                ChangeKind::Added,
            );
        }
    }

    let old_syms: BTreeMap<&str, _> = old.exports.iter().map(|s| (s.name.as_str(), s)).collect();
    let new_syms: BTreeMap<&str, _> = new.exports.iter().map(|s| (s.name.as_str(), s)).collect();

    for (&name, old_s) in &old_syms {
        match new_syms.get(name) {
            None => push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Major,
                SubjectKind::Symbol,
                name,
                ChangeKind::Removed,
            ),
            Some(new_s) => diff_symbol(old_s, new_s, &mut changes, &mut impact),
        }
    }
    for &name in new_syms.keys() {
        if !old_syms.contains_key(name) {
            push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Minor,
                SubjectKind::Symbol,
                name,
                ChangeKind::Added,
            );
        }
    }

    let old_needs: BTreeMap<&str, &Option<String>> = old
        .needs
        .iter()
        .map(|n| (n.service.as_str(), &n.constraint))
        .collect();
    let new_needs: BTreeMap<&str, &Option<String>> = new
        .needs
        .iter()
        .map(|n| (n.service.as_str(), &n.constraint))
        .collect();
    for &service in old_needs.keys() {
        if !new_needs.contains_key(service) {
            push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Minor,
                SubjectKind::EffectNeed,
                service,
                ChangeKind::Removed,
            );
        }
    }
    for need in &new.needs {
        match old_needs.get(need.service.as_str()) {
            None => push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Major,
                SubjectKind::EffectNeed,
                &need.service,
                ChangeKind::Added,
            ),
            Some(prev) if **prev != need.constraint => push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Major,
                SubjectKind::EffectNeed,
                &need.service,
                ChangeKind::Changed("constraint"),
            ),
            Some(_) => {}
        }
    }

    let old_provides: BTreeMap<&str, _> = old
        .provides
        .iter()
        .map(|p| (p.service.as_str(), p))
        .collect();
    let new_provides: BTreeMap<&str, _> = new
        .provides
        .iter()
        .map(|p| (p.service.as_str(), p))
        .collect();
    for (&service, old_p) in &old_provides {
        match new_provides.get(service) {
            None => push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Major,
                SubjectKind::EffectProvide,
                service,
                ChangeKind::Removed,
            ),
            Some(new_p) => {
                if old_p.layer != new_p.layer {
                    push_change(
                        &mut changes,
                        &mut impact,
                        EcoImpact::Major,
                        SubjectKind::EffectProvide,
                        service,
                        ChangeKind::Changed("layer"),
                    );
                }
                if old_p.digest != new_p.digest {
                    push_change(
                        &mut changes,
                        &mut impact,
                        EcoImpact::Major,
                        SubjectKind::EffectProvide,
                        service,
                        ChangeKind::Changed("digest"),
                    );
                }
            }
        }
    }
    for &service in new_provides.keys() {
        if !old_provides.contains_key(service) {
            push_change(
                &mut changes,
                &mut impact,
                EcoImpact::Minor,
                SubjectKind::EffectProvide,
                service,
                ChangeKind::Added,
            );
        }
    }

    let extra_grants = new.grants.missing_from(old.grants);
    if !extra_grants.is_empty() {
        push_change(
            &mut changes,
            &mut impact,
            EcoImpact::Major,
            SubjectKind::Grant,
            &new.package,
            ChangeKind::GrantExpanded(extra_grants.0),
        );
    }

    EcoReport {
        package: new.package.clone(),
        old_seal,
        new_seal,
        impact,
        changes,
    }
}
