mod parity;

use std::path::{Path, PathBuf};

use arc_design::{
    ContractFinding, ContractSeverity, Design, check_axial_stop_gaps_with_sources,
    check_conservation, check_disassembly_openings, check_hub_clamp, check_joint_visibility,
    check_lifting_points, check_split_line, check_wet_enclosure, discharge_design, infer_effects,
    verify_spec_source,
};
use arc_solid::Body;
use arc_syntax::{Lines as _, MachineFix, Source, parse};
use clap::{Subcommand, ValueEnum};
use serde::Serialize;

use crate::Outcome;
use crate::body::clash::look_in;
use crate::folder::project::{FsStore, LoadedProject, SolveMode};
use crate::show::steps::Yard;
use crate::verify::{Detail, Keep, Policy, Show, verify_with};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum GateLevel {
    #[value(alias = "l0")]
    L0,
    #[value(alias = "l1")]
    L1,
    #[value(alias = "l2")]
    L2,
    #[value(alias = "l3")]
    L3,
    #[value(alias = "l4")]
    L4,
    #[value(alias = "ALL")]
    All,
}

impl GateLevel {
    const fn label(self) -> &'static str {
        match self {
            Self::L0 => "L0",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::L4 => "L4",
            Self::All => "all",
        }
    }
}

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(
        value_enum,
        ignore_case = true,
        help = "Stage gate level: L0, L1, L2, L3, L4, or all"
    )]
    pub(super) level: GateLevel,
    #[arg(help = "A .arcl design file or project folder")]
    pub(super) path: String,
    #[arg(long, help = "Print structured JSON gate report")]
    pub(super) json: bool,
    #[arg(
        long,
        value_name = "FILE",
        help = "Explicit spec.arcl file for L0 checks"
    )]
    pub(super) spec: Option<String>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Explicit dossier/report file for L4 formula parity"
    )]
    pub(super) dossier: Option<String>,
    #[arg(long, help = "Check this part instead of the main one")]
    pub(super) part: Option<String>,
    #[arg(long, value_name = "FILE", help = "Override numeric inputs from JSON")]
    pub(super) params: Option<String>,
    #[arg(long, help = "Additional rule files (.arql)")]
    pub(super) rules: Vec<String>,
}

#[derive(clap::Args)]
pub(super) struct SpecArgs {
    #[command(subcommand)]
    pub(super) cmd: SpecCmd,
}

