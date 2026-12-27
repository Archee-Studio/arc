use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn arc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(root())
        .args(args)
        .output()
        .unwrap()
}

fn written(name: &str, text: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn verify(name: &str, body: &str) -> (i32, String) {
    let file = written(&format!("{name}.arcl"), &format!("arc 0.1.0\n\n{body}"));
    let done = arc(&["verify", &file]);
    let text = [done.stdout, done.stderr].concat();
    (
        done.status.code().unwrap(),
        String::from_utf8(text).unwrap(),
    )
}

fn named(folder: &str, kind: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root().join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(kind))
        .map(|name| format!("{folder}/{name}"))
        .collect();
    names.sort();
    names
}

#[test]
fn every_example_passes_and_draws() {
    for file in named("tests/parts", ".arcl") {
        let done = arc(&["verify", &file, "std/shop.arql"]);
        assert!(done.status.success(), "{file}: {done:?}");
        for kind in ["svg", "dxf", "dwg"] {
            let name = file.replace('/', "_").replace("arcl", kind);
            let out = written(&name, "");
            let done = arc(&["render", &file, "--to", kind, "-o", &out]);
            assert!(done.status.success(), "{file}: {done:?}");
            assert!(fs::read(&out).unwrap().len() > 2000, "{out} is empty");
        }
    }
}

#[test]
fn our_own_files_are_tidy() {
    for folder in [
        "../../std/parts",
        "../../std/robots",
        "../../std/rules",
        "tests/parts",
    ] {
        for kind in [".arcl", ".arql"] {
            for file in named(folder, kind) {
                let text = fs::read_to_string(root().join(&file)).unwrap();
                let neat =
                    arc_syntax::format(&arc_syntax::Source::new(file.as_str(), text.clone()));
                assert_eq!(text, neat, "{file}");
            }
        }
    }
}

#[test]
fn the_guide_works_as_written() {
    let pages = ["guide", "sheet", "checks", "autocad", "draw", "build"];
    let texts = pages.map(|page| String::from_utf8(arc(&["--skill", page, "all"]).stdout).unwrap());
    let sizes = texts.each_ref().map(String::len);
    assert!(
        sizes.iter().all(|size| (200..15_900).contains(size)),
        "one command shows at most 16 KB: {sizes:?}"
    );
    let calc = arc(&["--skill", "calc", "all"]).stdout.len();
    assert!(calc < 15_900, "one command shows at most 16 KB: {calc}");
    let guide = texts.concat();
    let blocks: Vec<&str> = guide
        .split("```arcl\n")
        .skip(1)
        .filter_map(|rest| rest.split("```").next())
        .collect();
    assert!(blocks.len() > 8, "{}", blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        let body = block.trim_start_matches("arc 0.1.0\n");
        let (code, text) = verify(&format!("guide{index}"), body);
        assert_eq!(code, 0, "{text}");
    }
    let rule = guide.split("```arql\n").nth(1).unwrap();
    let rule = written("guide.arql", rule.split("```").next().unwrap());
    let done = arc(&["verify", "tests/parts/gearbox.arcl", &rule]);
    assert!(done.status.success(), "{done:?}");
}

