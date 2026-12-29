use std::fmt::Write as _;

use arc_kernel::geom::seat_solver::SeatSolution;
use arc_kernel::geom::Transform3;
use arc_cad::mcad::{dummy_box_mesh, skin_to_trimesh};
use arc_kernel::mesh::{
    AssemblyBody, AssemblyOrderReport, ClashFinding, ClashReport, MotionClashFinding, check_assembly_clashes,
    check_motion_clashes, solve_assembly_order,
};
use arc_compiler::syntax::parse;
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::{DriveError, EXIT_FAIL, EXIT_OK};
use crate::files::{pkg_name_from_path, read_utf8};
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::scene::extract_scene_from_source;
use crate::scene::focus_2d::solve_seats_for_source;

#[derive(Debug, Clone, Copy)]
pub(crate) struct VerifyOpts {
    pub fea: bool,
    pub steps: usize,
    pub clearance_mm: f64,
    pub max_bodies: Option<usize>,
}

const NO_BODY: &str = "no solid body in the source";
const NO_CASE: &str = "the design states no load and no support, so there is nothing to solve";

type Loaded = (Vec<AssemblyBody>, Vec<Vec<String>>);

fn under(path: &str, name: &str) -> bool {
    path.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

fn stated(clash: &ClashFinding, shared: &[Vec<String>]) -> bool {
    let at = |group: &[String], path: &str| group.iter().position(|name| under(path, name));
    shared.iter().any(|group| {
        let pair = at(group, &clash.body_a).zip(at(group, &clash.body_b));
        pair.is_some_and(|(a, b)| a != b)
    })
}

fn load_paper_bodies(fs: &dyn Fs, file: &str) -> Result<Loaded, DriveError> {
    let model = crate::sheet::load(fs, file)?;
    let shared = model.shared();
    let mut out = Vec::new();
    for (name, skin) in model.skins()? {
        let mesh = skin_to_trimesh(&name, &skin, 1e-3)?;
        out.push(AssemblyBody {
            name,
            part_type: String::new(),
            mesh,
            pose: Transform3::IDENTITY,
            bends: false,
        });
    }
    Ok((out, shared))
}

pub(crate) struct Geometry {
    pub output: CliOutput,
    pub checks: Vec<(&'static str, Tally)>,
}

#[derive(Clone, Debug)]
pub(crate) enum Tally {
    Passed,
    Failed(String),
    NotRun(String),
}

fn tally(clean: bool) -> Tally {
    if clean { Tally::Passed } else { Tally::Failed(String::new()) }
}

pub(crate) fn check_geometry(
    fs: &dyn Fs,
    file: &str,
    opts: VerifyOpts,
    global: &GlobalOpts,
) -> Result<Geometry, DriveError> {
    let source = read_utf8(fs, file)?;
    let parsed = parse(&source);
    if !parsed.errors.is_empty() {
        let mut errs = String::new();
        for e in &parsed.errors {
            let (line, col) = e.span.line_col(&source);
            let _w = writeln!(&mut errs, "{file}:{line}:{col}: error[PARSE]: {}", e.message);
        }
        let stdout = if global.format == OutputFormat::Json {
            format!(
                "{{\"ok\":false,\"file\":{},\"parse_errors\":{}}}\n",
                json_escape(file),
                parsed.errors.len()
            )
        } else {
            String::new()
        };
        return Ok(Geometry {
            output: CliOutput::fail(EXIT_FAIL, stdout, errs),
            checks: Vec::new(),
        });
    }

    let pkg = pkg_name_from_path(file);
    let fallback_mesh = dummy_box_mesh(&pkg)?;
    let scene = extract_scene_from_source(&pkg, file, &source, &fallback_mesh)?;
    let mut bodies = scene.to_assembly_bodies();
    let mut shared = Vec::new();
    if bodies.is_empty()
        && arc_paper::drawable(&source)
        && let Ok(loaded) = load_paper_bodies(fs, file)
    {
        (bodies, shared) = loaded;
    }
    let tol_m = opts.clearance_mm * 1e-3;

    let mut clash_report: Option<ClashReport> = None;
    let mut allowed: Vec<ClashFinding> = Vec::new();
    let mut motion_clashes: Vec<MotionClashFinding> = Vec::new();
    let mut motion_steps_checked = 0_usize;
    let mut order_report: Option<AssemblyOrderReport> = None;
    let mut failed = false;

    if !bodies.is_empty() {
        let mut report = check_assembly_clashes(&bodies, tol_m)?;
        (allowed, report.clashes) = report
            .clashes
            .into_iter()
            .partition(|clash| stated(clash, &shared));
        if !report.clashes.is_empty() || !report.duplicates.is_empty() {
            failed = true;
        }
        clash_report = Some(report);

        let steps = scene.sample_motion_steps(opts.steps);
        motion_steps_checked = steps.len();
        if !steps.is_empty() {
            motion_clashes = check_motion_clashes(&bodies, &steps, tol_m)?;
            if !motion_clashes.is_empty() {
                failed = true;
            }
        }

        let order = solve_assembly_order(&bodies, opts.max_bodies)?;
        if !order.blocked.is_empty() {
            failed = true;
        }
        order_report = Some(order);
    }

    let strength = opts
        .fea
        .then_some(if bodies.is_empty() { NO_BODY } else { NO_CASE });

    let seat_solution = solve_seats_for_source(&source)?;
    if let Some(ref sol) = seat_solution
        && !sol.pass
    {
        failed = true;
    }

    let view = VerifyReport {
        file,
        ok: !failed,
        body_count: bodies.len(),
        joint_count: scene.kinematics.joints.len(),
        clash: clash_report.as_ref(),
        allowed: &allowed,
        motion_steps: motion_steps_checked,
        motion_clashes: &motion_clashes,
        order: order_report.as_ref(),
        strength,
        seats: seat_solution.as_ref(),
    };

    let no_bodies = || Tally::NotRun("no solid bodies".to_owned());
    let mut checks = vec![
        ("clash", view.clash.map_or_else(no_bodies, |r| tally(r.clashes.is_empty() && r.duplicates.is_empty()))),
        ("assembly order", view.order.map_or_else(no_bodies, |o| tally(o.blocked.is_empty()))),
        (
            "motion",
            if view.motion_steps > 0 {
                tally(view.motion_clashes.is_empty())
            } else {
                Tally::NotRun("no kinematic joints".to_owned())
            },
        ),
    ];
    if let Some(why) = view.strength {
        checks.push(("strength", Tally::NotRun(why.to_owned())));
    }
    if let Some(sol) = view.seats {
        checks.push(("seats", tally(sol.pass)));
    }

    let text = if global.format == OutputFormat::Json {
        render_verify_json(&view)
    } else {
        render_verify_human(&view)
    };
    Ok(Geometry {
        output: CliOutput::fail(if failed { EXIT_FAIL } else { EXIT_OK }, text, String::new()),
        checks,
    })
}

struct VerifyReport<'a> {
    file: &'a str,
    ok: bool,
    body_count: usize,
    joint_count: usize,
    clash: Option<&'a ClashReport>,
    allowed: &'a [ClashFinding],
    motion_steps: usize,
    motion_clashes: &'a [MotionClashFinding],
    order: Option<&'a AssemblyOrderReport>,
    strength: Option<&'static str>,
    seats: Option<&'a SeatSolution>,
}

fn render_verify_human(v: &VerifyReport<'_>) -> String {
    let mut out = format!(
        "verify {}: {} solid body(s), {} joint(s)\n",
        v.file, v.body_count, v.joint_count
    );
    if let Some(rep) = v.clash {
        let _w = writeln!(
            &mut out,
            "  clash: {} interference(s), {} duplicate placement(s), {} stated overlap(s)",
            rep.clashes.len(),
            rep.duplicates.len(),
            v.allowed.len()
        );
        for c in &rep.clashes {
            let _w = writeln!(
                &mut out,
                "    CLASH {} <-> {}: pen={:.3} mm, suggested_move=[{:.3}, {:.3}, {:.3}] mm",
                c.body_a,
                c.body_b,
                c.penetration_m * 1000.0,
                c.suggested_move.x * 1000.0,
                c.suggested_move.y * 1000.0,
                c.suggested_move.z * 1000.0
            );
        }
        for c in v.allowed {
            let _w = writeln!(
                &mut out,
                "    STATED {} <-> {}: depth={:.3} mm",
                c.body_a,
                c.body_b,
                c.penetration_m * 1000.0
            );
        }
        for d in &rep.duplicates {
            let _w = writeln!(
                &mut out,
                "    DUPLICATE {} <-> {}: dt={:.3} mm, drot={:.3} deg",
                d.body_a,
                d.body_b,
                d.translation_delta_m * 1000.0,
                d.rotation_delta_rad.to_degrees()
            );
        }
    } else {
        let _w = writeln!(&mut out, "  clash: not run (no solid bodies)");
    }

    if v.motion_steps > 0 {
        let _w = writeln!(
            &mut out,
            "  motion: {} pose(s) checked, {} clash(es)",
            v.motion_steps,
            v.motion_clashes.len()
        );
        for mc in v.motion_clashes {
            let _w = writeln!(
                &mut out,
                "    MOTION_CLASH {} at {:.2} deg ({}, t={:.3} s): {} <-> {} pen={:.3} mm, suggested_move=[{:.3}, {:.3}, {:.3}] mm",
                mc.label,
                mc.angle_deg,
                mc.step_index,
                mc.time_s,
                mc.finding.body_a,
                mc.finding.body_b,
                mc.finding.penetration_m * 1000.0,
                mc.finding.suggested_move.x * 1000.0,
                mc.finding.suggested_move.y * 1000.0,
                mc.finding.suggested_move.z * 1000.0
            );
        }
    } else {
        let _w = writeln!(&mut out, "  motion: not run (no kinematic joints)");
    }

    if let Some(ord) = v.order {
        let _w = writeln!(
            &mut out,
            "  assembly_order: {} removable, {} blocked, complete={} ({})",
            ord.order.len(),
            ord.blocked.len(),
            ord.complete,
            ord.disclosure
        );
        for step in &ord.order {
            let _w = writeln!(
                &mut out,
                "    step {}: {} dir=[{:.3}, {:.3}, {:.3}]",
                step.step, step.name, step.direction.x, step.direction.y, step.direction.z
            );
        }
        for name in &ord.blocked {
            let _w = writeln!(&mut out, "    BLOCKED: {name}");
        }
    } else {
        let _w = writeln!(&mut out, "  assembly_order: not run (no solid bodies)");
    }

    let _w = writeln!(
        &mut out,
        "  fea: not run ({})",
        v.strength.unwrap_or("pass --fea")
    );

    if let Some(sol) = v.seats {
        let _w = writeln!(
            &mut out,
            "  seats: {} offset(s), {} conflict(s), pass={}",
            sol.solved_offsets_m.len(),
            sol.conflicts.len(),
            sol.pass
        );
        for conflict in &sol.conflicts {
            let _w = writeln!(&mut out, "    SEAT_CONFLICT {}: {}", conflict.check_name, conflict.message);
        }
    }
    out
}

fn json_f64(v: f64) -> String {
    if !v.is_finite() {
        return "null".to_owned();
    }
    let norm = if v == 0.0 { 0.0 } else { v };
    format!("{norm:.6}")
}

fn render_verify_json(v: &VerifyReport<'_>) -> String {
    let clashes_json = v.clash.map_or_else(String::new, |rep| {
        rep.clashes
            .iter()
            .map(|c| {
                format!(
                    "{{\"body_a\":{},\"body_b\":{},\"penetration_mm\":{},\"suggested_move_mm\":[{},{},{}]}}",
                    json_escape(&c.body_a),
                    json_escape(&c.body_b),
                    json_f64(c.penetration_m * 1000.0),
                    json_f64(c.suggested_move.x * 1000.0),
                    json_f64(c.suggested_move.y * 1000.0),
                    json_f64(c.suggested_move.z * 1000.0)
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    });
    let allowed_json = v
        .allowed
        .iter()
        .map(|c| {
            format!(
                "{{\"body_a\":{},\"body_b\":{},\"depth_mm\":{}}}",
                json_escape(&c.body_a),
                json_escape(&c.body_b),
                json_f64(c.penetration_m * 1000.0)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let dups_json = v.clash.map_or_else(String::new, |rep| {
        rep.duplicates
            .iter()
            .map(|d| {
                format!(
                    "{{\"body_a\":{},\"body_b\":{},\"translation_delta_mm\":{},\"rotation_delta_deg\":{}}}",
                    json_escape(&d.body_a),
                    json_escape(&d.body_b),
                    json_f64(d.translation_delta_m * 1000.0),
                    json_f64(d.rotation_delta_rad.to_degrees())
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    });
    let motion_json = v
        .motion_clashes
        .iter()
        .map(|mc| {
            format!(
                "{{\"step_index\":{},\"label\":{},\"time_s\":{},\"angle_deg\":{},\"body_a\":{},\"body_b\":{},\"penetration_mm\":{}}}",
                mc.step_index,
                json_escape(&mc.label),
                json_f64(mc.time_s),
                json_f64(mc.angle_deg),
                json_escape(&mc.finding.body_a),
                json_escape(&mc.finding.body_b),
                json_f64(mc.finding.penetration_m * 1000.0)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let order_json = v.order.map_or_else(
        || "null".to_owned(),
        |ord| {
            let steps = ord
                .order
                .iter()
                .map(|s| {
                    format!(
                        "{{\"step\":{},\"name\":{},\"direction\":[{},{},{}]}}",
                        s.step,
                        json_escape(&s.name),
                        json_f64(s.direction.x),
                        json_f64(s.direction.y),
                        json_f64(s.direction.z)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let blocked = ord
                .blocked
                .iter()
                .map(|b| json_escape(b))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"checked_bodies\":{},\"skipped_bodies\":{},\"complete\":{},\"disclosure\":{},\"order\":[{steps}],\"blocked\":[{blocked}]}}",
                ord.checked_bodies,
                ord.skipped_bodies,
                ord.complete,
                json_escape(&ord.disclosure)
            )
        },
    );
    let fea_json = v.strength.map_or_else(
        || "null".to_owned(),
        |why| format!("{{\"status\":\"not run\",\"reason\":{}}}", json_escape(why)),
    );
    let seats_json = v.seats.map_or_else(
        || "null".to_owned(),
        |sol| {
            let conflicts = sol
                .conflicts
                .iter()
                .map(|c| {
                    format!(
                        "{{\"check_name\":{},\"required_mm\":{},\"actual_mm\":{},\"delta_mm\":{},\"message\":{}}}",
                        json_escape(&c.check_name),
                        json_f64(c.required_m * 1000.0),
                        json_f64(c.actual_m * 1000.0),
                        json_f64(c.delta_m * 1000.0),
                        json_escape(&c.message)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"pass\":{},\"solved_offsets\":{},\"conflicts\":[{conflicts}]}}",
                sol.pass,
                sol.solved_offsets_m.len()
            )
        },
    );
    format!(
        "{{\"ok\":{},\"file\":{},\"bodies\":{},\"joints\":{},\"clashes\":[{clashes_json}],\"stated_overlaps\":[{allowed_json}],\"duplicates\":[{dups_json}],\"motion_steps\":{},\"motion_clashes\":[{motion_json}],\"assembly_order\":{order_json},\"fea\":{fea_json},\"seats\":{seats_json}}}\n",
        v.ok,
        json_escape(v.file),
        v.body_count,
        v.joint_count,
        v.motion_steps
    )
}

#[cfg(test)]
mod tests {
    use super::json_f64;

    #[test]
    fn json_f64_handles_non_finite_and_neg_zero() {
        assert_eq!(json_f64(f64::NAN), "null");
        assert_eq!(json_f64(f64::INFINITY), "null");
        assert_eq!(json_f64(f64::NEG_INFINITY), "null");
        assert_eq!(json_f64(-0.0), "0.000000");
        assert_eq!(json_f64(1.25), "1.250000");
    }
}
