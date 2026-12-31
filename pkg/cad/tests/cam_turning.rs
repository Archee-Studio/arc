#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::fs;

use arc_cad::cam::CamError;
use arc_cad::cam::turn::{
    Lathe, Metal, TurnJob, TurnMove, TurnOptions, TurnPlan, bore_job, check_turning, emit_lathe,
    plan_turning, shaft_jobs,
};
use arc_kernel::solid::{Pose, V3};
use arc_machine::{Machine, machine};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
const OPTIONS: TurnOptions = TurnOptions {
    lathe: Lathe { max_rpm: 2500.0, power_kw: 15.0, efficiency: 0.8 },
    allowance_mm: 0.5,
    face_mm: 2.0,
    skin_mm: 2.5,
    ra_um: Some(3.2),
    seat_ra_um: Some(0.8),
};

type Failure = Box<dyn std::error::Error>;

fn made(file: &str, (old, new): (&str, &str)) -> Result<Machine, Failure> {
    let read = |name: &str| {
        let text = fs::read_to_string(format!("{DATA}{name}")).ok()?;
        Some(text.replace(old, new))
    };
    Ok(machine(file, &read, None)?)
}

fn words(code: &str) -> Vec<(f64, f64)> {
    let word = |line: &str, letter: char| {
        line.split(' ').find_map(|word| word.strip_prefix(letter)?.parse::<f64>().ok())
    };
    code.lines()
        .filter(|line| !line.starts_with("G75 "))
        .filter_map(|line| Some((word(line, 'X')?, word(line, 'Z')?)))
        .collect()
}

fn says_what_was_checked(plan: &TurnPlan, code: &str) {
    let sign = plan.side.sign();
    let moves = plan.ops.iter().flat_map(|op| op.moves.iter().map(|step| (op.tool, step.to())));
    let written = words(code);
    assert_eq!(written.len(), moves.clone().count());
    for ((x, z), (tool, (u, h))) in written.into_iter().zip(moves) {
        assert!((sign * x / 2.0 + tool.nose_mm - h).abs() < 6e-4, "X{x} for {h}");
        assert!((-z - tool.nose_mm - u).abs() < 6e-4, "Z{z} for {u}");
    }
}

fn first_job(machine: &Machine) -> Result<TurnJob<'_>, Failure> {
    let jobs = shaft_jobs(machine, "output_shaft", &OPTIONS)?;
    Ok(jobs.into_iter().next().ok_or("no job")?)
}

#[test]
fn a_coaxial_output_shaft_is_turned_from_bar_in_two_settings() -> Result<(), Failure> {
    let shaft = made("output_shaft.arcl", ("", ""))?;
    let jobs = shaft_jobs(&shaft, "output_shaft", &OPTIONS)?;
    assert_eq!(jobs.len(), 2);
    let mut seats = Vec::new();
    for job in &jobs {
        assert!((job.stock_radius - 52.5).abs() < 1e-9);
        let plan = plan_turning(job)?;
        let check = check_turning(&plan, job)?;
        assert!(check.hollow.is_empty());
        assert_eq!(check.corners.iter().filter(|left| left.most_mm > 0.2).count(), 2 + usize::from(plan.name.ends_with('1')));
        let code = emit_lathe(&plan, 10_000.0)?;
        for op in &plan.ops {
                assert!(op.cut.power_kw <= OPTIONS.lathe.power_kw);
        }
        for face in &plan.surfaces {
                assert!(face.asked_um.is_some_and(|asked| face.ra_um <= asked + 1e-9));
        }
        says_what_was_checked(&plan, &code.gcode);
        assert!(code.gcode.contains("G03 ") && !code.gcode.contains("G02 "));
        assert!(code.gcode.contains("G96 S240 M03") && code.gcode.contains("G50 S2500"));
        seats.extend(plan.surfaces.iter().map(|face| (face.diameter * 1e4).round() / 1e4));
    }
    assert_eq!(seats.first(), Some(&85.014));
    assert!(seats.contains(&95.014) && seats.contains(&80.0115) && seats.contains(&81.5));
    Ok(())
}

