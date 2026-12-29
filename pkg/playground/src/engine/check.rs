use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::eval::seat_lower::lower_and_solve_seats;
use arc_compiler::eval::{EvalConfig, EvaluatedPart, Value, eval_expr, eval_part};
use arc_kernel::mesh::{check_assembly_clashes, check_motion_clashes, solve_assembly_order};
use arc_compiler::syntax::{File, ItemKind};

use crate::error::PlaygroundError;
use crate::json::{JsonVal, encode_json};
use crate::knobs::MachineKnobSpec;
use crate::scene::extract_scene_from_file;
use crate::scene::fea::compute_stress_summary;

const MOTION_CLASH_STEPS: usize = 17;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckProblem {
    pub at: String,
    pub cause: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckReport {
    pub pass: bool,
    pub problems: Vec<CheckProblem>,
    pub stress: BTreeMap<String, f64>,
}

impl CheckReport {
    pub(crate) fn to_json_string(&self) -> Result<String, PlaygroundError> {
        let mut root = BTreeMap::new();
        let _ = root.insert("pass".to_owned(), JsonVal::Bool(self.pass));
        let probs = self
            .problems
            .iter()
            .map(|p| {
                let mut m = BTreeMap::new();
                let _ = m.insert("at".to_owned(), JsonVal::Str(p.at.clone()));
                let _ = m.insert("cause".to_owned(), JsonVal::Str(p.cause.clone()));
                let _ = m.insert("message".to_owned(), JsonVal::Str(p.message.clone()));
                JsonVal::Obj(m)
            })
            .collect();
        let _ = root.insert("problems".to_owned(), JsonVal::Arr(probs));
        if !self.stress.is_empty() {
            let stress_map = self
                .stress
                .iter()
                .filter(|(_, v)| v.is_finite())
                .map(|(k, v)| (k.clone(), JsonVal::Float(*v)))
                .collect();
            let _ = root.insert("stress".to_owned(), JsonVal::Obj(stress_map));
        }
        encode_json(&JsonVal::Obj(root))
    }
}

pub(crate) fn evaluate_invariants(file: &File, problems: &mut Vec<CheckProblem>) {
    let eval_cfg = EvalConfig {
        fail_on_invariant: false,
        ..EvalConfig::default()
    };
    let has_defaulted_part = file.items.iter().any(|item| {
        matches!(
            &item.kind,
            ItemKind::Part(p) if p.params.iter().all(|param| param.default.is_some())
        )
    });
    let mut seat_roots = Vec::new();
    let mut nested_part_names = BTreeSet::new();
    for item in &file.items {
        match &item.kind {
            ItemKind::Part(part) => {
                if has_defaulted_part && part.params.iter().any(|p| p.default.is_none()) {
                    continue;
                }
                match eval_part(file, &part.name, &[], &eval_cfg) {
                    Ok(evaluated) => {
                        collect_part_problems(&evaluated, problems);
                        if has_seat_records(&evaluated) {
                            collect_child_part_names(&evaluated, &mut nested_part_names);
                            seat_roots.push(evaluated);
                        }
                    }
                    Err(err) => problems.push(CheckProblem {
                        at: part.name.to_ascii_lowercase(),
                        cause: "eval".to_owned(),
                        message: err.to_string(),
                    }),
                }
            }
            ItemKind::Spec(spec_decl) => {
                for (idx, inv) in spec_decl.invariants.iter().enumerate() {
                    match eval_expr(file, &inv.expr, &eval_cfg) {
                        Ok(val) if val.as_bool().ok() == Some(false) => {
                            problems.push(CheckProblem {
                                at: format!("{}.{idx}", spec_decl.name),
                                cause: "spec".to_owned(),
                                message: inv
                                    .message
                                    .clone()
                                    .unwrap_or_else(|| "spec invariant failed".to_owned()),
                            });
                        }
                        Err(err) => problems.push(CheckProblem {
                            at: format!("{}.{idx}", spec_decl.name),
                            cause: "spec".to_owned(),
                            message: err.to_string(),
                        }),
                        Ok(_) => {}
                    }
                }
            }
            _ => {}
        }
    }
    for evaluated in &seat_roots {
        if nested_part_names.contains(&evaluated.part_name) {
            continue;
        }
        match lower_and_solve_seats(evaluated) {
            Ok(solution) => {
                for conflict in solution.conflicts {
                    problems.push(CheckProblem {
                        at: conflict.check_name,
                        cause: "seat".to_owned(),
                        message: conflict.message,
                    });
                }
            }
            Err(err) => problems.push(CheckProblem {
                at: evaluated.path.clone(),
                cause: "seat".to_owned(),
                message: err.to_string(),
            }),
        }
    }
}

pub(crate) fn run_full_geometry_checks(
    spec_id: &str,
    file_label: &str,
    patched: &str,
    file: &File,
    problems: &mut Vec<CheckProblem>,
) -> Result<BTreeMap<String, f64>, PlaygroundError> {
    let scene = extract_scene_from_file(spec_id, file_label, patched, file)?;
    let bodies = scene.to_assembly_bodies();
    if bodies.is_empty() {
        return Ok(BTreeMap::new());
    }
    let clash_report = check_assembly_clashes(&bodies, 0.0)?;
    for clash in clash_report.clashes {
        problems.push(CheckProblem {
            at: format!("{spec_id}.{}", clash.body_a),
            cause: "clash".to_owned(),
            message: format!(
                "{spec_id}.{} and {spec_id}.{} interfere by {:.2} mm",
                clash.body_a,
                clash.body_b,
                clash.penetration_m * 1000.0
            ),
        });
    }
    for dup in clash_report.duplicates {
        problems.push(CheckProblem {
            at: format!("{spec_id}.{}", dup.body_a),
            cause: "duplicate".to_owned(),
            message: format!(
                "{spec_id}.{} duplicates {spec_id}.{}",
                dup.body_a, dup.body_b
            ),
        });
    }
    let steps = scene.sample_motion_steps(MOTION_CLASH_STEPS);
    if !steps.is_empty() {
        let motion_clashes = check_motion_clashes(&bodies, &steps, 0.0)?;
        for mc in motion_clashes {
            problems.push(CheckProblem {
                at: format!("{spec_id}.{}", mc.finding.body_a),
                cause: "clash".to_owned(),
                message: format!(
                    "{spec_id}.{} and {spec_id}.{} clash at {:.1} deg ({:.2} mm)",
                    mc.finding.body_a,
                    mc.finding.body_b,
                    mc.angle_deg,
                    mc.finding.penetration_m * 1000.0
                ),
            });
        }
    }
    let order = solve_assembly_order(&bodies, None)?;
    for blocked in order.blocked {
        problems.push(CheckProblem {
            at: format!("{spec_id}.{blocked}"),
            cause: "assembly".to_owned(),
            message: format!("{spec_id}.{blocked} has no collision-free assembly path"),
        });
    }
    Ok(compute_stress_summary(&scene))
}

pub(crate) fn evaluate_rules(
    spec: &MachineKnobSpec,
    values: &BTreeMap<String, f64>,
) -> Vec<CheckProblem> {
    let mut problems = Vec::new();
    for rule in &spec.rules {
        let Some(knob) = spec.knobs.iter().find(|k| k.input == rule.input) else {
            continue;
        };
        if knob.at.abs() <= f64::EPSILON {
            continue;
        }
        let val = values.get(&rule.input).copied().unwrap_or(knob.at);
        let computed = rule.at * (val / knob.at).powf(rule.power);
        if !computed.is_finite() || computed > rule.most {
            problems.push(CheckProblem {
                at: format!("{}.{}", spec.id, rule.input),
                cause: "rule".to_owned(),
                message: format!(
                    "{}: {:.1} {}, at most {:.1} {}",
                    rule.name, computed, rule.unit, rule.most, rule.unit
                ),
            });
        }
    }
    problems
}

fn collect_part_problems(part: &EvaluatedPart, out: &mut Vec<CheckProblem>) {
    for (idx, inv) in part.invariants.iter().enumerate() {
        if !inv.passed {
            out.push(CheckProblem {
                at: format!("{}.inv_{idx}", part.path),
                cause: "invariant".to_owned(),
                message: inv
                    .message
                    .clone()
                    .unwrap_or_else(|| format!("invariant failed on {}", part.path)),
            });
        }
    }
    for child in part.children.values() {
        collect_part_problems(child, out);
    }
}

fn collect_child_part_names(part: &EvaluatedPart, out: &mut BTreeSet<String>) {
    for (key, child) in &part.children {
        if matches!(
            key.to_ascii_lowercase().as_str(),
            "seat_spec" | "seat" | "datums" | "cad" | "span_checks" | "spans"
        ) || matches!(
            child.part_name.to_ascii_lowercase().as_str(),
            "seat" | "datums" | "spancheck" | "cad"
        ) {
            continue;
        }
        let _ = out.insert(child.part_name.clone());
        collect_child_part_names(child, out);
    }
}

fn has_seat_records(part: &EvaluatedPart) -> bool {
    if part.fields.contains_key("seat_spec")
        || part.fields.contains_key("seat")
        || part.fields.contains_key("anchored_offset")
        || part.fields.contains_key("anchored_offset_m")
        || part.fields.contains_key("datums")
    {
        return true;
    }
    for (key, val) in &part.fields {
        match val {
            Value::PartInstance(rec) if is_span_check_record(rec) => return true,
            Value::List(items)
                if matches!(key.as_str(), "span_checks" | "spans")
                    && items.iter().any(
                        |item| matches!(item, Value::PartInstance(rec) if is_span_check_record(rec)),
                    ) =>
            {
                return true;
            }
            _ => {}
        }
    }
    part.children.values().any(has_seat_records)
}

fn is_span_check_record(rec: &EvaluatedPart) -> bool {
    rec.part_name.eq_ignore_ascii_case("SpanCheck")
        || (rec.fields.contains_key("actual_span") || rec.fields.contains_key("actual_span_m"))
            && ((rec.fields.contains_key("member_a") && rec.fields.contains_key("member_b"))
                || (rec.fields.contains_key("member_a_host")
                    && rec.fields.contains_key("member_b_host")))
}
