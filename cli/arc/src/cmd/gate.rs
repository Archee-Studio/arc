use std::fmt::Write as _;

use arc_sys::fs::Fs;

use crate::args::{Command, GlobalOpts, next_val};
use crate::cmd::check::cmd_check;
use crate::cmd::verify::{VerifyOpts, cmd_prove, cmd_test, cmd_verify};
use crate::error::{DriveError, EXIT_FAIL, EXIT_OK};
use crate::files::read_utf8;
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::sheet;
use crate::workload::{classify_file_workload, format_workload_summary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateStage {
    Paper,
    Solid,
    Verify,
    All,
}

impl GateStage {
    fn parse(raw: &str) -> Result<Self, DriveError> {
        match raw {
            "paper" => Ok(Self::Paper),
            "solid" => Ok(Self::Solid),
            "verify" => Ok(Self::Verify),
            "all" => Ok(Self::All),
            other => Err(DriveError::Usage(format!(
                "invalid --stage `{other}` (expected paper|solid|verify|all)"
            ))),
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Paper => "paper",
            Self::Solid => "solid",
            Self::Verify => "verify",
            Self::All => "all",
        }
    }

    const fn runs_solid(self) -> bool {
        matches!(self, Self::Solid | Self::Verify | Self::All)
    }

    const fn runs_verify(self) -> bool {
        matches!(self, Self::Verify | Self::All)
    }
}

pub(crate) fn parse_gate(args: &[String]) -> Result<Command, DriveError> {
    let mut file = None;
    let mut stage = "all".to_owned();
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--stage" {
            stage = next_val(args, &mut i, arg)?;
            let _ = GateStage::parse(&stage)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--stage=")
        {
            let _ = GateStage::parse(v)?;
            stage = v.to_owned();
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!(
                "unknown flag `{arg}` for `gate`"
            )));
        } else if file.is_none() {
            file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `gate`"
            )));
        }
        i = i.saturating_add(1);
    }
    let Some(file) = file else {
        return Err(DriveError::Usage(
            "`arc gate` requires a .arcl file path".to_owned(),
        ));
    };
    Ok(Command::Gate { file, stage })
}

struct StageResult {
    name: &'static str,
    ok: bool,
    skipped: bool,
    summary: String,
    json_detail: String,
}

impl StageResult {
    fn skipped(name: &'static str, blocker: &str) -> Self {
        let msg = format!("blocked by {blocker}");
        let detail = format!("{{\"reason\":{}}}", json_escape(&msg));
        Self {
            name,
            ok: false,
            skipped: true,
            summary: msg,
            json_detail: detail,
        }
    }

    fn not_needed(name: &'static str, reason: String) -> Self {
        let detail = format!("{{\"reason\":{}}}", json_escape(&reason));
        Self {
            name,
            ok: true,
            skipped: true,
            summary: reason,
            json_detail: detail,
        }
    }
}

fn json_sub_opts(global: &GlobalOpts) -> GlobalOpts {
    let mut sub = global.clone();
    sub.format = OutputFormat::Json;
    sub.quiet = false;
    sub
}

fn raw_json_or_string(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        trimmed.to_owned()
    } else {
        json_escape(trimmed)
    }
}

fn first_line_or(text: &str, fallback: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn lint_kind_str(kind: arc_paper::Lint2dKind) -> &'static str {
    match kind {
        arc_paper::Lint2dKind::TextOverlap => "text_overlap",
        arc_paper::Lint2dKind::LeaderCrossing => "leader_crossing",
        arc_paper::Lint2dKind::OutOfSheetBounds => "out_of_bounds",
        arc_paper::Lint2dKind::DegenerateLeader => "degenerate_leader",
        arc_paper::Lint2dKind::NonFiniteGeometry => "non_finite_geometry",
    }
}

fn lint_sev_str(sev: arc_paper::Lint2dSeverity) -> &'static str {
    match sev {
        arc_paper::Lint2dSeverity::Error => "error",
        arc_paper::Lint2dSeverity::Warning => "warning",
    }
}

fn json_pt(pt: [f64; 2]) -> String {
    let [x, y] = pt;
    let fx = if x.is_finite() { format!("{x:.3}") } else { "null".to_owned() };
    let fy = if y.is_finite() { format!("{y:.3}") } else { "null".to_owned() };
    format!("[{fx},{fy}]")
}

