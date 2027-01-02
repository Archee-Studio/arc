use arc_compiler::air::SemVer;
use arc_compiler::check::compile_unit;
use arc_compiler::link::{WorkspacePolicy, link_machine};
use arc_kernel::solid::{V3, slice};
use arc_machine::{Machine, machine};

const MANIFOLD_SRC: &str = r#"use std.mcad.shape.{block, sweep, loft}

part Housing() {
    name = "Junction housing"
    material = "Al 6061-T6"
    shell_body = shell(block(length: 60 mm, width: 40 mm, height: 30 mm), thickness: 4 mm, open: ["top"])
}

part Nozzle() {
    name = "Diffuser transition nozzle"
    material = "Al 6061-T6"
    body = loft(
        sections: [
            [[80 mm, -20 mm, -20 mm], [80 mm, 20 mm, -20 mm], [80 mm, 20 mm, 20 mm], [80 mm, -20 mm, 20 mm]],
            [[130 mm, -10 mm, -10 mm], [130 mm, 10 mm, -10 mm], [130 mm, 10 mm, 10 mm], [130 mm, -10 mm, 10 mm]]
        ],
        steps: 4,
        smooth: false
    )
}

part Duct() {
    name = "Coolant duct"
    material = "Al 6061-T6"
    body = sweep(
        path: [[0 mm, 60 mm, 0 mm], [60 mm, 60 mm, 0 mm], [60 mm, 100 mm, 0 mm]],
        bend: 15 mm,
        outline: [[-10 mm, -6 mm], [10 mm, -6 mm], [10 mm, 6 mm], [-10 mm, 6 mm]],
        holes: [[[-7 mm, -3 mm], [7 mm, -3 mm], [7 mm, 3 mm], [-7 mm, 3 mm]]],
        twist: 0 deg,
        scale: 1
    )
}

pub part Manifold() {
    name = "Coolant manifold assembly"
    housing = Housing()
    nozzle = Nozzle()
    duct = Duct()
    join housing, nozzle, duct
}
"#;

fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg()) }
}

#[test]
fn shell_loft_and_general_sweep_work_end_to_end() -> Result<(), String> {
    let made = machine("manifold.arcl", &|_| Some(MANIFOLD_SRC.to_owned()), None)
        .map_err(|err| err.to_string())?;
    let unit = compile_unit(
        "manifold",
        SemVer::new(0, 1, 0),
        &[("manifold.arcl", MANIFOLD_SRC)],
    )
    .map_err(|err| err.to_string())?;
    let linked = link_machine(
        &[unit.packet.bytes.as_slice()],
        &WorkspacePolicy::default(),
        Some(made.pack()),
    )
    .map_err(|err| err.to_string())?;
    let roundtrip = Machine::from_air(&linked.packet.bytes).map_err(|err| err.to_string())?;
    check(made.bodies.len() == roundtrip.bodies.len(), || {
        format!("body count mismatch: {} vs {}", made.bodies.len(), roundtrip.bodies.len())
    })?;
    check(made.bodies.len() == 3, || {
        format!("expected 3 bodies, got {}", made.bodies.len())
    })?;

    let skins = made.skins().map_err(|err| err.to_string())?;
    check(skins.len() == 3, || format!("expected 3 skins, got {}", skins.len()))?;
    for (name, skin) in &skins {
        check(!skin.points.is_empty(), || format!("{name} has no vertices"))?;
        check(!skin.faces.is_empty(), || format!("{name} has no faces"))?;
        let w = skin.weight();
        check(w.volume > 0.0, || {
            format!("{name} expected positive volume, got {}", w.volume)
        })?;
    }

    let housing_skin = skins
        .iter()
        .find(|(name, _)| name.contains("housing"))
        .map(|(_, s)| s)
        .ok_or("missing housing skin")?;
    let expected_housing_vol = 60.0 * 40.0 * 30.0 - (60.0 - 8.0) * (40.0 - 8.0) * (30.0 - 4.0);
    check(
        (housing_skin.weight().volume - expected_housing_vol).abs() < 1.0,
        || {
            format!(
                "housing volume mismatch: got {}, expected {expected_housing_vol}",
                housing_skin.weight().volume
            )
        },
    )?;

    let nozzle_skin = skins
        .iter()
        .find(|(name, _)| name.contains("nozzle"))
        .map(|(_, s)| s)
        .ok_or("missing nozzle skin")?;
    let expected_nozzle_vol = (50.0 / 3.0) * (1600.0 + 400.0 + (1600.0_f64 * 400.0).sqrt());
    check(
        (nozzle_skin.weight().volume - expected_nozzle_vol).abs() < 10.0,
        || {
            format!(
                "nozzle volume mismatch: got {}, expected {expected_nozzle_vol}",
                nozzle_skin.weight().volume
            )
        },
    )?;

    let duct_skin = skins
        .iter()
        .find(|(name, _)| name.contains("duct"))
        .map(|(_, s)| s)
        .ok_or("missing duct skin")?;
    check(duct_skin.weight().volume > 5_000.0, || {
        format!("duct volume unexpectedly small: {}", duct_skin.weight().volume)
    })?;

    for body in &made.bodies {
        for leaf in &body.leaves {
            check(!leaf.tagged_edges().is_empty(), || {
                format!("{} missing edges", leaf.path)
            })?;
            let curves = slice(leaf, leaf.bounds.middle(), V3::X);
            check(!curves.is_empty(), || {
                format!("{} missing slice curves", leaf.path)
            })?;
        }
    }

    Ok(())
}