#[test]
fn every_library_part_has_a_shape_that_builds() {
    let body = r#"use std/bearing
use std/bolt
use std/cover
use std/flange
use std/gear
use std/hole
use std/key
use std/profile
use std/ring
use std/roller
use std/seal

part shelf {
  base = block { length = 2000 mm, width = 200 mm, height = 10 mm }
  a = bearing { size = "6208" }
  b = bolt { size = "M10", length = 40 mm }
  c = nut { size = "M10" }
  d = washer { size = "M10" }
  e = flange { d = 165 mm, thickness = 20 mm, bore = 60 mm, bolt_circle = 125 mm, bolt_d = 18 mm }
  f = gear { module = 2 mm, teeth = 30, width = 20 mm, bore = 20 mm }
  g = key { d = 40 mm, length = 30 mm }
  h = angle_bar { leg = 50 mm, thickness = 5 mm, length = 20 mm, bend = 5 mm }
  i = channel { height = 50 mm, width = 30 mm, web = 5 mm, flange = 5 mm, length = 20 mm }
  j = beam { height = 50 mm, width = 30 mm, web = 5 mm, flange = 5 mm, length = 20 mm }
  k = seal { d = 40 mm, outside = 60 mm, width = 10 mm }
  join a on base.top { at = 100 mm }
  join b on base.top { at = 300 mm, lift = 1 mm }
  join c on base.top { at = 400 mm }
  join d on base.top { at = 500 mm }
  join e on base.top { at = 700 mm }
  join f on base.top { at = 900 mm }
  join g on base.top { at = 1000 mm }
  join h on base.top { at = 1100 mm }
  join i on base.top { at = 1200 mm }
  join j on base.top { at = 1300 mm }
  join k on base.top { at = 1400 mm }

  q = taper_bearing { size = "30208" }
  r = spacer { bore = 40 mm, d = 48 mm, length = 20 mm }
  s = circlip { d = 40 mm }
  t = cover { housing_bore = 80 mm, flange_d = 120 mm }
  u = open_cover { housing_bore = 80 mm, flange_d = 120 mm, bore = 42 mm }
  join q on base.top { at = 100 mm, across = 800 mm }
  join r on base.top { at = 300 mm, across = 800 mm }
  join s on base.top { at = 500 mm, across = 800 mm }
  join t on base.top { at = 700 mm, across = 800 mm }
  join u on base.top { at = 900 mm, across = 800 mm }

  l = hole { d = 10 mm, depth = 10 mm }
  m = counterbore { d = 10 mm, depth = 10 mm, head_d = 16 mm, head_depth = 5 mm }
  n = slot { width = 10 mm, length = 30 mm, depth = 5 mm }
  o = open_slot { width = 10 mm, length = 30 mm, depth = 5 mm }
  p = keyway { d = 40 mm, length = 30 mm }
  join l in base.top { at = 1500 mm }
  join m in base.top { at = 1600 mm }
  join n in base.top { at = 1700 mm }
  join o in base.top { at = 1800 mm }
  join p in base.top { at = 1900 mm }
}
"#;
    let (code, text) = verify("shelf", body);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("17 bodies placed"), "{text}");
    assert!(text.contains("strength not proven"), "{text}");
}

const PAIR: &str = "part cube {
  body = block { length = 10 mm, width = 10 mm, height = 10 mm }
}

part pair {
  a = cube {}
  b = cube {}
";

#[test]
fn two_pieces_cannot_share_space() {
    let (code, text) = verify(
        "pair",
        &format!("{PAIR}  join b on a {{ at = 4 mm }}\n}}\n"),
    );
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("pair.a and pair.b are in the same place"),
        "{text}"
    );
    let (code, text) = verify(
        "pair1",
        &format!("{PAIR}  join b on a {{ at = 10 mm }}\n}}\n"),
    );
    assert_eq!(code, 0, "{text}");
    let meant = format!("{PAIR}  join b on a {{ at = 4 mm, overlap = true }}\n}}\n");
    let (code, text) = verify("pair2", &meant);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_cut_that_misses_is_reported() {
    let plate = |word: &str| {
        format!(
            "use std/hole

part plate {{
  body = block {{ length = 100 mm, width = 60 mm, height = 10 mm }}
  hole = hole {{ d = 20 mm, depth = 10 mm }}
  join hole {word} body.top {{ at = 30 mm }}
}}
"
        )
    };
    let (code, text) = verify("miss", &plate("on"));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("hole.bore removes nothing"), "{text}");
    let (code, text) = verify("hits", &plate("in"));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn copies_carry_what_is_joined_to_them() {
    let body = "part post {
  body = cylinder { d = 10 mm, length = 50 mm }
}

part cap {
  body = cylinder { d = 14 mm, length = 5 mm }
}

part fence {
  base = block { length = 5 mm, width = 100 mm, height = 100 mm }
  posts = post {}
  caps = cap {}
  lost = cap {}
  join posts on base.end { across = 30 mm, count = 4 }
  join caps on posts.end
  join lost on base.end { lift = 200 mm }
}
";
    let (code, text) = verify("fence", body);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("10 bodies placed, 1 float free"), "{text}");
    assert!(
        text.contains("fence.lost: fence.lost touches nothing"),
        "{text}"
    );
}

