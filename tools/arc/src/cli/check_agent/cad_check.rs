use arc_design::{Design, Node, Value};

use crate::folder::record::{Cause, Problem};

use super::format::{LintItem, M6Digest, clip};

pub(super) fn parse_brief_m6(brief_text: &str) -> Option<M6Digest> {
    let line = brief_text.lines().next()?;
    let segment = line
        .split('|')
        .map(str::trim)
        .find_map(|part| part.strip_prefix("m6 "))?;
    if segment == "-" {
        return None;
    }
    let mut nums = segment.split('/').map(|part| part.parse::<usize>().ok());
    let b = nums.next()??;
    let t = nums.next()??;
    let f = nums.next()??;
    let d = nums.next()??;
    Some(M6Digest::new((b, t, f, d)))
}

pub(super) fn is_floating_problem(problem: &Problem) -> bool {
    problem.cause == Cause::Clash
        && (problem.message.contains("touches nothing that holds it")
            || (problem.message.contains("is joined on ")
                && problem.message.contains("but does not touch it")))
}

fn has_section_view(design: &Design) -> bool {
    let Some(views) = design.root.hint("cad", "views") else {
        return false;
    };
    let check = |name: &str| name.starts_with("section") || name == "half";
    match views {
        Value::Text(one) => check(one),
        Value::List(items) => items.iter().filter_map(Value::text).any(check),
        _ => false,
    }
}

fn open_covers(target: &str, cavity: &str) -> bool {
    let clean = cavity.split('#').next().unwrap_or(cavity);
    let tail = clean.split_once('.').map_or(clean, |(_, rest)| rest);
    tail == target
        || clean == target
        || tail.starts_with(&format!("{target}."))
        || target.starts_with(&format!("{tail}."))
        || clean.ends_with(&format!(".{target}"))
}

fn medium_open_warnings(design: &Design, out: &mut Vec<LintItem>) {
    let Some(medium) = design.root.hint("cad", "medium") else {
        return;
    };
    if matches!(medium, Value::Flag(false)) || has_section_view(design) {
        return;
    }
    let media_entries = match medium {
        Value::List(items) => items.as_slice(),
        other => std::slice::from_ref(other),
    };
    let mut open_targets = Vec::new();
    if let Some(open) = design.root.hint("cad", "open") {
        if matches!(open, Value::Flag(false)) {
            return;
        }
        let open_entries = match open {
            Value::List(items) => items.as_slice(),
            other => std::slice::from_ref(other),
        };
        for entry in open_entries {
            if entry.flag() == Some(false) {
                continue;
            }
            if entry.field("points").is_some() || entry.field("polygon").is_some() {
                return;
            }
            if let Some(of) = entry.field("of").and_then(Value::text) {
                open_targets.push(of);
            }
        }
    }
    for entry in media_entries {
        if entry.flag() == Some(false) {
            continue;
        }
        let Some(cavity) = entry.field("of").and_then(Value::text) else {
            continue;
        };
        if !open_targets
            .iter()
            .any(|target| open_covers(target, cavity))
        {
            out.push(LintItem {
                line: design.line(&design.root.path).map_or(1, |(_, l)| l),
                at: clip("cad.medium", 32),
                message: clip(
                    &format!("cad.medium cavity `{cavity}` has no covering cad.open"),
                    72,
                ),
                fix: clip(
                    &format!("add section view or cad.open = [{{ of = \"{cavity}\" }}]"),
                    72,
                ),
            });
        }
    }
}

fn known_face_ref(node: &Node, face: &str) -> bool {
    let trimmed = face.trim();
    if trimmed.is_empty() {
        return false;
    }
    let bare = trimmed.split('#').next().unwrap_or(trimmed);
    let prefix = bare.split_once('.').map_or(bare, |(head, _)| head);
    if matches!(
        prefix,
        "top"
            | "bottom"
            | "left"
            | "right"
            | "front"
            | "back"
            | "end"
            | "side"
            | "bore"
            | "outer"
            | "inner"
            | "rim"
            | "wall"
            | "face"
            | "body"
    ) || prefix.starts_with("side")
    {
        return true;
    }
    let without_face = bare.rsplit_once('.').map_or(bare, |(head, _)| head);
    node.find(bare).is_some()
        || node.find(without_face).is_some()
        || node.nodes.iter().any(|child| child.name == prefix)
        || node.walk().any(|one| {
            one.name == bare
                || one.name == without_face
                || one.path == bare
                || one.path == without_face
                || one.path.ends_with(&format!(".{without_face}"))
        })
}

fn mark_face_warnings(design: &Design, out: &mut Vec<LintItem>) {
    for node in design.root.walk() {
        let Some(marks) = node.hint("cad", "marks") else {
            continue;
        };
        let entries = match marks {
            Value::List(items) => items.as_slice(),
            other => std::slice::from_ref(other),
        };
        for mark in entries {
            let line = design.line(&node.path).map_or(1, |(_, l)| l);
            let mut check_face = |face: &str| {
                if !known_face_ref(node, face) {
                    out.push(LintItem {
                        line,
                        at: clip(&format!("{}.cad.marks", node.path), 32),
                        message: clip(&format!("cad.marks references unknown face `{face}`"), 72),
                        fix: clip("use an existing child solid/face path in cad.marks", 72),
                    });
                }
            };
            if let Some(face) = mark.field("face").and_then(Value::text) {
                check_face(face);
            }
            if let Some(Value::List(faces)) = mark.field("faces") {
                for face in faces.iter().filter_map(Value::text) {
                    check_face(face);
                }
            }
        }
    }
}

pub(super) fn collect_cad_warnings(design: &Design) -> Vec<LintItem> {
    let mut warnings = Vec::new();
    medium_open_warnings(design, &mut warnings);
    mark_face_warnings(design, &mut warnings);
    warnings
}