#[test]
fn the_check_finds_a_cut_into_the_shaft_and_metal_left_on_it() -> Result<(), Failure> {
    let shaft = made("output_shaft.arcl", ("", ""))?;
    let job = first_job(&shaft)?;
    let good = plan_turning(&job)?;
    let shifted = |by: f64| {
        let mut plan = good.clone();
        for step in plan.ops.iter_mut().skip(1).flat_map(|op| op.moves.iter_mut()) {
            match step {
                TurnMove::Rapid { to } | TurnMove::Line { to, .. } => to.1 += by,
                TurnMove::Arc { to, center, .. } => {
                    to.1 += by;
                    center.1 += by;
                }
            }
        }
        check_turning(&plan, &job)
    };
    assert!(matches!(shifted(-0.02), Err(CamError::CutIntoPart { .. })));
    assert!(matches!(shifted(0.02), Err(CamError::MaterialLeft { .. })));
    let mut plan = good.clone();
    let _gone = plan.ops.remove(0);
    for step in plan.ops.iter_mut().flat_map(|op| op.moves.iter_mut()) {
        *step = TurnMove::Rapid { to: step.to() };
    }
    assert!(matches!(check_turning(&plan, &job), Err(CamError::RapidThroughStock { .. })));
    Ok(())
}

#[test]
fn a_bearing_seat_is_bored_to_the_middle_of_its_limits() -> Result<(), Failure> {
    let housing = made("bearing_housing.arcl", ("", ""))?;
    let part = housing.parts().into_iter().next().ok_or("no part")?;
    let front = Pose::new(part.pose.at, part.pose.turn(V3::new(1.0, 0.0, 0.0)), part.pose.turn(V3::new(0.0, 1.0, 0.0)));
    let options = TurnOptions { seat_ra_um: Some(1.6), ..OPTIONS };
    let job = bore_job(&housing, &["bearing_housing"], front, 60.0, 55.0, &options)?;
    let plan = plan_turning(&job)?;
    assert_eq!(check_turning(&plan, &job)?.corners.len(), 1);
    let code = emit_lathe(&plan, 10_000.0)?;
    says_what_was_checked(&plan, &code.gcode);
    assert!(code.gcode.contains("G02 ") && !code.gcode.contains("G03 "));
    let seat = plan.surfaces.first().ok_or("no surface")?;
    assert!((seat.diameter - 150.02).abs() < 1e-6);
    assert!(seat.ra_um <= 1.6);
    assert!(bore_job(&housing, &["bearing_housing"], front, 60.0, 12.0, &options)
        .and_then(|job| plan_turning(&job))
        .is_err());
    Ok(())
}

#[test]
fn what_nobody_knows_is_refused() -> Result<(), Failure> {
    let odd = made("output_shaft.arcl", ("\"C45\"", "\"Stellite 6\""))?;
    let said = shaft_jobs(&odd, "output_shaft", &OPTIONS).err();
    assert!(matches!(said, Some(CamError::NoCuttingData { .. })));
    let shaft = made("output_shaft.arcl", ("", ""))?;
    let mirror = TurnOptions { seat_ra_um: Some(0.1), ..OPTIONS };
    let jobs = shaft_jobs(&shaft, "output_shaft", &mirror)?;
    let said = jobs.first().map(plan_turning);
    assert!(matches!(said, Some(Err(CamError::TooSmooth { .. }))));
    let gear = made("output_shaft.arcl", ("material = \"C45\"", "material = \"C45\"\n    kind = \"toothed\""))?;
    let said = shaft_jobs(&gear, "output_shaft", &OPTIONS).err();
    assert!(matches!(said, Some(CamError::Teeth { .. })));
    assert_eq!(Metal::of("GX 15-32")?.name, "Grey cast iron");
    assert!(Metal::of("C450").is_err());
    Ok(())
}