#[test]
fn joins_that_disagree_say_by_how_much() {
    let body = format!("{PAIR}  join a, b\n  join b on a {{ at = 12 mm }}\n}}\n");
    let (code, text) = verify("pair3", &body);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("disagree about `b` by 2 mm"), "{text}");
}

#[test]
fn a_failed_check_shows_the_numbers() {
    let body = "part rod {
  bar = cylinder { d = 20 mm, length = 50 mm }
  check bar.length > 3 * bar.d, \"too short\"
}
";
    let (code, text) = verify("rod", body);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("too short"), "{text}");
    assert!(text.contains("50 mm") && text.contains("60 mm"), "{text}");
}

#[test]
fn mistakes_point_at_the_line_and_the_fix() {
    let cases = [
        ("bar = cylinder { d = 20 mm, length = 5 deg }", "length"),
        ("bar = cylinder { d = 20 mm }", "length"),
        (
            "bar = cylindr { d = 20 mm, length = 5 mm }",
            "did you mean `cylinder`?",
        ),
        ("bar = cylinder { d = 20 mm + 5 deg, length = 5 mm }", "deg"),
        ("x = y\n  y = x", "x"),
        ("x = 2\n  x = 3", "`x` is given twice"),
        (
            "a = cylinder { d = 2 mm, length = 5 mm }\n  b = cylinder { d = 2 mm, length = 5 mm }",
            "has no place",
        ),
    ];
    for (index, (line, wanted)) in cases.iter().enumerate() {
        let name = format!("wrong{index}");
        let (code, text) = verify(&name, &format!("part {name} {{\n  {line}\n}}\n"));
        assert_eq!(code, 2, "{line}: {text}");
        assert!(text.contains(wanted), "{line}: {text}");
        assert!(text.contains(&format!("{name}.arcl:")), "{line}: {text}");
        assert!(text.contains("fix:"), "{line}: {text}");
    }
}

#[test]
fn a_hole_goes_through_the_drawing() {
    let body = "use std/hole

part plate {
  cad = { views = [\"front\"], frame = false, dims = false }
  body = block { length = 100 mm, width = 10 mm, height = 60 mm }
  hole = hole { d = 20 mm, depth = 10 mm }
  join hole in body.front { at = 30 mm }
}
";
    let file = written("plate.arcl", &format!("arc 0.1.0\n\n{body}"));
    let out = written("plate.dxf", "");
    let done = arc(&["render", &file, "-o", &out]);
    assert!(done.status.success(), "{done:?}");
    let text = fs::read_to_string(&out).unwrap();
    let outline = |kind: &str| {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| **line == kind)
            .filter(|(at, _)| {
                lines
                    .iter()
                    .skip(*at)
                    .take(16)
                    .any(|near| *near == "OUTLINE")
            })
            .count()
    };
    assert_eq!(outline("CIRCLE"), 1);
    assert_eq!(outline("LINE"), 4);
}

#[test]
fn a_cut_face_is_hatched_on_both_sides_of_the_axis() {
    let body = "part ring {
  body = revolve {
    outline = [
      [0 mm, 30 mm], [35 mm, 30 mm], [35 mm, 36 mm], [14 mm, 36 mm], [14 mm, 49 mm], [12 mm, 46 mm],
      [10 mm, 49 mm], [8 mm, 46 mm], [8 mm, 36 mm], [0 mm, 36 mm]
    ]
  }
}
";
    let file = written("ring.arcl", &format!("arc 0.1.0\n\n{body}"));
    let out = written("ring.dxf", "");
    let done = arc(&["render", &file, "-o", &out]);
    assert!(done.status.success(), "{done:?}");
    let text = fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let hatch = lines.iter().position(|line| *line == "AcDbHatch").unwrap();
    let count = lines.iter().skip(hatch).position(|line| *line == "91");
    let faces = count.and_then(|at| lines.get(hatch + at + 1));
    assert_eq!(faces, Some(&"2"));
}

