#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3};
use arc_sim::solid::{Answer, Case, Face, Load, Push};

fn bar(length: f64, width: f64, height: f64) -> Leaf {
    let (y, z) = (width / 2.0, height / 2.0);
    let outline = Outline::polygon(&[(-y, -z), (y, -z), (y, z), (-y, z)]);
    Leaf::new("bar", Shape::Extrude { outline, length }, Pose::default())
}

fn end(name: &str, x: f64, body: &Body) -> Face {
    let area = body.bounds().unwrap_or(Box3 { low: V3::default(), high: V3::default() });
    Face { name: name.to_owned(), at: V3::X * x, way: V3::X, radius: None, bounds: area }
}

fn steel(leaves: Vec<Leaf>, length: f64, force: V3) -> Case {
    let body = Body { path: "part".to_owned(), leaves };
    Case {
        supports: vec![end("start", 0.0, &body)],
        bearings: Vec::new(),
        loads: vec![Load { on: vec![end("end", length, &body)], push: Push::Force(force) }],
        body,
        youngs_mpa: 210_000.0,
        poisson: 0.3,
    }
}

fn percent(found: f64, book: f64) -> f64 {
    (found / book - 1.0) * 100.0
}

fn both(case: &Case) -> Result<[Answer; 2], String> {
    let run = |scale| {
        let clock = std::time::Instant::now();
        let answer = case.solve(scale).map_err(|err| err.to_string())?;
        println!(
            "{} elements, {} nodes, quality {:.3}, volume {:.2}, {:?}",
            answer.elements,
            answer.nodes,
            answer.poorest,
            answer.volume_mm3,
            clock.elapsed()
        );
        Ok::<_, String>(answer)
    };
    Ok([run(1.0)?, run(0.6)?])
}

#[test]
fn a_cantilever_agrees_with_the_beam_formula() -> Result<(), String> {
    let (length, width, height, force) = (200.0, 20.0, 30.0, 1000.0);
    let case = steel(vec![bar(length, width, height)], length, V3::Z * -force);
    let second = width * height * height * height / 12.0;
    let stress = force * length * height / 2.0 / second;
    let shear = 210_000.0 / 2.6;
    let bend = force * length * length * length / (3.0 * 210_000.0 * second)
        + 1.2 * force * length / (shear * width * height);
    for answer in both(&case)? {
        let middle = answer
            .points()
            .iter()
            .filter(|(p, ..)| (p.x - length / 2.0).abs() < 1.0 && (p.z - height / 2.0).abs() < 1e-6)
            .map(|(p, found, _)| percent(*found, stress * (length - p.x) / length))
            .fold(0.0, |worst: f64, off| if off.abs() > worst.abs() { off } else { worst });
        let (s, m) = (percent(answer.stress_mpa, stress), percent(answer.moved_mm, bend));
        println!("cantilever: halfway {middle:+.2} %, at the wall {s:+.2} %, movement {m:+.2} %, at {:?}", answer.stress_at);
        assert!(middle.abs() > 0.0 && middle.abs() < 1.0 && s.abs() < 6.0 && m.abs() < 1.0);
    }
    Ok(())
}

#[test]
fn a_plate_with_a_hole_agrees_with_the_handbook() -> Result<(), String> {
    let (length, width, thick, d, force) = (200.0, 50.0, 5.0, 10.0, 10_000.0);
    let hole = Leaf::new(
        "hole",
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (0.0, d / 2.0), (9.0, d / 2.0), (9.0, 0.0)]),
            sweep: TAU,
        },
        Pose::new(V3::new(length / 2.0, 0.0, -4.5), V3::Z, V3::X),
    );
    let case = steel(vec![bar(length, width, thick), hole.hole()], length, V3::X * force);
    let ratio: f64 = d / width;
    #[expect(clippy::approx_constant, reason = "Roark/Peterson stress concentration polynomial coefficient")]
    let rise = 3.0 - 3.14 * ratio + 3.667 * ratio.powi(2) - 1.527 * ratio.powi(3);
    let stress = rise * force / ((width - d) * thick);
    let solid = length * width * thick - TAU / 8.0 * d * d * thick;
    for answer in both(&case)? {
        let s = percent(answer.stress_mpa, stress);
        println!("plate: stress {s:+.2} % at {:?}", answer.stress_at);
        assert!(s.abs() < 3.0 && percent(answer.volume_mm3, solid).abs() < 0.5);
        assert!((answer.stress_at.y.abs() - d / 2.0).abs() < 0.5);
    }
    Ok(())
}