#[derive(Subcommand)]
pub(super) enum SpecCmd {
    #[command(about = "Check that export seal constants in spec.arcl are bound and checked")]
    Check {
        #[arg(help = "Path to spec.arcl")]
        spec: String,
        #[arg(help = "Path to design .arcl file or folder")]
        design: String,
        #[arg(long, help = "Print structured JSON output")]
        json: bool,
        #[arg(long, help = "Check this part instead of the main one")]
        part: Option<String>,
        #[arg(long, value_name = "FILE", help = "Override numeric inputs from JSON")]
        params: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct GateFinding {
    pub(crate) code: String,
    pub(crate) severity: &'static str,
    pub(crate) part: String,
    pub(crate) message: String,
    pub(crate) fix: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) machine_fix: Option<MachineFix>,
}

impl From<ContractFinding> for GateFinding {
    fn from(finding: ContractFinding) -> Self {
        Self {
            code: finding.kind.as_str().to_owned(),
            severity: match finding.severity {
                ContractSeverity::Error => "error",
                ContractSeverity::Warning => "warning",
            },
            part: finding.part,
            message: finding.message,
            fix: finding.fix,
            machine_fix: finding.machine_fix,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct StageResult {
    pub(crate) level: &'static str,
    pub(crate) title: &'static str,
    pub(crate) pass: bool,
    pub(crate) summary: String,
    pub(crate) findings: Vec<GateFinding>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct GateReport {
    pub(crate) pass: bool,
    pub(crate) requested: &'static str,
    pub(crate) path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) stopped_at: Option<&'static str>,
    pub(crate) stages: Vec<StageResult>,
}

fn entry_file(path: &str) -> Result<String, String> {
    let p = Path::new(path);
    if !p.is_dir() {
        return Ok(path.to_owned());
    }
    for rel in [
        "design/main.arcl",
        "main.arcl",
        "design/asm.arcl",
        "asm.arcl",
    ] {
        let candidate = p.join(rel);
        if candidate.is_file() {
            return Ok(candidate.to_string_lossy().into_owned());
        }
    }
    let entries = std::fs::read_dir(p).map_err(|err| format!("read {}: {err}\n", p.display()))?;
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|ep| {
            ep.extension().and_then(|e| e.to_str()) == Some("arcl")
                && ep.file_name().and_then(|n| n.to_str()) != Some("spec.arcl")
        })
        .collect();
    found.sort();
    if let Some(first) = found.into_iter().next() {
        return Ok(first.to_string_lossy().into_owned());
    }
    Err(format!("no .arcl entry file found in `{path}`\n"))
}

fn build_design(
    path: &str,
    part: Option<&str>,
    params: Option<&str>,
    rules: &[String],
) -> Result<(String, LoadedProject, Design, Vec<Body>), String> {
    let target = entry_file(path)?;
    let store = FsStore;
    let project =
        LoadedProject::load(Path::new(&target), rules, &store).map_err(|err| format!("{err}\n"))?;
    let swaps = match params {
        Some(source) => {
            let library = project
                .library(&target)
                .map_err(|reports| crate::folder::find::shown(&reports))?;
            crate::tune::params::load(&library, part, source)?
        }
        None => Vec::new(),
    };
    let (design, bodies) = project
        .solve(&target, part, &swaps, SolveMode::Full)
        .map_err(|reports| {
            reports
                .iter()
                .map(arc_syntax::Report::show)
                .collect::<Vec<_>>()
                .join("")
        })?;
    Ok((target, project, design, bodies))
}

pub(super) fn design_dir(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    }
}

fn discover_spec(path: &str, explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(given) = explicit {
        return Some(PathBuf::from(given));
    }
    let dir = design_dir(path);
    let mut candidates = vec![dir.join("spec.arcl"), dir.join("design").join("spec.arcl")];
    if let Some(parent) = dir.parent() {
        candidates.push(parent.join("spec.arcl"));
    }
    candidates.into_iter().find(|c| c.is_file())
}

fn eval_l0(
    path: &str,
    design: &Design,
    explicit_spec: Option<&str>,
) -> Result<StageResult, String> {
    let Some(spec_path) = discover_spec(path, explicit_spec) else {
        let own_file = Path::new(path);
        if own_file.is_file()
            && let Ok(text) = std::fs::read_to_string(own_file)
        {
            let source = Source::new(path, text.as_str());
            let (parsed, reports) = parse(&source);
            if reports.is_empty() && parsed.consts.iter().any(|c| c.sealed) {
                let report = verify_spec_source(design, path, &text)?;
                let pass = report.passed();
                return Ok(StageResult {
                    level: "L0",
                    title: "Spec sealed & bound",
                    pass,
                    summary: format!(
                        "{} sealed, {} bound, {} checked (inline)",
                        report.sealed_names.len(),
                        report.bound_names.len(),
                        report.checked_names.len()
                    ),
                    findings: report.findings.into_iter().map(GateFinding::from).collect(),
                });
            }
        }
        return Ok(StageResult {
            level: "L0",
            title: "Spec sealed & bound",
            pass: true,
            summary: "no spec.arcl or top-level seal constants declared".to_owned(),
            findings: Vec::new(),
        });
    };
    let spec_text = std::fs::read_to_string(&spec_path)
        .map_err(|err| format!("read {}: {err}\n", spec_path.display()))?;
    let spec_label = spec_path.to_string_lossy().into_owned();
    let report = verify_spec_source(design, &spec_label, &spec_text)?;
    let pass = report.passed();
    Ok(StageResult {
        level: "L0",
        title: "Spec sealed & bound",
        pass,
        summary: format!(
            "{} sealed, {} bound, {} checked ({spec_label})",
            report.sealed_names.len(),
            report.bound_names.len(),
            report.checked_names.len()
        ),
        findings: report.findings.into_iter().map(GateFinding::from).collect(),
    })
}

fn eval_l1(design: &Design) -> StageResult {
    let mut findings = Vec::new();
    let mut failed_checks = 0_usize;
    for check in &design.checks {
        if !check.pass {
            failed_checks += 1;
            findings.push(GateFinding {
                code: "check_failed".to_owned(),
                severity: "error",
                part: check.path.clone(),
                message: format!("check failed: {} ({})", check.test, check.detail),
                fix: "adjust design parameters or check expression until assertion holds"
                    .to_owned(),
                machine_fix: None,
            });
        }
    }
    let conservation = check_conservation(design);
    findings.extend(conservation.findings.into_iter().map(GateFinding::from));
    let passed_checks = design.checks.len().saturating_sub(failed_checks);
    let pass = findings.iter().all(|f| f.severity != "error");
    StageResult {
        level: "L1",
        title: "Physics & conservation",
        pass,
        summary: format!(
            "{passed_checks}/{} checks passed, {} stages & {} tables checked",
            design.checks.len(),
            conservation.stages_checked,
            conservation.tables_checked
        ),
        findings,
    }
}

fn eval_l2(project: &LoadedProject, design: &Design, bodies: &[Body]) -> StageResult {
    let yard = Yard::new(design, bodies);
    let seen = look_in(design, bodies, &yard);
    let mut findings: Vec<GateFinding> = seen
        .clashes
        .iter()
        .map(|clash| {
            let depth = clash
                .depth_mm
                .map_or_else(|| "unknown".to_owned(), |d| format!("{d:.2} mm"));
            let escape = clash.escape.as_deref().unwrap_or("an open clearance axis");
            GateFinding {
                code: "clash".to_owned(),
                severity: "error",
                part: clash.a.clone(),
                message: format!(
                    "clash between `{}` and `{}` (depth {depth})",
                    clash.a, clash.b
                ),
                fix: format!("shift `{}` or `{}` along {escape}", clash.a, clash.b),
                machine_fix: None,
            }
        })
        .collect();
    let sources: Vec<(String, String)> = project.record().files.into_iter().collect();
    let mut contract_findings = check_axial_stop_gaps_with_sources(design, &sources);
    contract_findings.extend(check_hub_clamp(design));
    contract_findings.extend(check_disassembly_openings(design));
    contract_findings.extend(check_split_line(design));
    contract_findings.extend(check_wet_enclosure(design));
    contract_findings.extend(check_lifting_points(design));
    contract_findings.extend(check_joint_visibility(design));
    findings.extend(contract_findings.into_iter().map(GateFinding::from));
    let pass = findings.iter().all(|f| f.severity != "error");
    StageResult {
        level: "L2",
        title: "Sub-assembly & embodied contracts",
        pass,
        summary: format!(
            "{} clashes, {} contract finding(s)",
            seen.clashes.len(),
            findings.len().saturating_sub(seen.clashes.len())
        ),
        findings,
    }
}

fn eval_l3(
    target: &str,
    part: Option<&str>,
    params: Option<&str>,
    rules: &[String],
    design: &Design,
) -> StageResult {
    let show = Show {
        policy: Policy::default(),
        json: false,
        only: &[],
        detail: Detail::Slim,
    };
    let mut findings = Vec::new();
    let verify_ok = match verify_with(target, rules, part, show, params, Keep::Drop) {
        Ok(verified) => {
            for problem in verified.failed {
                findings.push(GateFinding {
                    code: "verify_failed".to_owned(),
                    severity: "error",
                    part: problem.at,
                    message: problem.message,
                    fix: problem.fix,
                    machine_fix: None,
                });
            }
            verified.pass
        }
        Err(broken) => {
            findings.push(GateFinding {
                code: "verify_error".to_owned(),
                severity: "error",
                part: design.root.path.clone(),
                message: broken.shown().trim().to_owned(),
                fix: "resolve errors reported by `arc verify`".to_owned(),
                machine_fix: None,
            });
            false
        }
    };
    let tags = infer_effects(design);
    let effect_report = discharge_design(&tags, design, &[]);
    let unhandled_count = effect_report.unhandled.len();
    for item in effect_report.unhandled {
        findings.push(GateFinding {
            code: format!("effect_{}", item.effect.as_str()),
            severity: "error",
            part: item.part,
            message: item.message,
            fix: item.fix,
            machine_fix: item.machine_fix,
        });
    }
    let pass = verify_ok && unhandled_count == 0;
    StageResult {
        level: "L3",
        title: "Full assembly & typed effects",
        pass,
        summary: format!(
            "verify {}, {} inferred effects, {} discharged, {unhandled_count} unhandled",
            if verify_ok { "pass" } else { "fail" },
            effect_report.inferred.len(),
            effect_report.discharged.len()
        ),
        findings,
    }
}

fn format_gate_text(report: &GateReport) -> String {
    let mut out = String::new();
    let status = if report.pass { "PASS" } else { "FAIL" };
    out.line(format_args!(
        "gate {} [{status}] {}",
        report.requested, report.path
    ));
    for stage in &report.stages {
        let tag = if stage.pass { "PASS" } else { "FAIL" };
        out.line(format_args!(
            "  {} [{tag}] {} — {}",
            stage.level, stage.title, stage.summary
        ));
        for finding in &stage.findings {
            out.line(format_args!(
                "    - [{}] {}: {}",
                finding.code, finding.part, finding.message
            ));
            out.line(format_args!("      fix: {}", finding.fix));
            if let Some(mfix) = &finding.machine_fix {
                out.line(format_args!("      patch: {}", mfix.replacement));
            }
        }
    }
    if let Some(stopped) = report.stopped_at {
        out.line(format_args!("stopped at {stopped}"));
    }
    out
}

pub(crate) fn run_gate(args: &Args) -> Outcome {
    let (target, project, design, bodies) = build_design(
        &args.path,
        args.part.as_deref(),
        args.params.as_deref(),
        &args.rules,
    )?;
    let levels: &[GateLevel] = match &args.level {
        GateLevel::All => &[
            GateLevel::L0,
            GateLevel::L1,
            GateLevel::L2,
            GateLevel::L3,
            GateLevel::L4,
        ],
        single => std::slice::from_ref(single),
    };
    let mut stages = Vec::new();
    let mut stopped_at = None;
    for &lvl in levels {
        let stage = match lvl {
            GateLevel::L0 => eval_l0(&target, &design, args.spec.as_deref())?,
            GateLevel::L1 => eval_l1(&design),
            GateLevel::L2 => eval_l2(&project, &design, &bodies),
            GateLevel::L3 => eval_l3(
                &target,
                args.part.as_deref(),
                args.params.as_deref(),
                &args.rules,
                &design,
            ),
            GateLevel::L4 => parity::eval_l4(&target, &design, &bodies, args.dossier.as_deref()),
            GateLevel::All => continue,
        };
        let failed = !stage.pass;
        stages.push(stage);
        if failed && args.level == GateLevel::All {
            stopped_at = Some(lvl.label());
            break;
        }
    }
    let pass = stages.iter().all(|s| s.pass);
    let report = GateReport {
        pass,
        requested: args.level.label(),
        path: args.path.clone(),
        stopped_at,
        stages,
    };
    let text = if args.json {
        let mut json = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        json.push('\n');
        json
    } else {
        format_gate_text(&report)
    };
    Ok((text, pass))
}

pub(super) fn run(args: Args) -> Outcome {
    run_gate(&args)
}

pub(super) fn run_spec(args: SpecArgs) -> Outcome {
    match args.cmd {
        SpecCmd::Check {
            spec,
            design,
            json,
            part,
            params,
        } => run_gate(&Args {
            level: GateLevel::L0,
            path: design,
            json,
            spec: Some(spec),
            dossier: None,
            part,
            params,
            rules: Vec::new(),
        }),
    }
}

#[cfg(test)]
#[path = "gate.test.rs"]
mod tests;
