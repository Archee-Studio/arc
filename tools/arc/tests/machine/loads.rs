use arc::{Form, Record};

fn record(body: &str) -> Record {
    Record {
        files: [(
            "load.arcl".into(),
            format!("arc 0.1.0\nuse std/strength\nuse std/joint\nuse std/drive\npart sample {{\n  {body}\n}}\n"),
        )]
        .into(),
        ..Record::default()
    }
}

#[test]
fn reversing_loads_preserves_limits() {
    for (part, low, high) in [
        (
            "shaft_stress { d = 20 mm, moment = X Nm, axial = Y kN, yield = 300 MPa }",
            (1, 1),
            (100, 40),
        ),
        (
            "shaft_fatigue { d = 10 mm, moment = X Nm, torque = Y Nm, tensile = 600 MPa }",
            (1, 1),
            (100, 100),
        ),
        (
            "shaft_twist { d = 10 mm, length = 1000 mm, torque = X Nm, limit = 1 deg }",
            (1, 0),
            (100, 0),
        ),
        (
            "beam_load { span = 1 m, force = X N, section_modulus = 100 mm^3, inertia = 500 mm^4, yield = 250 MPa }",
            (1, 0),
            (1000, 0),
        ),
        (
            "plate_load { d = 100 mm, thickness = 1 mm, pressure = X Pa, yield = 250 MPa }",
            (1, 0),
            (1000000, 0),
        ),
        (
            "key_stress { d = 40 mm, length = 50 mm, torque = X Nm }",
            (1, 0),
            (5000, 0),
        ),
        (
            "weld_stress { throat = 4 mm, length = 200 mm, force = X kN }",
            (1, 0),
            (600, 0),
        ),
        (
            "belt_drive { power = X W, speed = Y rpm, d = 100 mm, other_d = 200 mm, centre = 500 mm, limit = 100 N }",
            (10, 1000),
            (10000, 1000),
        ),
        (
            "chain_drive { power = X W, speed = Y rpm, pitch = 12.7 mm, teeth = 20 }",
            (10, 1000),
            (100000, 1000),
        ),
        (
            "gear_strength { torque = X Nm, module = 3 mm, teeth = 20, mate_teeth = 80, helix = Y deg, width = 50 mm, hardness = 230 }",
            (90, 25),
            (150, 25),
        ),
    ] {
        for ((x, y), ok) in [(low, true), (high, false)] {
            for a in [x, -x] {
                for b in [y, -y] {
                    let load = part
                        .replace('X', &a.to_string())
                        .replace('Y', &b.to_string());
                    let design = record(&format!("item = {load}"))
                        .design("load.arcl", None)
                        .unwrap();
                    assert!(!design.checks.is_empty());
                    assert_eq!(design.checks.iter().all(|c| c.pass), ok, "{load}");
                }
            }
        }
    }
}

#[test]
fn symmetric_limits_survive_drawing() {
    for (size, width) in [
        (3, "0.001"),
        (4, "0.00125"),
        (10, "0.00125"),
        (11, "0.0015"),
    ] {
        let model = record(&format!(
            "cad = {{ limits = true }}\n  body = cylinder {{ d = {size} mm js3, length = 20 mm }}"
        ));
        let drawing = model.draw("load.arcl", None, Form::Svg).unwrap();
        let svg = String::from_utf8(drawing.bytes).unwrap();
        assert!(svg.contains(&format!("±{width}</text>")), "{size} mm");
    }
}

#[test]
fn opposing_loads_need_a_span_check() {
    let design = record("item = beam_load { span = 1 m, force = 1000 N, spread = -2 N/mm, section_modulus = 100 mm^3, inertia = 500000 mm^4, yield = 250 MPa }").design("load.arcl", None).unwrap();
    assert!(design.checks.iter().any(|check| !check.pass));
}

