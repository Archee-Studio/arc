use std::collections::BTreeMap;

use arc_compiler::syntax::{File, ItemKind, Origin, OriginKind, OriginTarget, PartMember};

pub(crate) struct CitationRecord {
    pub location: String,
    pub origin_kind: OriginKind,
    pub text: String,
}

pub(crate) fn collect_file_citations(
    file: &File,
    citations: &mut Vec<CitationRecord>,
    assumptions: &mut Vec<String>,
    field_origins: &mut BTreeMap<String, String>,
) {
    for item in &file.items {
        match &item.kind {
            ItemKind::Part(p) => {
                for param in &p.params {
                    if let Some(o) = &param.origin {
                        record_origin(
                            &format!("{}.{}", p.name, param.name),
                            o,
                            citations,
                            assumptions,
                            field_origins,
                        );
                    }
                }
                collect_member_citations(&p.name, &p.members, citations, assumptions, field_origins);
            }
            ItemKind::Invariant(inv) => {
                if let Some(o) = &inv.origin {
                    record_origin(&inv.name, o, citations, assumptions, field_origins);
                }
            }
            ItemKind::Prop(prop) => {
                if let Some(o) = &prop.origin {
                    record_origin(&prop.name, o, citations, assumptions, field_origins);
                }
            }
            ItemKind::Spec(spec) => {
                if let Some(o) = &spec.header_origin {
                    record_origin(&spec.name, o, citations, assumptions, field_origins);
                }
                if let Some(o) = &spec.origin {
                    record_origin(&spec.name, o, citations, assumptions, field_origins);
                }
                for inv in &spec.invariants {
                    if let Some(o) = &inv.origin {
                        record_origin(
                            &format!("{}.invariant", spec.name),
                            o,
                            citations,
                            assumptions,
                            field_origins,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn strip_per_wrapper(origin: &str) -> Option<String> {
    let inner = origin.strip_prefix("per \"")?.strip_suffix('"')?;
    (!inner.trim().is_empty()).then(|| inner.to_owned())
}

fn collect_member_citations(
    part_name: &str,
    members: &[PartMember],
    citations: &mut Vec<CitationRecord>,
    assumptions: &mut Vec<String>,
    field_origins: &mut BTreeMap<String, String>,
) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_member_citations(
                    part_name,
                    std::slice::from_ref(inner.as_ref()),
                    citations,
                    assumptions,
                    field_origins,
                );
            }
            PartMember::Let {
                name,
                origin: Some(o),
                ..
            }
            | PartMember::Assign {
                name,
                origin: Some(o),
                ..
            } => {
                record_origin(
                    &format!("{part_name}.{name}"),
                    o,
                    citations,
                    assumptions,
                    field_origins,
                );
            }
            PartMember::Invariant {
                origin: Some(o), ..
            } => {
                record_origin(
                    &format!("{part_name}.invariant"),
                    o,
                    citations,
                    assumptions,
                    field_origins,
                );
            }
            PartMember::Case { members: sub, .. } | PartMember::Sweep { members: sub, .. } => {
                collect_member_citations(part_name, sub, citations, assumptions, field_origins);
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                collect_member_citations(
                    part_name,
                    then_members,
                    citations,
                    assumptions,
                    field_origins,
                );
                collect_member_citations(
                    part_name,
                    else_members,
                    citations,
                    assumptions,
                    field_origins,
                );
            }
            _ => {}
        }
    }
}

fn record_origin(
    location: &str,
    origin: &Origin,
    citations: &mut Vec<CitationRecord>,
    assumptions: &mut Vec<String>,
    field_origins: &mut BTreeMap<String, String>,
) {
    let kind_label = match origin.kind {
        OriginKind::Given => "given",
        OriginKind::Measured => "measured",
        OriginKind::Assumed => {
            assumptions.push(location.to_owned());
            "assumed"
        }
        OriginKind::Per => "per",
    };
    let text = match &origin.target {
        OriginTarget::Text(s) => s.clone(),
        OriginTarget::MultiText(items) => items.join(", "),
        OriginTarget::Expr(_) => "expr".to_owned(),
    };
    let formatted = format!("{kind_label} \"{text}\"");
    let _ = field_origins.insert(location.to_owned(), formatted);
    citations.push(CitationRecord {
        location: location.to_owned(),
        origin_kind: origin.kind,
        text,
    });
}
