use arc_cad::{
    EquivalenceRelation, RefCheck, Resolution, StandardDomain, StandardEntry, StandardId,
    StandardRef, StandardRegistry, TranslatedRef,
};
use arc_syntax::Lines as _;
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;

#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "Standard reference, e.g. \"TCVN 2244:1999\" or \"ISO 286-1\"")]
    pub(super) reference: String,
    #[arg(
        long,
        help = "Translate to another standard body (e.g. ISO, DIN, JIS, GB, GOST, ASME)"
    )]
    pub(super) translate: Option<String>,
    #[arg(
        long,
        help = "Validate that the standard belongs to this domain (e.g. fits, gears, materials)"
    )]
    pub(super) domain: Option<String>,
    #[arg(long, help = "Print JSON output")]
    pub(super) json: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct StandardQueryReport {
    pub(crate) query: String,
    pub(crate) parsed: String,
    pub(crate) entry: Option<StandardEntry>,
    pub(crate) resolution: Resolution,
    pub(crate) domain_check: Option<RefCheck>,
    pub(crate) translations: Vec<TranslatedReport>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TranslatedReport {
    pub(crate) body: String,
    pub(crate) raw_ref: String,
    pub(crate) relation: String,
    pub(crate) status: String,
    pub(crate) title_en: String,
    pub(crate) title_vi: String,
    pub(crate) direct: bool,
    pub(crate) hops: usize,
}

fn to_translated_report(t: &TranslatedRef) -> TranslatedReport {
    let (body, status, title_en, title_vi) = match &t.entry {
        Some(e) => (
            e.body.code().to_owned(),
            e.status.code().to_owned(),
            e.title_en.clone(),
            e.title_vi.clone(),
        ),
        None => (
            t.reference.body.code().to_owned(),
            "unknown".to_owned(),
            String::new(),
            String::new(),
        ),
    };
    TranslatedReport {
        body,
        raw_ref: t.raw_ref.clone(),
        relation: t.relation.code().to_owned(),
        status,
        title_en,
        title_vi,
        direct: t.direct,
        hops: t.path.len(),
    }
}

pub(crate) fn query_standard(
    raw: &str,
    translate_to: Option<&str>,
    expected_domain: Option<&str>,
) -> Result<StandardQueryReport, String> {
    let registry = StandardRegistry::global();
    let parsed = StandardRef::parse(raw).map_err(|e| format!("{e}\n"))?;
    let domain = match expected_domain {
        Some(d) => Some(StandardDomain::parse(d).ok_or_else(|| format!("unknown domain `{d}`\n"))?),
        None => None,
    };
    let entry = registry.lookup(&parsed).cloned();
    let resolution = registry.resolve_canonical(&parsed);
    let domain_check = Some(registry.check_ref(&parsed, domain));
    let mut translations = Vec::new();
    if let Some(target_raw) = translate_to {
        let target = StandardId::parse(target_raw)
            .ok_or_else(|| format!("unknown standard body `{target_raw}`\n"))?;
        for t in registry.translate(&parsed, target) {
            translations.push(to_translated_report(&t));
        }
    } else {
        for body in StandardId::ALL {
            if body == parsed.body {
                continue;
            }
            for t in registry.translate(&parsed, body) {
                if t.relation != EquivalenceRelation::Neq || translations.len() < 16 {
                    translations.push(to_translated_report(&t));
                }
            }
        }
    }
    Ok(StandardQueryReport {
        query: raw.to_owned(),
        parsed: parsed.canonical_string(),
        entry,
        resolution,
        domain_check,
        translations,
    })
}

fn format_text(report: &StandardQueryReport) -> String {
    let mut out = String::new();
    match &report.entry {
        Some(entry) => {
            out.line(format_args!("standard: {}", entry.raw_ref));
            out.line(format_args!(
                "body: {} | ics: {} | domain: {} | status: {}",
                entry.body.code(),
                entry.ics,
                entry.domain.code(),
                entry.status.code()
            ));
            out.line(format_args!("title_en: {}", entry.title_en));
            out.line(format_args!("title_vi: {}", entry.title_vi));
        }
        None => {
            out.line(format_args!("standard: {} (not in catalog)", report.parsed));
        }
    }
    if let Some(check) = &report.domain_check
        && !check.valid
    {
        out.line(format_args!("warning: {}", check.message));
        if let Some(repl) = &check.replacement {
            out.line(format_args!("replacement: {repl}"));
        } else if let Some(sug) = &check.suggestion {
            out.line(format_args!("suggestion: {sug}"));
        }
    }
    if !report.resolution.chain.is_empty() {
        out.line(format_args!(
            "canonical: {}",
            report.resolution.canonical_raw
        ));
        out.line(format_args!("chain:"));
        for edge in &report.resolution.chain {
            out.line(format_args!(
                "  {} --[{}]--> {}",
                edge.from_ref,
                edge.relation.code(),
                edge.to_ref
            ));
        }
    }
    if !report.translations.is_empty() {
        out.line(format_args!("translations:"));
        for t in &report.translations {
            out.line(format_args!(
                "  {} ({}): {} [{}] - {}",
                t.body, t.status, t.raw_ref, t.relation, t.title_en
            ));
        }
    }
    out
}

pub(super) fn run(args: Args) -> Outcome {
    let report = query_standard(
        &args.reference,
        args.translate.as_deref(),
        args.domain.as_deref(),
    )?;
    let ok = report.entry.is_some()
        && report
            .domain_check
            .as_ref()
            .is_none_or(|c| c.issue != Some(arc_cad::RefIssueKind::DomainMismatch));
    let text = if args.json {
        let mut body = serde_json::to_string_pretty(&report).map_err(|e| format!("{e}\n"))?;
        body.push('\n');
        body
    } else {
        format_text(&report)
    };
    Ok((text, ok))
}
