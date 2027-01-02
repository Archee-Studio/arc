use arc_cad::mcad::validate_glb;
use arc_cli::cmd::build::formats;
use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli, run_with};
use arc_sys::format::{Carries, File, Format, unmarked};
use arc_sys::fs::{Fs, MemFs};

const BRACKET: &str = r#"use std.mcad.shape.{block}

pub part Bracket() {
    material = "Al6061-T6"
    base = block(120 mm, 40 mm, 20 mm)
}
"#;

const SPINDLE: &str = r#"use std.mcad.shape.{cylinder}

pub part Spindle() {
    material = "C45"
    body = cylinder(30 mm, 90 mm)
}
"#;

const NO_SOLID: &str = r#"pub part ReliefValve(p: Pressure = 10 MPa per "spec") {
    require p > 0 MPa, "positive"
}
"#;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn shop() -> MemFs {
    let mut fs = MemFs::new();
    for (name, source) in [
        ("bracket.arcl", BRACKET),
        ("spindle.arcl", SPINDLE),
        ("valve.arcl", NO_SOLID),
    ] {
        assert!(fs.write_atomic(name, source.as_bytes()).is_ok());
    }
    fs
}

fn written() -> Vec<Format> {
    formats().into_iter().filter(|row| row.write.is_some()).collect()
}

fn files(fs: &MemFs, folder: &str) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(at) = open.pop() {
        for name in fs.list(&at).unwrap_or_default() {
            let path = format!("{at}/{name}");
            if fs.is_dir(&path).unwrap_or(false) {
                open.push(path);
            } else {
                found.push(fs.read(&path).unwrap_or_default());
            }
        }
    }
    found.sort();
    found
}

fn needs_cadaver(name: &str) -> bool {
    name.starts_with("dwg") || name == "dxf-binary" || name == "dxf-r12"
}

#[test]
fn two_designs_give_two_files_in_every_format() {
    let mut fs = shop();
    let has_cadaver = arc_paper::CadaverCodec::detect().is_some();
    let sheet = |wide: u32| BRACKET.replace("120 mm", &format!("{wide} mm"));
    for name in written().iter().flat_map(|row| arc_sys::format::names(&[*row])) {
        if !has_cadaver && needs_cadaver(&name) {
            continue;
        }
        for (folder, wide) in [("a", 120), ("b", 150), ("c", 120)] {
            assert!(fs.write_atomic("bracket.arcl", sheet(wide).as_bytes()).is_ok());
            let out = format!("{folder}/{name}");
            let call = args(&["build", "bracket.arcl", "--emit", &name, "--drawing-backend", "builtin", "-o", &out]);
            let said = run_cli(&call, &mut fs);
            assert_eq!(said.exit_code, EXIT_OK, "{name}: {}", said.stderr);
        }
        let read = |folder: &str| files(&fs, &format!("{folder}/{name}"));
        assert!(!read("a").is_empty() && read("a").iter().all(|file| !file.is_empty()), "{name} is empty");
        assert_ne!(read("a"), read("b"), "{name} does not follow the design");
        assert_eq!(read("a"), read("c"), "{name} changes by itself");
    }
}

#[test]
fn one_file_holds_the_same_bytes_as_a_folder() {
    let mut fs = shop();
    let has_cadaver = arc_paper::CadaverCodec::detect().is_some();
    for row in written() {
        if !has_cadaver && needs_cadaver(row.name) {
            continue;
        }
        let ending = row.endings.first().copied().unwrap_or(row.name);
        let into = format!("one.{ending}");
        let engine = ["--drawing-backend", "builtin"];
        let one = run_cli(&args(&["build", "bracket.arcl", engine[0], engine[1], "--into", &into]), &mut fs);
        let folder = format!("all/{}", row.name);
        let all = run_cli(&args(&["build", "bracket.arcl", engine[0], engine[1], "--emit", row.name, "-o", &folder]), &mut fs);
        assert_eq!((one.exit_code, all.exit_code), (EXIT_OK, EXIT_OK), "{}{}", one.stderr, all.stderr);
        let own = fs.read(&into).unwrap_or_default();
        assert!(files(&fs, &folder).contains(&own), "{}", row.name);
    }
    let glb = fs.read("one.glb").unwrap_or_default();
    assert!(validate_glb(&glb).is_ok());
    assert!(String::from_utf8_lossy(&glb).contains("Al6061-T6"), "the material is the stated one");
}

