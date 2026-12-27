use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn written(name: &str, body: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(name);
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    path.to_str().unwrap().to_owned()
}

fn solid(name: &str, body: &str) -> (String, f64) {
    let file = written(&format!("{name}.arcl"), body);
    let out = written(&format!("{name}.stl"), "");
    let (pass, text) = run(&["render", &file, "--to", "stl", "-o", &out]);
    assert!(pass, "{text}");
    (text, volume(&fs::read(&out).unwrap()))
}

fn volume(stl: &[u8]) -> f64 {
    let number = |bytes: &[u8; 4]| f64::from(f32::from_le_bytes(*bytes));
    let faces = stl[84..].as_chunks::<50>().0.iter().map(|face| {
        let v: Vec<f64> = face[12..48].as_chunks::<4>().0.iter().map(number).collect();
        let cross = |i: usize, j: usize| v[3 + i].mul_add(v[6 + j], -(v[3 + j] * v[6 + i]));
        v[0].mul_add(cross(1, 2), v[1].mul_add(cross(2, 0), v[2] * cross(0, 1))) / 6.0
    });
    faces.sum()
}

fn near(found: f64, wanted: f64, share: f64) {
    assert!((found / wanted - 1.0).abs() < share, "{found} {wanted}");
}

const WHEEL: &str = "use std/gear\n\npart wheel {\n  body = gear { module = 2 mm, teeth = 24, width = 10 mm, bore = 10 mm }\n}\n";

#[test]
fn a_solid_file_has_the_teeth_a_drawing_leaves_out() {
    let (_, found) = solid("teeth", WHEEL);
    near(found, 10.0 * (1781.06 - std::f64::consts::PI * 25.0), 1e-3);
    let file = written("teeth_read.arcl", WHEEL);
    let (pass, text) = run(&["verify", &file]);
    assert!(!pass && text.contains("strength not proven"), "{text}");
}

#[test]
fn two_wheels_are_turned_so_their_teeth_do_not_cross() {
    let pair = |lean: i32| {
        format!(
            "use std/gear\n\npart pair {{\n  a = gear {{ module = 3 mm, teeth = 17, width = 20 mm, bore = 20 mm, helix = 15 deg }}\n  b = gear {{ module = 3 mm, teeth = 41, width = 20 mm, bore = 20 mm, helix = {lean} deg }}\n  join b on a {{ across = (a.pitch_d + b.pitch_d) / 2, around = 37 deg, overlap = true }}\n}}\n"
        )
    };
    let (text, _) = solid("opposite", &pair(-15));
    assert!(!text.contains("cross by"), "{text}");
    let (text, _) = solid("alike", &pair(15));
    assert!(text.contains("pair.a and pair.b cross by"), "{text}");
    let (pass, text) = run(&["verify", &written("alike_read.arcl", &pair(15))]);
    assert!(
        !pass && text.contains("pair.a and pair.b cross by"),
        "{text}"
    );
    for (index, (pinion, wheel)) in [(20, 57), (16, 16), (18, 25)].iter().enumerate() {
        let body = format!(
            "use std/bevel\n\npart pair {{\n  body = bevel_pair {{ module = 3 mm, pinion_teeth = {pinion}, wheel_teeth = {wheel}, pinion_bore = 8 mm, wheel_bore = 8 mm }}\n}}\n"
        );
        let (text, _) = solid(&format!("cones{index}"), &body);
        assert!(!text.contains("cross by"), "{text}");
    }
}

#[test]
fn a_mesh_record_that_cannot_work_says_so() {
    let text = |solid: &str| {
        let file = written(
            "section.arcl",
            &format!("part bar {{\n  body = {solid}\n}}\n"),
        );
        let out = written("section.stl", "");
        run(&["render", &file, "--to", "stl", "-o", &out]).1
    };
    let square =
        "section = [[-9 mm, -9 mm], [9 mm, -9 mm], [9 mm, 9 mm], [-9 mm, 9 mm]], count = 4";
    let round = |record: &str| {
        text(&format!(
            "cylinder {{ d = 20 mm, length = 9 mm, mesh = {{ {record} }} }}"
        ))
    };
    assert!(round(square).contains("1 piece"));
    assert!(round(&format!("{square}, spin = 3")).contains("unknown field `spin`"));
    assert!(round(&format!("{square}, apex = 4 mm")).contains("inside the solid"));
    let flat =
        format!("block {{ width = 20 mm, height = 20 mm, length = 9 mm, mesh = {{ {square} }} }}");
    assert!(text(&flat).contains("shapes a round solid"));
}

#[test]
fn a_screw_on_a_part_does_not_move_it() {
    let line = |more: &str| {
        let body = format!(
            "use std/bolt\n\npart bench {{\n  bed = cylinder {{ d = 60 mm, length = 200 mm }}\n  rod = rod {{}}\n  join rod on bed {{ at = 50 mm, across = 60 mm }}\n  check abs(gap(point(rod.body.start), point(bed, 50 mm)) - 60 mm) < 0.01 mm\n}}\n\npart rod {{\n  body = cylinder {{ d = 30 mm, length = 90 mm }}\n{more}}}\n"
        );
        run(&["verify", &written("bench.arcl", &body)])
    };
    let (pass, plain) = line("");
    assert!(pass && !plain.contains("placed by"), "{plain}");
    let (pass, text) = line(
        "  hole = cylinder { d = 8 mm, length = 22 mm, cut = true }\n  screw = bolt { size = \"M8\", length = 20 mm }\n  join hole in body.start\n  join screw in body.start { lift = 5.3 mm }\n",
    );
    assert!(pass, "{text}");
    assert!(
        text.contains("bench.rod: placed by the start of bench.rod.body; something it carries"),
        "{text}"
    );
}

