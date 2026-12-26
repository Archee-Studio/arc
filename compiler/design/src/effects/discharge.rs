use arc_syntax::{File, MachineFix, Member, Source, TokenKind, lex};

use super::infer::infer_effects_file;
use super::{DischargedEffect, Effect, EffectReport, EffectTag, UnhandledEffect};
use crate::model::Design;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRef {
    pub part: String,
    pub name: String,
    pub text: String,
}

fn part_closing_brace(file: &str, text: &str, part_name: &str) -> Option<usize> {
    let source = Source::new(file, text);
    let (tokens, _) = lex(&source);
    let mut idx = 0_usize;
    while idx < tokens.len() {
        let Some(tok) = tokens.get(idx) else {
            break;
        };
        if matches!(&tok.kind, TokenKind::Word(w) if w == "part")
            && let Some(name_tok) = tokens.get(idx + 1)
            && matches!(&name_tok.kind, TokenKind::Word(name) if name == part_name)
        {
            let mut scan = idx + 2;
            while let Some(t) = tokens.get(scan) {
                if matches!(t.kind, TokenKind::Mark("{")) {
                    let mut depth = 1_usize;
                    let mut pos = scan + 1;
                    while let Some(inner) = tokens.get(pos) {
                        match inner.kind {
                            TokenKind::Mark("{") => depth += 1,
                            TokenKind::Mark("}") => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    return Some(inner.span.start);
                                }
                            }
                            _ => {}
                        }
                        pos += 1;
                    }
                    return None;
                }
                if matches!(t.kind, TokenKind::End) {
                    return None;
                }
                scan += 1;
            }
        }
        idx += 1;
    }
    None
}

fn matches_part_scope(check_part: &str, tag_part: &str) -> bool {
    if check_part.is_empty() || check_part == "*" || check_part == tag_part {
        return true;
    }
    tag_part
        .strip_prefix(check_part)
        .is_some_and(|rest| rest.starts_with('.'))
        || check_part
            .strip_prefix(tag_part)
            .is_some_and(|rest| rest.starts_with('.'))
}

fn find_handler<'a>(
    tag: &EffectTag,
    checks: &'a [CheckRef],
    proofs: &'a [CheckRef],
) -> Option<String> {
    let keywords = tag.effect.keywords();
    for item in checks.iter().chain(proofs.iter()) {
        if !matches_part_scope(&item.part, &tag.part) {
            continue;
        }
        let name_lower = item.name.to_ascii_lowercase();
        let text_lower = item.text.to_ascii_lowercase();
        if keywords
            .iter()
            .any(|kw| name_lower.contains(kw) || text_lower.contains(kw))
        {
            return Some(if item.name.is_empty() {
                item.text.clone()
            } else {
                item.name.clone()
            });
        }
    }
    None
}

fn effect_machine_fix(tag: &EffectTag, sources: &[(String, String)]) -> Option<MachineFix> {
    let (_, text) = sources
        .iter()
        .find(|(path, _)| path == &tag.provenance.file)?;
    let part_leaf = tag.part.rsplit('.').next().unwrap_or(tag.part.as_str());
    let close_at = part_closing_brace(&tag.provenance.file, text, part_leaf)?;
    let prefix = if close_at > 0
        && !text
            .as_bytes()
            .get(close_at - 1)
            .is_some_and(|b| *b == b'\n')
    {
        "\n"
    } else {
        ""
    };
    Some(MachineFix {
        title: format!("add {} check for `{}`", tag.effect.as_str(), tag.part),
        file: tag.provenance.file.clone(),
        start: close_at,
        end: close_at,
        replacement: format!("{prefix}{}", tag.effect.stub_check_line()),
    })
}

fn describe_caps(effect: Effect) -> String {
    effect
        .required_capabilities()
        .iter()
        .map(|cap| match cap {
            super::Capability::MaterialCatalog => "material_catalog".to_owned(),
            super::Capability::Standard(id) => format!("standard({})", id.as_str()),
            super::Capability::ToolAccess => "tool_access".to_owned(),
            super::Capability::ToleranceStack => "tolerance_stack".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[must_use]
pub fn discharge_effects(
    tags: &[EffectTag],
    checks: &[CheckRef],
    proofs: &[CheckRef],
    sources: &[(String, String)],
) -> EffectReport {
    let mut discharged = Vec::new();
    let mut unhandled = Vec::new();
    for tag in tags {
        if let Some(handler) = find_handler(tag, checks, proofs) {
            discharged.push(DischargedEffect {
                part: tag.part.clone(),
                effect: tag.effect,
                handler,
            });
            continue;
        }
        let caps = describe_caps(tag.effect);
        unhandled.push(UnhandledEffect {
            part: tag.part.clone(),
            effect: tag.effect,
            capabilities: tag.capabilities.clone(),
            provenance: tag.provenance.clone(),
            message: format!(
                "unhandled effect `{}` on `{}` ({}) requires [{caps}]",
                tag.effect.as_str(),
                tag.part,
                tag.provenance.reason
            ),
            fix: format!("add a {} in `{}`", tag.effect.requirement_hint(), tag.part),
            machine_fix: effect_machine_fix(tag, sources),
        });
    }
    EffectReport {
        inferred: tags.to_vec(),
        discharged,
        unhandled,
    }
}

fn collect_member_checks(part_name: &str, members: &[Member], out: &mut Vec<CheckRef>) {
    for member in members {
        match member {
            Member::Check { label, test, say } => {
                let name = label
                    .as_ref()
                    .map(|l| l.text.clone())
                    .or_else(|| say.clone())
                    .unwrap_or_default();
                let mut text = format!("{test:?}");
                if let Some(msg) = say {
                    text.push(' ');
                    text.push_str(msg);
                }
                out.push(CheckRef {
                    part: part_name.to_owned(),
                    name,
                    text,
                });
            }
            Member::When { members: inner, .. } => {
                collect_member_checks(part_name, inner, out);
            }
            _ => {}
        }
    }
}

#[must_use]
pub fn check_refs_from_file(file: &File) -> Vec<CheckRef> {
    let mut out = Vec::new();
    for part in &file.parts {
        collect_member_checks(&part.name.text, &part.members, &mut out);
    }
    out
}

#[must_use]
pub fn check_refs_from_design(design: &Design) -> Vec<CheckRef> {
    design
        .checks
        .iter()
        .map(|check| CheckRef {
            part: check.path.clone(),
            name: check
                .label
                .clone()
                .or_else(|| check.say.clone())
                .unwrap_or_default(),
            text: format!(
                "{} {} {}",
                check.test,
                check.detail,
                check.say.as_deref().unwrap_or("")
            ),
        })
        .collect()
}

#[must_use]
pub fn discharge_design(
    tags: &[EffectTag],
    design: &Design,
    proof_names: &[String],
) -> EffectReport {
    let checks = check_refs_from_design(design);
    let proofs: Vec<CheckRef> = proof_names
        .iter()
        .map(|name| CheckRef {
            part: "*".to_owned(),
            name: name.clone(),
            text: name.clone(),
        })
        .collect();
    discharge_effects(tags, &checks, &proofs, &[])
}

#[must_use]
pub fn discharge_file(source: &Source, file: &File) -> EffectReport {
    let tags = infer_effects_file(source, file);
    let checks = check_refs_from_file(file);
    let sources = [(source.name.clone(), source.text.clone())];
    discharge_effects(&tags, &checks, &[], &sources)
}
