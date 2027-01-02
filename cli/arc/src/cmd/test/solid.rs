use std::fmt::Write as _;

use arc_kernel::geom::seat_solver::SeatSolution;
use arc_kernel::solid::V3;
use arc_machine::{Clashes, MachineError, Motion, Node, Solids};
use arc_sim::kinematics::LoopReport;
use arc_sim::solid::{Found, Strength, strengths};
use arc_kernel::mesh::{AssemblyOrderReport, ExtractionStep};
use arc_compiler::check::stands_alone;
use arc_compiler::syntax::parse;
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::{DriveError, EXIT_FAIL, EXIT_OK};
use crate::files::read_utf8;
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::scene::focus_2d::solve_seats_for_source;

#[path = "kinematics.rs"]
mod kinematics;

#[derive(Debug, Clone, Copy)]
pub(crate) struct SolidOpts {
    pub fea: bool,
    pub clearance_mm: f64,
    pub max_bodies: Option<usize>,
}

const NO_BODY: &str = "no solid bodies: this file only holds numbers; test the file that builds the machine";
const NOT_PLACED: &str = "the design cannot be placed";
const NO_MOTION: &str = "no gear meshes";
const NO_CASE: &str = "the design states no load and no support; write `sim = Sim { ... }` in the part";

#[derive(Default)]
struct Loaded {
    solids: Solids,
    root: Option<Node>,
    missing: String,
    wrong: bool,
    strength: Vec<Strength>,
    motion: Option<Motion>,
    kinematics: Option<LoopReport>,
}

fn load_bodies(fs: &dyn Fs, file: &str, source: &str, fea: bool) -> Result<Loaded, DriveError> {
    let machine = match crate::sheet::machine(fs, file) {
        Ok(machine) => machine,
        Err(DriveError::Machine(why)) => {
            let (missing, wrong) = match why {
                MachineError::Empty(_) => (NO_BODY.to_owned(), false),
                other => (other.to_string().replace('\n', "; "), stands_alone(file, source)),
            };
            return Ok(Loaded { missing, wrong, ..Loaded::default() });
        }
        Err(other) => return Err(other),
    };
    let strength = if fea { strengths(&machine) } else { Vec::new() };
    let kin = kinematics::analyze(&machine);
    Ok(Loaded {
        solids: machine.design.solids(&machine.bodies)?,
        root: Some(machine.design.root),
        missing: String::new(),
        wrong: false,
        strength,
        motion: Some(machine.motion),
        kinematics: kin,
    })
}

pub(crate) struct Geometry {
    pub output: CliOutput,
    pub checks: Vec<(&'static str, Tally)>,
    pub fea: Vec<Strength>,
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
    opts: SolidOpts,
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
            fea: Vec::new(),
        });
    }

    let Loaded { solids, root, missing, wrong, strength: strength_all, motion, kinematics } = load_bodies(fs, file, &source, opts.fea)?;
    let mut clash: Option<Clashes> = None;
    let mut order: Option<AssemblyOrderReport> = None;
    let mut failed = wrong;

    if !solids.bodies.is_empty() {
        let found = solids.clashes(opts.clearance_mm)?;
        failed |= !found.met.is_empty() || !found.twins.is_empty();
        clash = Some(found);
        let found = solids.order(opts.max_bodies)?;
        failed |= !found.blocked.is_empty();
        order = Some(found);
    }

    let strength = match strength_all.as_slice() {
        [] if !opts.fea => Err("pass --fea"),
        [] if solids.bodies.is_empty() => Err(missing.as_str()),
        [] => Err(NO_CASE),
        found => Ok(found),
    };
    let judged: Vec<Tally> = strength.unwrap_or_default().iter().map(judge).collect();
    failed |= judged.iter().any(|tally| matches!(tally, Tally::Failed(_)));

    if motion.as_ref().is_some_and(|m| !m.faults.is_empty()) || kinematics::failed(kinematics.as_ref()) {
        failed = true;
    }

    let seat_solution = solve_seats_for_source(&source)?;
    if let Some(ref sol) = seat_solution
        && !sol.pass
    {
        failed = true;
    }

    let view = SolidReport {
        file,
        ok: !failed,
        body_count: solids.bodies.len(),
        missing: &missing,
        clash: clash.as_ref(),
        root: root.as_ref(),
        order: order.as_ref(),
        motion: motion.as_ref(),
        kinematics: kinematics.as_ref(),
        strength,
        seats: seat_solution.as_ref(),
        fea: opts.fea,
    };

    let no_bodies = || Tally::NotRun(if wrong { NOT_PLACED.to_owned() } else { missing.clone() });
    let placed = wrong.then(|| ("design", Tally::Failed(missing.clone())));
    let mut checks = Vec::from_iter(placed);
    checks.extend([
        ("clash", view.clash.map_or_else(no_bodies, |r| tally(r.met.is_empty() && r.twins.is_empty()))),
        ("assembly order", view.order.map_or_else(no_bodies, |o| tally(o.blocked.is_empty()))),
        ("motion", kinematics::judge(view.motion, view.kinematics, NO_MOTION, &no_bodies)),
    ]);
    match strength {
        Err(why) if opts.fea => checks.push(("strength", Tally::NotRun(why.to_owned()))),
        _ => checks.extend(judged.into_iter().map(|tally| ("strength", tally))),
    }
    if let Some(sol) = view.seats {
        checks.push(("seats", tally(sol.pass)));
    }

    let text = if global.format == OutputFormat::Json {
        render_json(&view)
    } else {
        render_human(&view)
    };
    Ok(Geometry {
        output: CliOutput::fail(if failed { EXIT_FAIL } else { EXIT_OK }, text, String::new()),
        checks,
        fea: strength_all,
    })
}