#[test]
fn a_format_says_what_it_does_not_carry() {
    let mut fs = shop();
    let stl = run_cli(&args(&["build", "bracket.arcl", "--into", "one.stl"]), &mut fs);
    assert!(stl.stdout.contains("stl does not carry part names"), "{}", stl.stdout);
    let pdf = run_cli(&args(&["build", "bracket.arcl", "--into", "one.pdf", "--focus", "base"]), &mut fs);
    assert!(pdf.stdout.contains("pdf cannot show only `base`"), "{}", pdf.stdout);
    let help = run_cli(&args(&["build", "--help"]), &mut fs);
    for row in written() {
        assert!(help.stdout.contains(row.name) && row.without.is_empty() == (row.carries == Carries::Machine), "{}", row.name);
    }
}

#[test]
fn a_new_format_is_one_row() {
    let mut fs = shop();
    let mut rows = formats();
    rows.push(Format {
        name: "count",
        endings: &["cnt"],
        settings: &[],
        carries: Carries::Solid,
        without: "shapes",
        known: unmarked,
        write: Some(|work| {
            let machine = work.shelf.need::<arc_machine::Machine>()?;
            Ok(File::new(format!("{}.cnt", work.name), machine.bodies.len().to_string()).into())
        }),
        read: None,
    });
    let out = run_with(&args(&["build", "bracket.arcl", "--into", "one.cnt"]), &mut fs, &rows);
    assert_eq!(out.exit_code, EXIT_OK, "{}", out.stderr);
    assert_eq!(fs.read("one.cnt").unwrap_or_default(), b"1");
    let near = run_with(&args(&["build", "bracket.arcl", "--emit", "cuont"]), &mut fs, &rows);
    assert!(near.stderr.contains("arc writes") && near.stderr.contains("count"), "{}", near.stderr);
    let near = run_cli(&args(&["build", "bracket.arcl", "--emit", "stpp"]), &mut fs);
    assert!(near.stderr.contains("no format `stpp`; did you mean `step`?"), "{}", near.stderr);
}

#[test]
fn the_parts_list_and_the_digest_come_from_the_solved_machine() {
    let mut fs = shop();
    let holder = |bore: u32| {
        format!("use shapes.{{Holder}}\n\npub part Cell() {{\n    left = Holder(bore: {bore} mm)\n    right = Holder(bore: {bore} mm)\n    join right on left\n}}\n")
    };
    let shapes = "use std.mcad.shape.{block}\n\npub part Holder(bore: Length = 20 mm) {\n    name = \"Holder\"\n    material = \"C45\"\n    base = block(60 mm, bore, 20 mm)\n}\n";
    assert!(fs.write_atomic("shapes.arcl", shapes.as_bytes()).is_ok());
    let mut said = Vec::new();
    for (at, bore) in [("a", 20), ("b", 24), ("c", 20)] {
        assert!(fs.write_atomic("cell.arcl", holder(bore).as_bytes()).is_ok());
        let out = run_cli(&args(&["build", "cell.arcl", "--emit", "ir,bom,wat,dossier", "-o", at]), &mut fs);
        assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
        let digest = out.stdout.lines().find_map(|line| line.split("world_digest=").nth(1));
        said.push(digest.unwrap_or_default().to_owned());
    }
    let read = |path: &str| String::from_utf8_lossy(&fs.read(path).unwrap_or_default()).into_owned();
    let csv = read("a/bom/bom.csv");
    assert!(csv.contains("1,Holder,2,C45,"), "{csv}");
    assert!(read("a/bom/bom.json").contains("\"total_instances\": 2"));
    for file in ["ir/design.air", "wasm/design.wat", "doc/dossier.md", "bom/bom.json"] {
        assert_ne!(read(&format!("a/{file}")), read(&format!("b/{file}")), "{file}");
        assert_eq!(read(&format!("a/{file}")), read(&format!("c/{file}")), "{file}");
    }
    assert_eq!(said.first(), said.get(2));
    assert_ne!(said.first(), said.get(1));
}

