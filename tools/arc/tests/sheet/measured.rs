use std::fs;
use std::process::Command;

use acadrust::DxfReader;
use acadrust::entities::EntityType;

fn arc(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.success(), said)
}

fn file(name: &str, text: &str) -> String {
    let path = crate::place::own(module_path!()).join(format!("measured_{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{text}")).unwrap();
    path.to_str().unwrap().to_owned()
}

fn sizes(name: &str, body: &str) -> Vec<f64> {
    let text = format!("use std/key\n\npart one {{\n{body}\n}}\n");
    let source = file(name, &text);
    let sheet = source.replace(".arcl", ".dxf");
    let (good, said) = arc(&["render", &source, "--part", "one", "-o", &sheet]);
    assert!(good, "{said}");
    let doc = DxfReader::from_file(&sheet).unwrap().read().unwrap();
    let sizes = doc.entities().filter_map(|own| match own {
        EntityType::Dimension(size) => Some(size.measurement()),
        _ => None,
    });
    sizes.collect()
}

fn has(sizes: &[f64], wanted: f64) -> bool {
    sizes.iter().any(|size| (size - wanted).abs() < 1e-3)
}

#[test]
fn a_key_slot_is_sized_from_the_far_side() {
    for (name, place) in [
        ("side", "at = 10 mm"),
        ("turned", "at = 10 mm, around = 90 deg"),
    ] {
        let outer = sizes(
            name,
            &format!(
                "  body = cylinder {{ d = 40 mm, length = 80 mm }}\n  slot = keyway {{ d = 40 mm, length = 36 mm }}\n  join slot in body.side {{ {place} }}"
            ),
        );
        assert!(has(&outer, 35.0) && !has(&outer, 5.0), "{outer:?}");
    }
    let inner = sizes(
        "bore",
        "  body = tube { d = 80 mm, bore = 40 mm, length = 50 mm }\n  slot = hub_keyway { d = 40 mm, length = 50 mm }\n  join slot on body",
    );
    assert!(has(&inner, 43.3) && !has(&inner, 23.3), "{inner:?}");
}

#[test]
fn hub_slots_are_sized_across_the_bore_for_every_key() {
    for (d, t2) in [(25.0, 3.3), (40.0, 3.3), (75.0, 4.9), (110.0, 6.4)] {
        for keys in [1.0, 2.0] {
            let found = sizes(
                &format!("hub_{d}_{keys}"),
                &format!(
                    "  body = tube {{ d = {} mm, bore = {d} mm, length = 60 mm }}\n  slot = hub_keyway {{ d = {d} mm, length = 60 mm }}\n  join slot on body {{ count = {keys} }}",
                    2.5 * d
                ),
            );
            let (right, wrong) = (d + keys * t2, d + (3.0 - keys) * t2);
            assert!(
                has(&found, right) && !has(&found, wrong),
                "Ø{d} with {keys} keys: {found:?}"
            );
        }
    }
}

#[test]
fn a_pocket_in_a_flat_face_keeps_its_depth() {
    let flat = sizes(
        "flat",
        "  body = block { length = 80 mm, width = 40 mm, height = 30 mm }\n  slot = keyway { d = 40 mm, length = 36 mm }\n  join slot in body.top { at = 10 mm }",
    );
    assert!(has(&flat, 5.0) && !has(&flat, 25.0), "{flat:?}");
}

#[test]
fn a_hexagon_goes_where_its_hole_goes() {
    let place = "left = 20 mm, front = 25 mm";
    let text = format!(
        "use std/bolt\n\npart pair {{\n  plate = block {{ length = 100 mm, width = 60 mm, height = 10 mm }}\n  hole = cylinder {{ d = 10.2 mm, length = 10 mm, cut = true }}\n  join hole in plate.top {{ {place} }}\n  screw = bolt {{ size = \"M10\", length = 30 mm }}\n  join screw in plate.top {{ {place}, lift = screw.table.head }}\n  nut = nut {{ size = \"M10\" }}\n  join nut on plate.bottom {{ {place} }}\n}}\n"
    );
    let (good, said) = arc(&["verify", &file("hexagon", &text)]);
    assert!(good && said.contains(" 0 clashes"), "{said}");
}