fn max_eq(m: &Motion) -> (f64, f64) {
    m.turning.iter().fold((0.0, 0.0), |(f, t), s| (f.max(s.force_error), t.max(s.moment_error)))
}

fn judge(each: &Strength) -> Tally {
    match &each.found {
        Err(why) => Tally::NotRun(format!("{}: {why}", each.part)),
        Ok(found) => match found.doubt() {
            Some(why) => Tally::NotRun(format!("{}: {why}", each.part)),
            None if found.reserve() < 1.0 => Tally::Failed(format!(
                "{}: {:.0} MPa is over the limit of {:.0} MPa",
                each.part, found.fine.stress_mpa, found.limit_mpa
            )),
            None => Tally::Passed,
        },
    }
}

fn say_strength(part: &str, found: &Found) -> String {
    let fine = &found.fine;
    let (at, to) = (fine.stress_at, fine.moved_at);
    let mut out = format!(
        "  fea {part}: greatest stress {:.1} MPa on {} at [{:.1}, {:.1}, {:.1}] mm\n    greatest movement {:.4} mm at [{:.1}, {:.1}, {:.1}] mm\n    reserve {:.2} against {:.0} MPa, where {} yields\n    {} elements; {} elements give a stress {:+.1} % away\n",
        fine.stress_mpa,
        if found.on.is_empty() { "the inside".to_owned() } else { found.on.join(" and ") },
        at.x,
        at.y,
        at.z,
        fine.moved_mm,
        to.x,
        to.y,
        to.z,
        found.reserve(),
        found.limit_mpa,
        found.material,
        fine.elements,
        found.coarse.elements,
        (found.coarse.stress_mpa / fine.stress_mpa - 1.0) * 100.0,
    );
    if let Some(why) = found.doubt() {
        let _w = writeln!(&mut out, "    not settled: {why}");
    }
    out
}

fn strength_json(each: &Strength) -> String {
    let part = json_escape(&each.part);
    let found = match &each.found {
        Ok(found) => found,
        Err(why) => return format!("{{\"part\":{part},\"status\":\"not run\",\"reason\":{}}}", json_escape(why)),
    };
    let (status, why) = match judge(each) {
        Tally::Passed => ("ok", String::new()),
        Tally::Failed(why) => ("fail", why),
        Tally::NotRun(why) => ("not run", why),
    };
    let place = |p: V3| format!("[{},{},{}]", json_f64(p.x), json_f64(p.y), json_f64(p.z));
    let on = found.on.iter().map(|path| json_escape(path)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"part\":{part},\"status\":\"{status}\",\"reason\":{},\"stress_mpa\":{},\"stress_at_mm\":{},\"on\":[{on}],\"moved_mm\":{},\"moved_at_mm\":{},\"limit_mpa\":{},\"material\":{},\"reserve\":{},\"elements\":[{},{}],\"mesh_change_percent\":{}}}",
        json_escape(&why),
        json_f64(found.fine.stress_mpa),
        place(found.fine.stress_at),
        json_f64(found.fine.moved_mm),
        place(found.fine.moved_at),
        json_f64(found.limit_mpa),
        json_escape(found.material),
        json_f64(found.reserve()),
        found.coarse.elements,
        found.fine.elements,
        json_f64(found.apart()),
    )
}