#[test]
fn a_design_with_no_solid_says_so_and_writes_nothing() {
    let mut fs = shop();
    let solid = [Carries::Solid, Carries::Mesh, Carries::Sheet];
    for format in written().iter().filter(|row| solid.contains(&row.carries)).map(|row| row.name) {
        let list = format!("bom,{format}");
        let into = format!("valve.{format}");
        for call in [
            args(&["build", "valve.arcl", "--emit", &list, "-o", "out"]),
            args(&["build", "valve.arcl", "--into", &into]),
        ] {
            let out = run_cli(&call, &mut fs);
            assert_eq!(out.exit_code, EXIT_FAIL, "stdout: {}", out.stdout);
            assert!(out.stderr.contains("has no solid"), "{}", out.stderr);
        }
        assert!(!fs.exists(&into).unwrap_or(true));
        assert!(!fs.exists(&format!("out/valve.{format}")).unwrap_or(true));
    }
    assert!(!fs.exists("out/bom.csv").unwrap_or(true));
}

#[test]
fn formats_without_a_writer_are_refused() {
    let mut fs = shop();
    for format in ["iges", "3mf"] {
        let into = format!("bracket.{format}");
        for call in [
            args(&["build", "bracket.arcl", "--emit", format, "-o", "out"]),
            args(&["build", "bracket.arcl", "--into", &into]),
        ] {
            let out = run_cli(&call, &mut fs);
            assert_ne!(out.exit_code, EXIT_OK, "stdout: {}", out.stdout);
            assert!(out.stderr.contains("does not write it"), "{}", out.stderr);
        }
    }
}

const PRESSED: &str = r#"use std.mcad.shape.{block, cylinder}

part Stud() {
    body = cylinder(d: 20.5 mm, length: 30 mm)
}

part Peg() {
    body = cylinder(d: 10 mm, length: 6 mm)
}

pub part Press() {
    plate = block(length: 80 mm, width: 80 mm, height: 20 mm)
    bore = cut(cylinder(d: 20 mm, length: 20 mm))
    join bore in plate.top { centred = true }
    stud = Stud()
    join stud on plate.top { centred = true, lift = -10 mm, overlap = plate }
    peg = Peg()
    join peg on plate.top { left = 5 mm, front = 5 mm }
}
"#;

#[test]
fn a_stated_overlap_covers_a_shape_of_the_part_that_joins() {
    let mut fs = MemFs::new();
    let mut told = |source: &str| {
        assert!(fs.write_atomic("press.arcl", source.as_bytes()).is_ok());
        run_cli(&args(&["test", "press.arcl"]), &mut fs)
    };
    for source in [PRESSED.to_owned(), PRESSED.replace("overlap = plate", "overlap = true")] {
        let out = told(&source);
        assert!(out.exit_code == EXIT_OK && out.stdout.contains("STATED press.stud <-> press"), "{}", out.stdout);
    }
    let bare = told(&PRESSED.replace(", overlap = plate", ""));
    assert!(bare.exit_code == EXIT_FAIL && bare.stdout.contains("CLASH"), "{}", bare.stdout);
    let near = told(&PRESSED.replace("{ left = 5 mm, front = 5 mm }", "{ left = 30 mm, front = 38 mm }"));
    assert!(near.exit_code == EXIT_FAIL && near.stdout.contains("CLASH"), "{}", near.stdout);
}

#[test]
fn build_and_test_name_the_same_clash() {
    for (sunk, clash) in [("20.2 mm", false), ("20.5 mm", true)] {
        let source = PRESSED.replace(", overlap = plate", "").replace("20.5 mm", sunk);
        let source = source.replace("{ left = 5 mm, front = 5 mm }", "{ left = 60 mm, front = 60 mm }");
        let mut fs = MemFs::new();
        assert!(fs.write_atomic("press.arcl", source.as_bytes()).is_ok());
        let test = run_cli(&args(&["test", "press.arcl"]), &mut fs);
        assert_eq!(test.stdout.contains("CLASH press.stud <-> press"), clash, "{}", test.stdout);
        let build = run_cli(&args(&["build", "press.arcl", "--emit", "svg", "-o", "out"]), &mut fs);
        let said = format!("{}{}", build.stdout, build.stderr);
        assert_eq!(said.contains("run into each other"), clash, "{said}");
    }
}