#[test]
fn a_change_shows_everything_it_moved() {
    let text = fs::read_to_string(root().join("tests/parts/shaft.arcl")).unwrap();
    let old = written("old_shaft.arcl", &text);
    let new = written(
        "new_shaft.arcl",
        &text.replace("length = 80 mm", "length = 90 mm"),
    );
    let done = arc(&["read", &new, "--since", &old]);
    let shown = String::from_utf8(done.stdout).unwrap();
    assert!(
        shown.contains("~ shaft.wheel.length = 80 mm -> 90 mm"),
        "{shown}"
    );
    assert!(shown.contains("~ shaft.collar at = "), "{shown}");
    assert!(!shown.contains("shaft.left"), "{shown}");
    let same = arc(&["read", &new, "--since", &new]);
    assert_eq!(same.stdout, b"0 differences\n");
}

#[test]
fn a_clash_names_its_line_and_place() {
    let (code, text) = verify(
        "crash",
        "part cube {
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part pair {
  one = cube {}
  two = cube {}
  join two on one { at = 5 mm }
}
",
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("crash.arcl:8 pair.one"), "{text}");
    assert!(text.contains("near ["), "{text}");
}

#[test]
fn a_sheet_that_left_its_design_is_found() {
    let text = fs::read_to_string(root().join("tests/parts/shaft.arcl")).unwrap();
    let file = written("kept_shaft.arcl", &text);
    for kind in ["dxf", "dwg", "svg"] {
        let sheet = file.replace(".arcl", &format!(".{kind}"));
        assert!(arc(&["render", &file, "--to", kind]).status.success());
        let held = arc(&["verify", &file, "--drawing", &sheet]);
        assert_eq!(held.status.code(), Some(0), "{kind}");
        let mut bytes = fs::read(&sheet).unwrap();
        bytes.push(b'\n');
        fs::write(&sheet, bytes).unwrap();
        let left = arc(&["verify", &file, "--drawing", &sheet]);
        assert_eq!(left.status.code(), Some(1), "{kind}");
    }
}

