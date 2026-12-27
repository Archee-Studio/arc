use arc_design::{Design, Value, deprecation_message};
use arc_solid::Body;
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::show::weigh;

pub(super) const MAX_LINES: usize = 36;
pub(super) const MAX_LINE_CHARS: usize = 640;
pub(super) const MAX_BYTES: usize = 5600;
pub(super) const SAID_CHARS: usize = 420;
pub(super) const MEND_CHARS: usize = 300;
pub(super) const MAX_OWED: usize = 8;
pub(super) const MAX_LINTS: usize = 5;
pub(super) const MAX_FAILS: usize = 6;
pub(super) const MAX_FIXES: usize = 6;
const MAX_DIMS: usize = 6;
const SKIP_DIMS: [&str; 10] = [
    "mass", "volume", "area", "com", "inertia", "about", "source", "signs", "notes", "cad",
];

#[derive(Clone, Debug, Serialize)]
pub(crate) struct LintItem {
    pub(crate) line: usize,
    pub(crate) at: String,
    pub(crate) message: String,
    pub(crate) fix: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct FixHint {
    pub(crate) path: String,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) title: String,
    pub(crate) replacement: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct FactsDigest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) mass_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) bbox_mm: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) bounds_mm: Option<[[f64; 2]; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) dims: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct M6Digest {
    pub(crate) clean: bool,
    pub(crate) total: usize,
    pub(crate) balloon_overlaps: usize,
    pub(crate) text_overlaps: usize,
    pub(crate) frame_touches: usize,
    pub(crate) duplicate_overprints: usize,
}

impl M6Digest {
    pub(crate) const fn new(
        (balloon_overlaps, text_overlaps, frame_touches, duplicate_overprints): (
            usize,
            usize,
            usize,
            usize,
        ),
    ) -> Self {
        let total = balloon_overlaps + text_overlaps + frame_touches + duplicate_overprints;
        Self {
            clean: total == 0,
            total,
            balloon_overlaps,
            text_overlaps,
            frame_touches,
            duplicate_overprints,
        }
    }
}

const fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON digest schema exposes boolean status fields"
)]
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CheckDigest {
    pub(crate) pass: bool,
    pub(crate) status: &'static str,
    pub(crate) file: String,
    pub(crate) fmt_clean: bool,
    pub(crate) lint_count: usize,
    pub(crate) lints: Vec<LintItem>,
    pub(crate) deprecations: usize,
    pub(crate) verify_pass: bool,
    pub(crate) checks_passed: usize,
    pub(crate) checks_total: usize,
    pub(crate) bodies: usize,
    pub(crate) clashes: usize,
    pub(crate) floating: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub(crate) skipped: usize,
    pub(crate) m6_collisions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) sheets: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) owed: Vec<String>,
    pub(crate) facts: FactsDigest,
    pub(crate) failed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) fixes: Vec<FixHint>,
    pub(crate) headroom: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) m6: Option<M6Digest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) next_fix: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) truncated: bool,
}

pub(super) fn clip(text: &str, max_chars: usize) -> String {
    let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() <= max_chars {
        return single;
    }
    let keep = max_chars.saturating_sub(3);
    let head: String = single.chars().take(keep).collect();
    format!("{head}...")
}

fn clip_keep_indent(text: &str, max_chars: usize) -> String {
    let indent_len = text.len().saturating_sub(text.trim_start().len());
    let indent = text.get(..indent_len).unwrap_or("");
    let rest = text.get(indent_len..).unwrap_or("");
    let body_cap = max_chars.saturating_sub(indent.chars().count());
    format!("{indent}{}", clip(rest, body_cap))
}