fn finding_to_json(f: &arc_paper::Lint2dFinding) -> String {
    let shift = f.suggested_shift_mm.map_or_else(|| "null".to_owned(), json_pt);
    format!(
        "{{\"kind\":{},\"severity\":{},\"at_mm\":{},\"message\":{},\"suggested_shift_mm\":{shift}}}",
        json_escape(lint_kind_str(f.kind)),
        json_escape(lint_sev_str(f.severity)),
        json_pt(f.at_mm),
        json_escape(&f.message),
    )
}

fn run_paper_stage(
    fs: &dyn Fs,
    file: &str,
    source: &str,
    global: &GlobalOpts,
    errs: &mut String,
) -> Result<StageResult, DriveError> {
    let is_drawable = arc_paper::drawable(source);
    let check_opts = if global.format == OutputFormat::Json {
        json_sub_opts(global)
    } else {
        let mut sub = global.clone();
        sub.quiet = false;
        sub
    };
    let check_out = cmd_check(fs, &[file.to_owned()], false, false, None, &check_opts)?;
    let check_ok = check_out.exit_code == EXIT_OK;
    if !check_out.stderr.is_empty() {
        errs.push_str(&check_out.stderr);
    }

    let mut sheet_ok = true;
    let mut sheet_note_count = 0_usize;
    let mut sheet_overlap_count = 0_usize;
    let mut text_clashes = 0_usize;
    let mut lint_passed = true;
    let mut lint_text_overlaps = 0_usize;
    let mut lint_leader_crossings = 0_usize;
    let mut lint_out_of_bounds = 0_usize;
    let mut lint_findings: Vec<String> = Vec::new();
    let mut sheet_error: Option<String> = None;
    let mut sheet_notes: Vec<String> = Vec::new();
    if check_ok && is_drawable {
        match sheet::load(fs, file) {
            Ok(model) => {
                let drawing = model.draw();
                let lint = drawing.lint_2d(&arc_paper::Lint2dPolicy::default());
                lint_passed = lint.passed;
                lint_text_overlaps = lint.text_overlaps;
                lint_leader_crossings = lint.leader_crossings;
                lint_out_of_bounds = lint.out_of_bounds;
                let mut non_finite = false;
                for f in &lint.findings {
                    if matches!(f.kind, arc_paper::Lint2dKind::NonFiniteGeometry) {
                        non_finite = true;
                    }
                    lint_findings.push(finding_to_json(f));
                }
                if lint.text_overlaps > 0 || lint.out_of_bounds > 0 || non_finite {
                    sheet_ok = false;
                }
                sheet_note_count = drawing.notes.len();
                for note in drawing.notes {
                    if note.contains("take the same space") {
                        sheet_overlap_count = sheet_overlap_count.saturating_add(1);
                    }
                    if note.contains("runs through the text") {
                        text_clashes = text_clashes.saturating_add(1);
                        sheet_overlap_count = sheet_overlap_count.saturating_add(1);
                    }
                    sheet_notes.push(note);
                }
            }
            Err(err) => {
                sheet_ok = false;
                let msg = err.to_string();
                let _w = writeln!(errs, "{file}: error[PAPER]: {msg}");
                sheet_error = Some(msg);
            }
        }
    }

    let ok = check_ok && sheet_ok;
    let summary = if !check_ok {
        first_line_or(&check_out.stderr, "parse/check/lint failed")
    } else if !sheet_ok {
        sheet_error.as_deref().map_or_else(
            || {
                format!(
                    "2D sheet lint failed ({lint_text_overlaps} text-overlap, {lint_leader_crossings} leader-cross, {lint_out_of_bounds} oob)"
                )
            },
            |e| format!("2D sheet failed: {e}"),
        )
    } else if is_drawable {
        let lint_tag = if lint_passed { "ok" } else { "warn" };
        format!(
            "check ok, 2D sheet ok ({sheet_note_count} note(s), {sheet_overlap_count} overlap(s), {text_clashes} text-clash(es), lint_2d {lint_tag}: {lint_text_overlaps} text-overlap, {lint_leader_crossings} leader-cross, {lint_out_of_bounds} oob)"
        )
    } else {
        "check ok (non-drawable unit)".to_owned()
    };

    let check_json = if global.format == OutputFormat::Json {
        raw_json_or_string(&check_out.stdout)
    } else {
        "null".to_owned()
    };
    let notes_json: Vec<String> = sheet_notes.iter().map(|n| json_escape(n)).collect();
    let sheet_err_json = sheet_error
        .as_deref()
        .map_or_else(|| "null".to_owned(), json_escape);
    let lint_json = format!(
        "{{\"passed\":{lint_passed},\"text_overlaps\":{lint_text_overlaps},\"leader_crossings\":{lint_leader_crossings},\"out_of_bounds\":{lint_out_of_bounds},\"findings\":[{}]}}",
        lint_findings.join(",")
    );
    let json_detail = format!(
        "{{\"check_ok\":{check_ok},\"drawable\":{is_drawable},\"sheet_ok\":{sheet_ok},\"sheet_notes\":{sheet_note_count},\"sheet_overlaps\":{sheet_overlap_count},\"text_clashes\":{text_clashes},\"lint_2d\":{lint_json},\"notes\":[{}],\"sheet_error\":{sheet_err_json},\"check\":{check_json}}}",
        notes_json.join(",")
    );

    Ok(StageResult {
        name: "paper",
        ok,
        skipped: false,
        summary,
        json_detail,
    })
}

