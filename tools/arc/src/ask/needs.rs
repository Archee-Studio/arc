pub use arc_rules::{
    NeedEntry, NeedStatus, Origin, SpecReport, SpecScope, VerifyMethod, check_needs,
    check_needs_all, check_needs_scoped,
};

fn push_cell(out: &mut String, text: &str) {
    let mut start = 0;
    for (idx, byte) in text.bytes().enumerate() {
        if matches!(byte, b'|' | b'\r' | b'\n') {
            if let Some(chunk) = text.get(start..idx) {
                out.push_str(chunk);
            }
            if byte == b'|' {
                out.push_str("\\|");
            } else {
                out.push(' ');
            }
            start = idx + 1;
        }
    }
    if let Some(tail) = text.get(start..) {
        out.push_str(tail);
    }
}

#[must_use]
pub fn render_markdown(report: &SpecReport) -> String {
    let cap = 96_usize.saturating_add(report.needs.len().saturating_mul(140));
    let mut out = String::with_capacity(cap);
    out.push_str(
        "| Need | Must hold | Given by | Method | Status |\n| --- | --- | --- | --- | --- |\n",
    );
    for need in &report.needs {
        let given = need.given_by.label();
        let status = need.status.label();
        out.push_str("| ");
        push_cell(&mut out, &need.id);
        out.push_str(" | ");
        push_cell(&mut out, &need.must);
        out.push_str(" | ");
        push_cell(&mut out, &given);
        out.push_str(" | ");
        out.push_str(need.verified_by.as_str());
        out.push_str(" | ");
        push_cell(&mut out, &status);
        out.push_str(" |\n");
    }
    out.push_str("\n## Open\n\n");
    let mut any_open = false;
    for need in report.open_needs() {
        any_open = true;
        let status = need.status.label();
        out.push_str("- **");
        push_cell(&mut out, &need.id);
        out.push_str("** (");
        push_cell(&mut out, &status);
        out.push_str("): ");
        push_cell(&mut out, &need.must);
        out.push('\n');
    }
    if !any_open {
        out.push_str("None.\n");
    }
    out
}