#[test]
fn invalid_inputs_cannot_cancel_an_overload() {
    for part in [
        "shaft_stress { d = 20 mm, moment = 500 Nm, safety = 0, yield = 300 MPa }",
        "shaft_twist { d = 20 mm, bore = 30 mm, length = 500 mm, torque = 1 Nm, limit = 1 deg }",
        "shaft_fatigue { d = 10 mm, moment = 100 Nm, tensile = 600 MPa, notch = -1 }",
        "key_stress { d = 40 mm, length = 1 mm, torque = 5000 Nm }",
        "plate_load { d = 100 mm, thickness = 1 mm, pressure = 1 MPa, safety = -1, limit = 1 m, yield = 250 MPa }",
        "column_load { length = 1 m, force = -1000 N, area = 100 mm^2, inertia = 500 mm^4, yield = 250 MPa }",
    ] {
        let design = record(&format!("item = {part}"))
            .design("load.arcl", None)
            .unwrap();
        assert!(design.checks.iter().any(|check| !check.pass), "{part}");
    }
}

#[test]
fn a_key_with_no_working_length_fails_its_check() {
    for (part, said) in [
        (
            "key_stress { d = 40 mm, length = 12 mm, torque = 100 Nm }",
            "no longer than its width",
        ),
        (
            "key_stress { d = 0 mm, length = 30 mm, torque = 100 Nm }",
            "give its diameter",
        ),
    ] {
        let design = record(&format!("item = {part}"))
            .design("load.arcl", None)
            .unwrap();
        let failed: Vec<&str> = design
            .checks
            .iter()
            .filter(|check| !check.pass)
            .filter_map(|check| check.say.as_deref())
            .collect();
        assert!(
            failed.iter().any(|message| message.contains(said)),
            "{part}: {failed:?}"
        );
    }
}

#[test]
fn combined_stress_matches_the_worse_surface() {
    for bore in [0, 12] {
        for moment in [-100, 0, 100] {
            for axial in [-40, 0, 40] {
                let body = format!(
                    "item = shaft_stress {{ d = 20 mm, bore = {bore} mm, moment = {moment} Nm, axial = {axial} kN, torque = -30 Nm, yield = 300 MPa }}\n  measured = item.stress / (1 MPa)"
                );
                let design = record(&body).design("load.arcl", None).unwrap();
                let measured = design
                    .root
                    .fact("measured")
                    .and_then(arc::Value::number)
                    .unwrap()
                    .base;
                let radius = 10.0_f64;
                let inner = f64::from(bore) / 2.0;
                let area = std::f64::consts::PI * (radius.powi(2) - inner.powi(2));
                let inertia = area * (radius.powi(2) + inner.powi(2)) / 4.0;
                let direct = f64::from(axial) * 1000.0 / area;
                let face = f64::from(moment) * 1000.0 * radius / inertia;
                let normal = (direct + face).abs().max((direct - face).abs());
                let shear = -30000.0 * radius / (2.0 * inertia);
                let expected = normal.hypot(3.0_f64.sqrt() * shear);
                assert!(
                    (measured - expected).abs() < 1e-8,
                    "{body}: {measured} vs {expected}"
                );
                assert_eq!(design.checks.iter().all(|c| c.pass), expected <= 150.0);
            }
        }
    }
}

#[test]
fn every_bundled_definition_is_reachable() {
    use arc_design::{Library, share};
    let mut seen = std::collections::BTreeSet::new();
    for &(name, text) in share().parts.iter().chain(&share().rules) {
        let path = format!("std/{name}");
        let (file, errors) = arc::parse(&arc::Source::new(&path, text));
        assert!(errors.is_empty(), "{path}: {errors:?}");
        if name.ends_with(".arql") {
            assert!(!file.rules.is_empty(), "{path}");
            continue;
        }
        assert!(!file.parts.is_empty(), "{path}");
        let library = Library::load(&path, &|_| None).unwrap();
        for part in file.parts {
            let id = library.find(library.root(), &part.name.text).unwrap();
            assert_eq!(library.part(id), Some(&part));
            assert!(seen.insert(part.name.text));
        }
    }
    assert!(!seen.is_empty());
}