#[test]
fn a_sheet_holds_its_tables_and_notes() {
    let text = "part cover {
  name = \"Cover\"
  in teeth = 24
  body = cylinder { d = 80 mm, length = 12 mm }
  cad = {
    tables = [{ title = \"DATA\", rows = [[\"Teeth\", teeth], [{ split = [\"a\", \"b\"] }, { text = [\"one\", \"two\"] }]] }]
    notes = [\"Break sharp edges\", \"Paint grey\"]
    title = { widths = [60 mm, 40 mm], rows = [[{ show = \"name\", down = 2 }, { show = \"scale\" }], [\"Checked\"]] }
  }
}
";
    let file = written("cover.arcl", &format!("arc 0.1.0\n\n{text}"));
    let done = arc(&["render", &file, "--to", "svg"]);
    assert_eq!(done.status.code(), Some(0));
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(!said.contains("note:"), "{said}");
    let sheet = fs::read_to_string(file.replace(".arcl", ".svg")).unwrap();
    for wanted in [
        "DATA",
        ">24<",
        ">two<",
        "2. Paint grey",
        ">Cover<",
        ">Checked<",
    ] {
        assert!(sheet.contains(wanted), "{wanted}");
    }
    let wrong = written(
        "cover_wrong.arcl",
        &format!(
            "arc 0.1.0\n\n{}",
            text.replace("show = \"name\"", "show = \"nmae\"")
        ),
    );
    let done = arc(&["render", &wrong, "--to", "svg"]);
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(said.contains("there is no `nmae` to show"), "{said}");
}

#[test]
fn a_design_that_cannot_be_assembled_is_not_a_pass() {
    let body = "part shell {
  outer = block { length = 40 mm, width = 40 mm, height = 40 mm }
  inner = block { length = 24 mm, width = 24 mm, height = 24 mm, cut = true }
  join inner in outer.top { centred = true, lift = -8 mm }
}

part core {
  body = cylinder { d = 14 mm, length = 14 mm }
}

part sealed {
  shell = shell {}
  core = core {}
  join core in shell.outer.top { centred = true, lift = -13 mm }
}
";
    let file = written("locked.arcl", &format!("arc 0.1.0\n\n{body}"));
    let done = arc(&["verify", &file]);
    let text = [done.stdout, done.stderr].concat();
    let text = String::from_utf8(text).unwrap();
    assert_eq!(done.status.code(), Some(1), "{text}");
    assert!(text.contains("sealed.core"), "{text}");
    assert!(text.contains("no way in"), "{text}");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("locked-package");
    let done = arc(&["render", &file, "--package", "-o", out.to_str().unwrap()]);
    let text = [done.stdout, done.stderr].concat();
    let text = String::from_utf8(text).unwrap();
    assert_ne!(done.status.code(), Some(0), "{text}");
    assert!(text.contains("sealed.core"), "{text}");
}

#[test]
fn a_folder_draws_every_design_into_another_folder() {
    let home = std::env::temp_dir().join(format!("arc-folder-{}", std::process::id()));
    let deep = home.join("design/deep");
    fs::create_dir_all(&deep).unwrap();
    let part = |name: &str| {
        format!(
            "arc 0.1.0\n\npart {name} {{\n  body = cylinder {{ d = 20 mm, length = 30 mm }}\n}}\n"
        )
    };
    fs::write(home.join("design/pin.arcl"), part("pin")).unwrap();
    fs::write(deep.join("pin.arcl"), part("pin")).unwrap();
    let (rec, out) = (home.join("design"), home.join("out"));
    let done = arc(&[
        "render",
        rec.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    let drawn = [out.join("pin.dxf"), out.join("deep/pin.dxf")].map(|path| path.exists());
    fs::remove_dir_all(&home).unwrap();
    assert!(done.status.success(), "{done:?}");
    assert_eq!(drawn, [true, true]);
}

#[test]
fn parts_tilted_ten_different_ways_still_go_together() {
    let pairs: String = (0..10)
        .map(|k| {
            format!(
                "  one{k} = pair {{}}\n  join one{k} on base.body.end {{ across = {} mm, lift = 40 mm, count = 1, yaw = {} deg }}\n",
                60 * k + 40,
                8 * k + 4
            )
        })
        .collect();
    let body = format!(
        "part base {{\n  body = block {{ length = 10 mm, width = 80 mm, height = 1400 mm }}\n}}\n\npart pin {{\n  body = cylinder {{ d = 10 mm, length = 30 mm }}\n}}\n\npart sleeve {{\n  body = tube {{ d = 20 mm, bore = 10 mm, length = 20 mm }}\n}}\n\npart pair {{\n  pin = pin {{}}\n  sleeve = sleeve {{}}\n  join sleeve on pin.body {{ at = 5 mm }}\n}}\n\npart tilted {{\n  base = base {{}}\n{pairs}}}\n"
    );
    let (code, text) = verify("tilted", &body);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("no way"), "{text}");
}
