use std::fs;
use std::process::Command;

fn arc(name: &str, words: &[&str], body: &str) -> (i32, String) {
    let folder = crate::place::own(module_path!())
        .join("shoulder")
        .join(name);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.arcl"));
    fs::write(&file, format!("arc 0.1.0\n\n{body}")).unwrap();
    let (verb, rest) = words.split_first().unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&file)
        .args(rest)
        .current_dir(&folder)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

fn sheet(name: &str, body: &str) -> String {
    let (_, text) = arc(name, &["render", "--to", "dxf", "--out", "out.dxf"], body);
    let path = crate::place::own(module_path!())
        .join("shoulder")
        .join(name)
        .join("out.dxf");
    fs::read_to_string(path).unwrap_or_else(|_| panic!("{text}"))
}

const LINE: &str = "use std/gearbox

part line {
  shaft = line_shaft { d = 70 mm, hub_d = 105 mm, hub = 77 mm, step_d = 119 mm, collar = 47 mm, next = 128 mm, next_d = 75 mm, back_length = 84 mm, front_length = 60 mm, front_out = false, back_out = false, end_d = 60 mm, end_length = 80 mm }
}
";

#[test]
fn a_gearbox_shaft_sheet_has_fillets_reliefs_datums_and_geometric_tolerances() {
    let dxf = sheet("line", LINE);
    for wanted in [
        "2x R1.5",
        "DIN 509 - F 1 x 0.4",
        "gdt;h}%%v0.015%%v%%vA-B",
        "gdt;r}%%v{\\Fgdt;n}0.022",
        "gdt;i}%%v0.026%%v%%vA-B",
    ] {
        assert!(dxf.contains(wanted), "{wanted} is not on the shaft sheet");
    }
}

#[test]
fn a_motor_is_sized_by_the_mean_load_and_must_still_carry_the_peak() {
    let body = |peak: &str| {
        format!(
            "use std/motor

part start {{
  pick = motor_choice {{ power = 10.7 kW, peak = {peak}, speed = 14 rpm, low = 36, high = 896 }}
  check pick.motor.rated == 11 kW
  check pick.motor_load.power == {peak}
}}
"
        )
    };
    let (code, text) = arc("mean", &["verify"], &body("13.14 kW"));
    assert_eq!(code, 0, "{text}");
    let (code, text) = arc("peak", &["verify"], &body("25 kW"));
    assert!(code == 1 && text.contains("peak load"), "{text}");
}

#[test]
fn a_cover_spigot_carries_its_tolerance_on_the_sheet() {
    let body =
        "use std/support\n\npart cap {\n  lid = end_cap { d = 60 mm, outside = 110 mm }\n}\n";
    let dxf = sheet("cap", body);
    assert!(dxf.contains("%%c<> h8"), "the spigot has no fit");
}

const PINS: &str = "part base {
  body = block { length = 200 mm, width = 200 mm, height = 200 mm }
  one = cylinder { d = fit(30 mm, \"H7\"), length = 60 mm, cut = true }
  two = cylinder { d = fit(40 mm, \"H7\"), length = 60 mm, cut = true }
  join one in body.left { bottom = 50 mm, front = 100 mm }
  join two in body.front { bottom = LEVEL, left = 150 mm }
}
part pin {
  in d: length
  body = cylinder { d = fit(d, \"k6\"), length = 70 mm }
}
part unit {
  cad = { views = [VIEWS] }
  base = base {}
  a = pin { d = 30 mm }
  b = pin { d = 40 mm }
  join a.body in base.one.start
  join b.body in base.two.start
}
";

#[test]
fn an_assembly_that_leaves_out_a_fit_names_the_view_to_add_and_still_writes_its_sheet() {
    let words = ["render", "--to", "dxf", "--out", "out.dxf"];
    let one = PINS
        .replace("VIEWS", "\"section\"")
        .replace("LEVEL", "150 mm");
    let (code, text) = arc("blind", &words, &one);
    assert!(code == 0 && !text.contains("error: "), "{code} {text}");
    assert!(
        text.contains("no cut") && text.contains("`section_top`"),
        "{text}"
    );
    assert!(text.contains("out.dxf"), "{text}");
    let both = PINS
        .replace("VIEWS", "\"section\", \"section_top\"")
        .replace("LEVEL", "100 mm");
    let (code, text) = arc("seen", &words, &both);
    assert!(code == 0 && !text.contains("error: "), "{code} {text}");
}