#[test]
fn clash_reads_the_solids_of_the_machine() {
    let mut fs = shop();
    let out = run_cli(&args(&["test", "bracket.arcl"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    assert!(out.stdout.contains("1 solid body(s)"), "{}", out.stdout);
    assert!(out.stdout.contains("clash: 0 interference(s)"), "{}", out.stdout);
    assert!(out.stdout.contains("motion: not run (no gear meshes)"), "{}", out.stdout);
}

#[test]
fn verify_fea_says_not_run_and_why() {
    let mut fs = shop();
    for (name, why) in [
        ("bracket.arcl", "states no load and no support"),
        ("valve.arcl", "no solid bodies"),
    ] {
        let human = run_cli(&args(&["test", name, "--fea"]), &mut fs);
        let json = run_cli(&args(&["test", name, "--fea", "--json"]), &mut fs);
        assert!(human.stdout.contains("fea: not run"), "{}", human.stdout);
        assert!(json.stdout.contains("\"status\":\"not run\""), "{}", json.stdout);
        for said in [&human.stdout, &json.stdout] {
            assert!(said.contains(why), "{said}");
            for word in ["safety_factor", "passed_yield", "von_mises"] {
                assert!(!said.contains(word), "{said}");
            }
        }
    }
}

#[test]
fn a_part_with_a_load_and_a_support_is_answered_or_says_what_is_missing() {
    let arm = r#"use std.mcad.shape.{block}
use std.sim.{Sim, Load}

pub part Arm() {
    material = "C45"
    body = block(length: 60 mm, width: 20 mm, height: 20 mm)
    sim = Sim { supports: ["body.start"], loads: [Load { on: "body.end", force: [0 N, 0 N, -1 kN] }] }
}
"#;
    let run = |old: &str, new: &str| {
        let mut fs = MemFs::new();
        assert!(fs.write_atomic("arm.arcl", arm.replace(old, new).as_bytes()).is_ok());
        run_cli(&args(&["test", "arm.arcl", "--fea"]), &mut fs)
    };
    let good = run("", "");
    assert_eq!(good.exit_code, EXIT_OK, "{}{}", good.stdout, good.stderr);
    for word in ["[ok] strength", "greatest stress", "greatest movement", "reserve", "on arm.body"] {
        assert!(good.stdout.contains(word), "{}", good.stdout);
    }
    let over = run("-1 kN", "-20 kN");
    assert_eq!(over.exit_code, EXIT_FAIL, "{}", over.stdout);
    assert!(over.stdout.contains("over the limit"), "{}", over.stdout);
    for (old, new, why) in [
        ("\"C45\"", "\"S690\"", "the limit of `S690` is unknown"),
        ("\"C45\"", "\"steel\"", "the limit of `steel` is unknown"),
        ("[\"body.start\"]", "[]", "no support"),
        ("body.end", "body.edge", "`body.edge` is not a face"),
    ] {
        let out = run(old, new);
        assert!(out.stdout.contains("[not run] strength") && out.stdout.contains(why), "{}", out.stdout);
    }
}

#[test]
fn verify_reports_not_run_for_model_without_solids() {
    let mut fs = shop();
    let human = run_cli(&args(&["test", "valve.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    for check in ["clash", "motion", "assembly_order", "fea"] {
        assert!(human.stdout.contains(&format!("{check}: not run")), "{}", human.stdout);
    }
}

fn gear_pair_source(helix_b: &str) -> String {
    format!(
        "use std.mcad.drives.gear.{{gear}}\n\
         use std.mcad.shape.{{cylinder}}\n\
         part One(lean: Angle) {{\n\
             shaft = cylinder(d: 20 mm @ k6, length: 40 mm)\n\
             wheel = gear(module: 2 mm, teeth: 24, helix: lean, width: 20 mm, bore: 20 mm, solid: true)\n\
             join wheel on shaft {{ at = 10 mm }}\n\
         }}\n\
         pub part Pair() {{\n\
             let lean = 15 deg\n\
             let a = 2 mm * (24 + 24) / (2 * cos(lean))\n\
             s1 = One(lean: lean)\n\
             s2 = One(lean: {helix_b})\n\
             join s2.shaft on s1.shaft {{ at = 0 mm, across = a, overlap = [s1.wheel] }}\n\
         }}\n"
    )
}

#[test]
fn motion_passes_clean_gear_pair_and_fails_wrong_helix_hand() {
    let mut fs = MemFs::new();
    let good = gear_pair_source("-lean");
    assert!(fs.write_atomic("good.arcl", good.as_bytes()).is_ok());
    let human = run_cli(&args(&["test", "good.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "{}{}", human.stdout, human.stderr);
    assert!(human.stdout.contains("[ok] motion"), "{}", human.stdout);
    assert!(human.stdout.contains("motion: 1 pair(s), 2 shaft(s), 1 swept check(s), 0 fault(s)"), "{}", human.stdout);
    let json = run_cli(&args(&["test", "good.arcl", "--json"]), &mut fs);
    assert_eq!(json.exit_code, EXIT_OK, "{}{}", json.stdout, json.stderr);
    assert!(json.stdout.contains("\"motion\":{\"pairs\":1,\"shafts\":2,\"swept_checks\":1"), "{}", json.stdout);
    assert!(json.stdout.contains("\"faults\":[]"), "{}", json.stdout);

    let bad = gear_pair_source("lean");
    assert!(fs.write_atomic("bad.arcl", bad.as_bytes()).is_ok());
    let fail = run_cli(&args(&["test", "bad.arcl"]), &mut fs);
    assert_eq!(fail.exit_code, EXIT_FAIL, "{}", fail.stdout);
    assert!(fail.stdout.contains("[FAIL] motion:") && fail.stdout.contains("lean opposite ways"), "{}", fail.stdout);
    assert!(fail.stdout.contains("MOTION_FAULT:"), "{}", fail.stdout);
    let fail_json = run_cli(&args(&["test", "bad.arcl", "--json"]), &mut fs);
    assert_eq!(fail_json.exit_code, EXIT_FAIL, "{}", fail_json.stdout);
    assert!(fail_json.stdout.contains("\"faults\":[\"the teeth of"), "{}", fail_json.stdout);
}

fn drawn(name: &str, source: &str) -> String {
    let mut fs = MemFs::new();
    let file = format!("{name}.arcl");
    assert!(fs.write_atomic(&file, source.as_bytes()).is_ok());
    let said = run_cli(&args(&["build", &file, "--emit", "svg", "-o", "out"]), &mut fs);
    assert_eq!(said.exit_code, EXIT_OK, "{}", said.stderr);
    String::from_utf8(fs.read(&format!("out/{name}.svg")).unwrap_or_default()).unwrap_or_default()
}

#[test]
fn a_wide_cut_that_takes_only_small_bosses_is_drawn() {
    let sheet = drawn("split_housing", include_str!("data/split_housing.arcl"));
    assert!(sheet.contains(">60<"), "the height of the joint is on the sheet");
    assert!(!sheet.contains(">35<"), "metal above the joint is still drawn");
}

#[test]
fn a_room_with_rounds_and_a_boss_is_one_clean_dashed_line() {
    let sheet = drawn("oil_room", include_str!("data/oil_room.arcl"));
    assert!(sheet.contains(">R4<"), "the round at the foot of the boss is on the sheet");
    let dashed: Vec<&str> = sheet.lines().filter(|line| line.contains("class=\"h\"")).collect();
    assert!(dashed.iter().any(|line| line.contains('A')), "the rounds of the room are dashed arcs");
    for line in dashed {
        let path = line.split(" d=\"M").nth(1).and_then(|rest| rest.split('"').next());
        let spots: Vec<f64> = path
            .unwrap_or_default()
            .split(['L', ' '])
            .filter_map(|word| word.parse().ok())
            .collect();
        if let [a, b, c, d] = spots.as_slice() {
            assert!((a - c).hypot(b - d) > 0.3, "a speck: {line}");
        }
    }
}