fn round1(value: f64) -> f64 {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn round3(value: f64) -> f64 {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

pub(super) fn line_at(text: &str, byte_offset: usize) -> usize {
    let end = byte_offset.min(text.len());
    1 + text
        .get(..end)
        .unwrap_or("")
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
}

pub(super) fn count_deprecations(design: &Design) -> usize {
    let mut total = 0_usize;
    for node in design.root.walk() {
        let Some(fact) = node.facts.iter().find(|fact| fact.name == "cad") else {
            continue;
        };
        let Value::Record(fields) = &fact.value else {
            continue;
        };
        for (name, _) in fields {
            if deprecation_message(name).is_some() {
                total += 1;
            }
        }
    }
    total
}

pub(super) fn collect_facts(design: &Design, body_list: &[Body]) -> FactsDigest {
    let mass_kg = weigh::mass(design, body_list)
        .or_else(|| {
            design
                .root
                .fact("mass")
                .and_then(Value::number)
                .map(|q| q.base)
        })
        .filter(|m| m.is_finite())
        .map(round3);
    let mut combined: Option<([f64; 3], [f64; 3])> = None;
    for body in body_list {
        let Some(b) = body.bounds() else { continue };
        let lo = [b.low.x, b.low.y, b.low.z];
        let hi = [b.high.x, b.high.y, b.high.z];
        combined = Some(match combined {
            Some(([ax, ay, az], [bx, by, bz])) => {
                let [lx, ly, lz] = lo;
                let [hx, hy, hz] = hi;
                (
                    [ax.min(lx), ay.min(ly), az.min(lz)],
                    [bx.max(hx), by.max(hy), bz.max(hz)],
                )
            }
            None => (lo, hi),
        });
    }
    let (bbox_mm, bounds_mm) = combined.map_or((None, None), |(lo, hi)| {
        let size = [
            round1(hi[0] - lo[0]),
            round1(hi[1] - lo[1]),
            round1(hi[2] - lo[2]),
        ];
        let bounds = [
            [round1(lo[0]), round1(hi[0])],
            [round1(lo[1]), round1(hi[1])],
            [round1(lo[2]), round1(hi[2])],
        ];
        (Some(size), Some(bounds))
    });
    let mut dims = Vec::new();
    for fact in &design.root.facts {
        if fact.hidden || SKIP_DIMS.contains(&fact.name.as_str()) {
            continue;
        }
        if !matches!(fact.value, Value::Number(_)) {
            continue;
        }
        dims.push(clip(&format!("{}={}", fact.name, fact.value), 32));
        if dims.len() >= MAX_DIMS {
            break;
        }
    }
    FactsDigest {
        mass_kg,
        bbox_mm,
        bounds_mm,
        dims,
    }
}

fn format_facts_line(facts: &FactsDigest) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(m) = facts.mass_kg {
        parts.push(format!("mass {m:.3} kg"));
    }
    if let Some([dx, dy, dz]) = facts.bbox_mm {
        parts.push(format!("bbox {dx:.1}x{dy:.1}x{dz:.1} mm"));
    }
    if !facts.dims.is_empty() {
        parts.push(facts.dims.join(", "));
    }
    (!parts.is_empty()).then(|| format!("facts: {}", parts.join(" | ")))
}

pub(super) fn format_text(digest: &CheckDigest) -> String {
    let mut lines = Vec::with_capacity(MAX_LINES);
    let fmt_part = if digest.fmt_clean { "clean" } else { "drift" };
    let m6_part = digest.m6.as_ref().map_or_else(
        || "m6 -".to_owned(),
        |m| {
            format!(
                "m6 {} ({}/{}/{}/{})",
                m.total,
                m.balloon_overlaps,
                m.text_overlaps,
                m.frame_touches,
                m.duplicate_overprints
            )
        },
    );
    let skip_part = if digest.skipped > 0 {
        format!(" | skip {}", digest.skipped)
    } else {
        String::new()
    };
    lines.push(format!(
        "{} | fmt {fmt_part} | lint {} | dep {} | bodies {} | clashes {} | float {} | checks {}/{}{skip_part} | {m6_part}",
        digest.status,
        digest.lint_count,
        digest.deprecations,
        digest.bodies,
        digest.clashes,
        digest.floating,
        digest.checks_passed,
        digest.checks_total
    ));
    lines.push(format!("file: {}", digest.file));
    if let Some(sheets) = &digest.sheets {
        lines.push(format!("sheets: {sheets}"));
        for gap in &digest.owed {
            lines.push(format!("  - {gap}"));
        }
    }
    if let Some(facts_line) = format_facts_line(&digest.facts) {
        lines.push(facts_line);
    }
    if !digest.failed.is_empty() {
        lines.push("failures:".to_owned());
        for item in digest.failed.iter().take(MAX_FAILS) {
            lines.push(format!("  - {item}"));
        }
    }
    if !digest.fixes.is_empty() {
        lines.push("fixes:".to_owned());
        for fix in digest.fixes.iter().take(MAX_FIXES) {
            lines.push(format!(
                "  - {}:{} {} -> {}",
                fix.file, fix.line, fix.title, fix.replacement
            ));
        }
    }
    if !digest.lints.is_empty() {
        lines.push("lints:".to_owned());
        for item in digest.lints.iter().take(MAX_LINTS) {
            lines.push(format!("  L{} {}: {}", item.line, item.at, item.message));
        }
    }
    if !digest.headroom.is_empty() {
        lines.push("headroom:".to_owned());
        for row in digest.headroom.iter().take(3) {
            lines.push(format!("  {row}"));
        }
    }
    if let Some(fix) = &digest.next_fix {
        lines.push(format!("next: {fix}"));
    }
    let mut out = String::new();
    for raw_line in lines.into_iter().take(MAX_LINES) {
        let capped = clip_keep_indent(&raw_line, MAX_LINE_CHARS);
        let next_len = out.len() + capped.len() + 1;
        if next_len > MAX_BYTES {
            out.line(format_args!("... (truncated)"));
            break;
        }
        out.line(format_args!("{capped}"));
    }
    out
}

pub(super) fn format_json_capped(mut digest: CheckDigest) -> Result<String, String> {
    let encode = |d: &CheckDigest| -> Result<String, String> {
        let mut body = serde_json::to_string_pretty(d).map_err(|err| format!("{err}\n"))?;
        body.push('\n');
        Ok(body)
    };
    let pretty = encode(&digest)?;
    if pretty.len() <= MAX_BYTES {
        return Ok(pretty);
    }
    loop {
        let mut compact = serde_json::to_string(&digest).map_err(|err| format!("{err}\n"))?;
        compact.push('\n');
        if compact.len() <= MAX_BYTES {
            return Ok(compact);
        }
        digest.truncated = true;
        if !digest.lints.is_empty() {
            digest.lints.pop();
        } else if !digest.headroom.is_empty() {
            digest.headroom.pop();
        } else if !digest.facts.dims.is_empty() {
            digest.facts.dims.pop();
        } else if !digest.owed.is_empty() {
            digest.owed.pop();
        } else if digest.fixes.len() > 1 {
            digest.fixes.pop();
        } else if digest.failed.len() > 1 {
            digest.failed.pop();
        } else {
            return Ok(compact);
        }
    }
}
