use std::collections::BTreeMap;

use arc_design::{Design, Library};

use super::{Kind, boards};

const RIG: &str = "arc 0.1.0

use std/drive
use std/motor
use std/sizing
use std/worm

part spine {
  a = cylinder { d = 28 mm, length = 80 mm }
  b = cylinder { d = 48 mm, length = 17.6 mm }
  c = cylinder { d = fit(50 mm, \"k6\"), length = 95 mm }
  e = cylinder { d = 80.8 mm, length = 136 mm }
  f = cylinder { d = fit(50 mm, \"k6\"), length = 32.15 mm }
  join b on a.end
  join c on b.end
  join e on c.end
  join f on e.end
}

part rig {
  cad = { language = \"LANGUAGE\", shafts = [{ speed = 1460 rpm, torque = 90 Nm }, { speed = 400 rpm, torque = 320 Nm }] }
  spine = spine {}
  motor = motor_rating { power = 15 kW }
  cycle = load_cycle { steps = [{ n = 1, load = 900 Nm, time = 28 s }, { n = 2, load = 180 Nm, time = 2 s }, { n = 3, load = 500 Nm, time = 12 s }] }
  narrow = gear_strength { torque = 300 Nm, module = 4 mm, teeth = 20, mate_teeth = 100, width = 30 mm }
  broad = gear_strength { torque = 300 Nm, module = 8 mm, teeth = 40, mate_teeth = 42, width = 160 mm }
  crossed = worm_strength { torque = 900 Nm, speed = 1460 rpm, hours = 8000 h, module = 8 mm, teeth = 32 }
  load = mesh_load { torque = 320 Nm, pitch_d = 200 mm, helix = 12 deg, toward = 70 deg, driven = true, clockwise = true }
  rounds = shaft_plan { inside = 160 mm, hub = 50 mm, one = load.load, torque = 320 Nm, speed = 400 rpm, hours = 8000 h, drive = \"front\", end_up = 900 N }
  cones = shaft_plan { inside = 160 mm, hub = 50 mm, one = load.load, torque = 320 Nm, speed = 400 rpm, hours = 8000 h, kind = \"taper\" }
}
";

fn built(language: &str) -> Vec<Design> {
    let rig = RIG.replace("LANGUAGE", language);
    let whole = include_str!("../../../tools/arc/tests/parts/gearbox.arcl").replacen(
        "cad = {",
        &format!("cad = {{ language = \"{language}\","),
        1,
    );
    let texts = [(rig, "rig"), (whole, "gearbox")].into_iter();
    let built = texts.map(|(text, part)| {
        let library = Library::load("rig.arcl", &|_| Some(text.clone())).unwrap();
        arc_design::design(&library, Some(part)).unwrap().0
    });
    built.collect()
}

#[test]
fn every_kind_is_drawn_and_no_text_meets_a_line() {
    for language in ["en", "vi"] {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut bad = Vec::new();
        for design in built(language) {
            for node in design.root.walk() {
                for (kind, title, board) in boards(&design, &node.path) {
                    let crowded = board.crowded().into_iter();
                    bad.extend(crowded.map(|text| {
                        format!(
                            "{} {title}: {text}
",
                            node.path
                        )
                    }));
                    let fig = super::figure((kind, title, board));
                    let first = fig.title.chars().next().unwrap();
                    assert!(
                        first.is_uppercase(),
                        "figure title must start uppercase: {}",
                        fig.title
                    );
                    *seen.entry(format!("{kind:?}")).or_default() += 1;
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.concat());
        for kind in [
            Kind::Load,
            Kind::Outline,
            Kind::Key,
            Kind::Pair,
            Kind::Bush,
            Kind::Drive,
            Kind::Cycle,
        ] {
            assert!(seen.contains_key(&format!("{kind:?}")), "{kind:?}");
        }
    }
}