fn run_solid_stage(
    fs: &dyn Fs,
    file: &str,
    global: &GlobalOpts,
    errs: &mut String,
) -> Result<StageResult, DriveError> {
    let opts = VerifyOpts {
        fea: false,
        steps: 37,
        clearance_mm: 0.0,
        max_bodies: None,
    };
    let sub = if global.format == OutputFormat::Json {
        json_sub_opts(global)
    } else {
        global.clone()
    };
    let out = cmd_verify(fs, Some(file), opts, &sub)?;
    let ok = out.exit_code == EXIT_OK;
    if !out.stderr.is_empty() {
        errs.push_str(&out.stderr);
    }
    let summary = if global.format == OutputFormat::Json {
        if ok {
            "3D geometry, clash, motion & order ok".to_owned()
        } else {
            "3D clash, motion, order, or seat failure".to_owned()
        }
    } else {
        first_line_or(&out.stdout, if ok { "solid ok" } else { "solid failed" })
    };
    let json_detail = if global.format == OutputFormat::Json {
        raw_json_or_string(&out.stdout)
    } else {
        json_escape(out.stdout.trim())
    };
    Ok(StageResult {
        name: "solid",
        ok,
        skipped: false,
        summary,
        json_detail,
    })
}

fn run_verify_stage(
    fs: &mut dyn Fs,
    file: &str,
    global: &GlobalOpts,
    errs: &mut String,
) -> Result<StageResult, DriveError> {
    let sub = if global.format == OutputFormat::Json {
        json_sub_opts(global)
    } else {
        global.clone()
    };
    let fea_out = cmd_verify(
        fs,
        Some(file),
        VerifyOpts {
            fea: true,
            steps: 37,
            clearance_mm: 0.0,
            max_bodies: None,
        },
        &sub,
    )?;
    let test_out = cmd_test(fs, &[file.to_owned()], None, 0, None, false, &sub)?;
    let prove_out = cmd_prove(fs, Some(file), None, false, &sub)?;

    if !fea_out.stderr.is_empty() {
        errs.push_str(&fea_out.stderr);
    }
    if !test_out.stderr.is_empty() {
        errs.push_str(&test_out.stderr);
    }
    if !prove_out.stderr.is_empty() {
        errs.push_str(&prove_out.stderr);
    }

    let fea_ok = fea_out.exit_code == EXIT_OK;
    let test_ok = test_out.exit_code == EXIT_OK;
    let prove_ok = prove_out.exit_code == EXIT_OK;
    let ok = fea_ok && test_ok && prove_ok;
    let summary = format!(
        "fea={}, test={}, prove={}",
        if fea_ok { "ok" } else { "FAIL" },
        if test_ok { "ok" } else { "FAIL" },
        if prove_ok { "ok" } else { "FAIL" },
    );
    let json_detail = format!(
        "{{\"fea_ok\":{fea_ok},\"test_ok\":{test_ok},\"prove_ok\":{prove_ok},\"fea\":{},\"test\":{},\"prove\":{}}}",
        raw_json_or_string(&fea_out.stdout),
        raw_json_or_string(&test_out.stdout),
        raw_json_or_string(&prove_out.stdout),
    );
    Ok(StageResult {
        name: "verify",
        ok,
        skipped: false,
        summary,
        json_detail,
    })
}