#[test]
fn a_twisted_shaft_agrees_with_the_torsion_formula() -> Result<(), String> {
    let (length, d, torque) = (120.0, 30.0, 500_000.0);
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (0.0, d / 2.0), (length, d / 2.0), (length, 0.0)]),
        sweep: TAU,
    };
    let mut case = steel(vec![Leaf::new("bar", shape, Pose::default())], length, V3::default());
    for load in &mut case.loads {
        load.push = Push::Torque(torque);
    }
    let shear = 16.0 * torque / (TAU / 2.0 * d * d * d);
    let stress = 3.0_f64.sqrt() * shear;
    let turn = shear * length / (210_000.0 / 2.6);
    for answer in both(&case)? {
        let (s, m) = (percent(answer.stress_mpa, stress), percent(answer.moved_mm, turn));
        println!("shaft: stress {s:+.2} %, movement {m:+.2} % at {:?}", answer.stress_at);
        assert!(s.abs() < 3.0 && m.abs() < 1.0);
    }
    Ok(())
}

#[test]
fn a_shaft_on_two_bearings_agrees_with_the_beam_formula() -> Result<(), String> {
    let (seat, arm, hub, d, force) = (10.0, 140.0, 20.0, 30.0, 4000.0);
    let lengths = [seat, arm, hub, arm, seat];
    let names = ["left", "a", "hub", "b", "right"];
    let mut x = 0.0;
    let mut leaves = Vec::new();
    for (name, length) in names.iter().zip(lengths) {
        let shape = Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (0.0, d / 2.0), (length, d / 2.0), (length, 0.0)]),
            sweep: TAU,
        };
        leaves.push(Leaf::new(*name, shape, Pose::shift(V3::X * x)));
        x += length;
    }
    let side = |name: &str| {
        let leaf = leaves.iter().find(|leaf| leaf.path == name);
        leaf.map(|leaf| Face {
            name: name.to_owned(),
            at: leaf.pose.at,
            way: V3::X,
            radius: Some(d / 2.0),
            bounds: leaf.bounds,
        })
        .ok_or("no such seat")
    };
    let mut case = Case {
        supports: Vec::new(),
        bearings: vec![side("left")?, side("right")?],
        loads: vec![Load { on: vec![side("hub")?], push: Push::Force(V3::Z * -force) }],
        body: Body { path: "shaft".to_owned(), leaves: leaves.clone() },
        youngs_mpa: 210_000.0,
        poisson: 0.3,
    };
    let span = seat + arm + hub + arm;
    let second = TAU / 128.0 * d * d * d * d;
    let stress = (force * span / 4.0 - force * hub / 8.0) * d / 2.0 / second;
    let area = TAU / 8.0 * d * d;
    let bend = force * span * span * span / (48.0 * 210_000.0 * second)
        + force * span / (4.0 * 0.886 * (210_000.0 / 2.6) * area);
    for answer in both(&case)? {
        let (s, m) = (percent(answer.stress_mpa, stress), percent(answer.moved_mm, bend));
        println!("bearings: stress {s:+.2} %, movement {m:+.2} % at {:?}", answer.stress_at);
        assert!(s.abs() < 3.0 && m.abs() < 2.0);
    }
    case.loads.push(Load { on: vec![side("hub")?], push: Push::Torque(1000.0) });
    let loose = case.solve(1.0).err().map(|err| err.to_string());
    assert!(loose.is_some_and(|why| why.contains("turn the part in its bearings")));
    Ok(())
}