#[test]
fn overlap_covers_only_what_it_names() {
    let pair = |given: &str, far: i32| {
        let body = format!(
            "part pair {{\n  a = line {{}}\n  b = line {{}}\n  join b on a {{ across = {far} mm, overlap = {given} }}\n}}\n\npart line {{\n  rod = rod {{}}\n  disc = disc {{}}\n  join disc on rod {{ at = 40 mm }}\n}}\n\npart rod {{\n  body = cylinder {{ d = 20 mm, length = 100 mm }}\n}}\n\npart disc {{\n  body = tube {{ d = 60 mm, bore = 20 mm, length = 10 mm }}\n}}\n"
        );
        run(&["verify", &written("pair.arcl", &body)])
    };
    let (pass, text) = pair("[a.disc, b.disc]", 55);
    let listed = "only `overlap` lets pair.a.disc and pair.b.disc share space";
    assert!(pass && text.contains(listed), "{text}");
    let (pass, text) = pair("[a.disc, b.disc]", 35);
    assert!(!pass, "{text}");
    assert!(
        text.contains("pair.a.rod and pair.b.disc are in the same place"),
        "{text}"
    );
    assert!(!text.contains("pair.a.disc and pair.b.disc are"), "{text}");
    let (pass, text) = pair("true", 35);
    assert!(pass, "{text}");
    assert!(
        text.contains("only `overlap` lets pair.a.rod and pair.b.disc share space"),
        "{text}"
    );
    assert!(
        pair("[a.disc, 3 mm]", 55)
            .1
            .contains("the things that may share space")
    );
}

#[test]
fn a_check_reads_where_a_thing_landed() {
    let body = |test: &str| {
        let text = format!(
            "use std/bevel\n\npart pos {{\n  body = bevel_pair {{ module = 4 mm, pinion_teeth = 20, wheel_teeth = 40, pinion_bore = 25 mm, wheel_bore = 35 mm }}\n  check {test}\n}}\n"
        );
        run(&["verify", &written("pos.arcl", &text)])
    };
    let tips = "gap(point(body.pinion.crown, -body.pinion.apex), point(body.wheel.crown, -body.wheel.apex))";
    let (pass, text) = body(&format!("{tips} < 0.01 mm"));
    assert!(!pass && text.contains("strength not proven"), "{text}");
    assert!(!text.contains("pos.arcl:7"), "{text}");
    let (pass, text) = body(&format!("{tips} > 1 mm"));
    assert!(!pass && text.contains("pos.arcl:7"), "{text}");
    let (_, text) = body("angle(axis(body.pinion.crown), axis(body.wheel.crown)) == 90 deg");
    assert!(!text.contains("pos.arcl:7"), "{text}");
    let (pass, text) = body("gap(point(body.pinion.nose), point(body.wheel)) > 1 mm");
    assert!(
        !pass && text.contains("has no place called `nose`"),
        "{text}"
    );
}

#[test]
fn a_bolt_that_floats_inside_an_assembly_is_noted() {
    let body = "use std/bolt\n\npart plate {\n  body = block { length = 10 mm, width = 90 mm, height = 90 mm }\n  hole = cylinder { d = 10 mm, length = 10 mm, cut = true }\n  join hole in body.end\n}\n\npart frame {\n  wall = block { length = 200 mm, width = 90 mm, height = 10 mm }\n}\n\npart stand {\n  plate = plate {}\n  frame = frame {}\n  good = bolt { size = \"M10\", length = 20 mm }\n  lost = bolt { size = \"M10\", length = 40 mm }\n  join frame on plate.body.end { across = 40 mm }\n  join good in plate.body.end { lift = 6.4 mm }\n  join lost on plate.body.end { lift = 100 mm, across = 20 mm }\n}\n";
    let file = written("stand.arcl", body);
    for args in [&["verify", &file][..], &["verify", &file, "--json"]] {
        let (pass, text) = run(args);
        assert!(pass, "{text}");
        assert!(text.contains("stand.lost touches nothing"), "{text}");
        assert!(!text.contains("stand.good touches nothing"), "{text}");
    }
}

#[test]
fn a_chamfered_or_rounded_end_cuts_only_its_own_solid() {
    let body = |end: &str| {
        format!(
            "part step {{\n  base = extrude {{ length = 20 mm, {end}, outline = [[-50, -30], [50, -30], [50, 30], [-50, 30]] mm }}\n  post = extrude {{ length = 60 mm, outline = [[-50, -30], [0, -30], [0, 30], [-50, 30]] mm }}\n  join post on base.end {{ lift = -20 mm }}\n}}\n"
        )
    };
    let edge = |section: f64, inset: f64| 240_000.0 - 160.0 * section + 2.0 * inset;
    let (_, cut) = solid("step_chamfer", &body("end_chamfer = 3 mm"));
    near(cut, edge(4.5, 9.0), 1e-4);
    let (_, round) = solid("step_round", &body("end_round = 3 mm"));
    near(round, edge(9.0 * (1.0 - PI / 4.0), 2.6), 1e-3);
}
