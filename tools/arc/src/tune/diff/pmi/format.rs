use std::path::Path;

use arc_mesh::{PmiModel, parse_step_pmi};
use arc_syntax::Lines as _;

use super::{PmiDiffReport, diff_pmi, extract_pmi};
use crate::folder::find;

#[must_use]
pub fn render_pmi_text(report: &PmiDiffReport) -> String {
    let mut out = String::new();
    let status = if report.breaking {
        "BREAKING"
    } else {
        "compatible"
    };
    out.line(format_args!(
        "pmi diff ({status}): {} changes (+{} added, -{} removed, !{} tightened, ~{} loosened, @{} datum_shifted, #{} finish_changed)",
        report.changes.len(),
        report.added,
        report.removed,
        report.tightened,
        report.loosened,
        report.datum_shifted,
        report.finish_changed
    ));
    for ch in &report.changes {
        let tag = if ch.breaking { "[BREAKING]" } else { "[ok]" };
        out.line(format_args!(
            "  {tag} {} {} ({}): {}",
            ch.kind.label(),
            ch.category,
            ch.feature_path,
            ch.detail
        ));
    }
    out
}

pub fn render_pmi_json(report: &PmiDiffReport) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(report).map_err(|err| format!("{err}\n"))?;
    text.push('\n');
    Ok(text)
}

fn is_step_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
}

pub fn load_pmi_path(path: &Path) -> Result<PmiModel, String> {
    if is_step_path(path) {
        let text =
            std::fs::read_to_string(path).map_err(|err| format!("{}: {err}\n", path.display()))?;
        return Ok(parse_step_pmi(&text));
    }
    let path_str = path.to_string_lossy();
    let (design, _) = find::build(&path_str, None)?;
    Ok(extract_pmi(&design))
}

pub fn diff_pmi_paths(old: &Path, new: &Path) -> Result<PmiDiffReport, String> {
    let old_pmi = load_pmi_path(old)?;
    let new_pmi = load_pmi_path(new)?;
    Ok(diff_pmi(&old_pmi, &new_pmi))
}