struct SolidReport<'a> {
    file: &'a str,
    ok: bool,
    body_count: usize,
    missing: &'a str,
    clash: Option<&'a Clashes>,
    root: Option<&'a Node>,
    order: Option<&'a AssemblyOrderReport>,
    motion: Option<&'a Motion>,
    kinematics: Option<&'a LoopReport>,
    strength: Result<&'a [Strength], &'a str>,
    seats: Option<&'a SeatSolution>,
    fea: bool,
}

fn along(step: &ExtractionStep) -> String {
    let mut out = String::new();
    if !step.with.is_empty() {
        let _w = write!(&mut out, " with {}", step.with.join(", "));
    }
    for (way, long) in &step.first {
        let _w = write!(&mut out, " by {:.1} mm along [{:.3}, {:.3}, {:.3}], then", long * 1000.0, way.x, way.y, way.z);
    }
    out
}

fn render_human(v: &SolidReport<'_>) -> String {
    let mut out = format!("solid {}: {} solid body(s)\n", v.file, v.body_count);
    if let Some(rep) = v.clash {
        let _w = writeln!(
            &mut out,
            "  clash: {} interference(s), {} duplicate placement(s), {} stated overlap(s)",
            rep.met.len(),
            rep.twins.len(),
            rep.stated.len()
        );
        for c in &rep.met {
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
            if let Some(hint) = v.root.and_then(|root| root.mesh_hint(&c.body_a, &c.body_b)) {
                let _w = writeln!(&mut out, "      {hint}");
            }
        }
        for c in &rep.stated {
            let _w = writeln!(
                &mut out,
                "    STATED {} <-> {}: depth={:.3} mm",
                c.body_a,
                c.body_b,
                c.penetration_m * 1000.0
            );
        }
        for d in &rep.twins {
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
        let _w = writeln!(&mut out, "  clash: not run ({})", v.missing);
    }

    match v.motion {
        None => { let _w = writeln!(&mut out, "  motion: not run ({})", v.missing); }
        Some(m) if m.faults.is_empty() && m.pairs.is_empty() => match v.kinematics {
            Some(r) if !r.mechanisms.is_empty() => kinematics::render_human(r, &mut out),
            _ => { let _w = writeln!(&mut out, "  motion: not run ({NO_MOTION})"); }
        },
        Some(m) if m.faults.is_empty() && m.swept_checks == 0 => { let _w = writeln!(&mut out, "  motion: not run (no swept gear checks ran)"); }
        Some(m) => {
            let (fe, me) = max_eq(m);
            let _w = writeln!(&mut out, "  motion: {} pair(s), {} shaft(s), {} swept check(s), {} fault(s), max_eq=({fe:.1e} N, {me:.1e} Nm)", m.pairs.len(), m.turning.len(), m.swept_checks, m.faults.len());
            for f in &m.faults { let _w = writeln!(&mut out, "    MOTION_FAULT: {f}"); }
        }
    }

    if let Some(ord) = v.order {
        let _w = writeln!(
            &mut out,
            "  assembly_order: {} removable, {} blocked, complete={} ({})",
            ord.checked_bodies.saturating_sub(ord.blocked.len()),
            ord.blocked.len(),
            ord.complete,
            ord.disclosure
        );
        for step in &ord.order {
            let _w = writeln!(
                &mut out,
                "    step {}: {}{} dir=[{:.3}, {:.3}, {:.3}]",
                step.step, step.name, along(step), step.direction.x, step.direction.y, step.direction.z
            );
        }
        for name in &ord.blocked {
            let _w = writeln!(&mut out, "    BLOCKED: {name}");
        }
    } else {
        let _w = writeln!(&mut out, "  assembly_order: not run ({})", v.missing);
    }

    match v.strength {
        Err(why) => {
            let _w = writeln!(&mut out, "  fea: not run ({why})");
        }
        Ok(all) => {
            for each in all {
                match &each.found {
                    Ok(found) => out.push_str(&say_strength(&each.part, found)),
                    Err(why) => {
                        let _w = writeln!(&mut out, "  fea {}: not run ({why})", each.part);
                    }
                }
            }
        }
    }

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

fn render_json(v: &SolidReport<'_>) -> String {
    let clashes_json = v.clash.map_or_else(String::new, |rep| {
        rep.met.iter().map(|c| format!("{{\"body_a\":{},\"body_b\":{},\"penetration_mm\":{},\"suggested_move_mm\":[{},{},{}]}}", json_escape(&c.body_a), json_escape(&c.body_b), json_f64(c.penetration_m * 1000.0), json_f64(c.suggested_move.x * 1000.0), json_f64(c.suggested_move.y * 1000.0), json_f64(c.suggested_move.z * 1000.0))).collect::<Vec<_>>().join(",")
    });
    let allowed_json = v.clash.iter().flat_map(|rep| &rep.stated).map(|c| format!("{{\"body_a\":{},\"body_b\":{},\"depth_mm\":{}}}", json_escape(&c.body_a), json_escape(&c.body_b), json_f64(c.penetration_m * 1000.0))).collect::<Vec<_>>().join(",");
    let dups_json = v.clash.map_or_else(String::new, |rep| {
        rep.twins.iter().map(|d| format!("{{\"body_a\":{},\"body_b\":{},\"translation_delta_mm\":{},\"rotation_delta_deg\":{}}}", json_escape(&d.body_a), json_escape(&d.body_b), json_f64(d.translation_delta_m * 1000.0), json_f64(d.rotation_delta_rad.to_degrees()))).collect::<Vec<_>>().join(",")
    });
    let order_json = v.order.map_or_else(
        || "null".to_owned(),
        |ord| {
            let steps = ord
                .order
                .iter()
                .map(|s| {
                    format!(
                        "{{\"step\":{},\"name\":{},\"with\":[{}],\"first\":[{}],\"direction\":[{},{},{}]}}",
                        s.step,
                        json_escape(&s.name),
                        s.with.iter().map(|name| json_escape(name)).collect::<Vec<_>>().join(","),
                        s.first.iter().map(|(way, long)| {
                            format!("{{\"direction\":[{},{},{}],\"by_mm\":{}}}", json_f64(way.x), json_f64(way.y), json_f64(way.z), json_f64(long * 1000.0))
                        }).collect::<Vec<_>>().join(","),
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
    let fea_json = match v.strength {
        Ok(all) => format!("[{}]", all.iter().map(strength_json).collect::<Vec<_>>().join(",")),
        Err(_) if !v.fea => "null".to_owned(),
        Err(why) => format!("{{\"status\":\"not run\",\"reason\":{}}}", json_escape(why)),
    };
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
    let motion_json = v.motion.map_or_else(|| "null".to_owned(), |m| {
        if m.faults.is_empty() && m.pairs.is_empty()
            && let Some(r) = v.kinematics.filter(|r| !r.mechanisms.is_empty())
        {
            return kinematics::render_json(r, &json_escape, &json_f64);
        }
        let (fe, me) = max_eq(m);
        let faults = m.faults.iter().map(|f| json_escape(f)).collect::<Vec<_>>().join(",");
        format!("{{\"pairs\":{},\"shafts\":{},\"swept_checks\":{},\"max_force_error\":{},\"max_moment_error\":{},\"faults\":[{faults}]}}", m.pairs.len(), m.turning.len(), m.swept_checks, json_f64(fe), json_f64(me))
    });
    format!(
        "{{\"ok\":{},\"file\":{},\"bodies\":{},\"clashes\":[{clashes_json}],\"stated_overlaps\":[{allowed_json}],\"duplicates\":[{dups_json}],\"motion\":{motion_json},\"assembly_order\":{order_json},\"fea\":{fea_json},\"seats\":{seats_json}}}\n",
        v.ok,
        json_escape(v.file),
        v.body_count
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