pub fn cmd_gate(
    fs: &mut dyn Fs,
    file: &str,
    stage_raw: &str,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let stage = GateStage::parse(stage_raw)?;
    let source = read_utf8(fs, file)?;
    let workload = classify_file_workload(fs, file)?;
    let workload_summary = format_workload_summary(&workload);
    let skip_3d_4d = stage == GateStage::All && workload.is_pure_2d_or_below();
    let skip_reason = format!(
        "pure {} workload (no 3D/4D bridges active)",
        workload.max_dim.as_str(),
    );
    let mut errs = String::new();
    let mut results = Vec::with_capacity(3);

    let paper = run_paper_stage(fs, file, &source, global, &mut errs)?;
    let paper_ok = paper.ok;
    results.push(paper);

    let mut solid_ok = true;
    if stage.runs_solid() {
        if !paper_ok {
            solid_ok = false;
            results.push(StageResult::skipped(
                "solid",
                "Stage 1 (paper); fix parse, SI-8 check, lint, or sheet errors first",
            ));
        } else if skip_3d_4d {
            results.push(StageResult::not_needed("solid", skip_reason.clone()));
        } else {
            let solid = run_solid_stage(fs, file, global, &mut errs)?;
            solid_ok = solid.ok;
            results.push(solid);
        }
    }

    if stage.runs_verify() {
        if !paper_ok || !solid_ok {
            let blocker = if !paper_ok {
                "Stage 1 (paper); fix paper errors before running simulation/proofs"
            } else {
                "Stage 2 (solid); fix 3D clash/order/seat errors before running simulation/proofs"
            };
            results.push(StageResult::skipped("verify", blocker));
        } else if skip_3d_4d {
            results.push(StageResult::not_needed("verify", skip_reason));
        } else {
            let verify = run_verify_stage(fs, file, global, &mut errs)?;
            results.push(verify);
        }
    }

    let overall_ok = results.iter().all(|r| r.ok);
    let exit_code = if overall_ok { EXIT_OK } else { EXIT_FAIL };

    if global.format == OutputFormat::Json {
        let items: Vec<String> = results
            .iter()
            .map(|r| {
                format!(
                    "{{\"stage\":{},\"ok\":{},\"skipped\":{},\"summary\":{},\"detail\":{}}}",
                    json_escape(r.name),
                    r.ok,
                    r.skipped,
                    json_escape(&r.summary),
                    r.json_detail,
                )
            })
            .collect();
        let json = format!(
            "{{\"ok\":{overall_ok},\"file\":{},\"stage\":{},\"workload\":{},\"workload_dim\":{},\"pure_2d_or_below\":{},\"stages\":[{}]}}\n",
            json_escape(file),
            json_escape(stage.as_str()),
            json_escape(&workload_summary),
            json_escape(workload.max_dim.as_str()),
            workload.is_pure_2d_or_below(),
            items.join(","),
        );
        return Ok(CliOutput::fail(exit_code, json, errs));
    }

    let mut out = format!(
        "gate {file} (stage: {})\n  workload: {workload_summary}\n",
        stage.as_str(),
    );
    for (idx, r) in results.iter().enumerate() {
        let num = idx.saturating_add(1);
        let label = if r.skipped {
            "SKIP"
        } else if r.ok {
            "PASS"
        } else {
            "FAIL"
        };
        let _w = writeln!(&mut out, "  [{label}] Stage {num} {}: {}", r.name, r.summary);
    }
    Ok(CliOutput::fail(exit_code, out, errs))
}

#[cfg(test)]
mod tests {
    use super::GateStage;

    #[test]
    fn gate_stage_order_flags() {
        assert_eq!(GateStage::parse("paper").ok(), Some(GateStage::Paper));
        assert_eq!(GateStage::parse("solid").ok(), Some(GateStage::Solid));
        assert_eq!(GateStage::parse("verify").ok(), Some(GateStage::Verify));
        assert_eq!(GateStage::parse("all").ok(), Some(GateStage::All));
        assert!(GateStage::parse("bad").is_err());
        assert!(!GateStage::Paper.runs_solid());
        assert!(GateStage::Solid.runs_solid());
        assert!(!GateStage::Solid.runs_verify());
        assert!(GateStage::Verify.runs_verify());
        assert!(GateStage::All.runs_verify());
    }
}
