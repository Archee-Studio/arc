use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn pin(members: &str) -> String {
    format!(
        "use std.mcad.shape.{{cylinder, revolve}}\nuse std.paper.{{Paper, View, Mark}}\n\npart Pin() {{\n    bar = cylinder(d: 40 mm, length: 60 mm)\n    cap = cylinder(d: 60 mm, length: 10 mm)\n    join cap on bar.end\n{members}\n}}\n"
    )
}

fn run(source: &str, words: &[&str]) -> (i32, String) {
    let mut fs = MemFs::new();
    let wrote = fs.write_atomic("pin.arcl", source.as_bytes());
    assert!(wrote.is_ok(), "{wrote:?}");
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let out = run_cli(&words, &mut fs);
    (out.exit_code, out.stderr)
}

fn refused(members: &str, place: &str, wanted: &str) {
    let source = pin(members);
    let (built, said) = run(&source, &["build", "pin.arcl", "--emit", "svg"]);
    assert_ne!(built, EXIT_OK, "{members}\n{said}");
    let (checked, said) = run(&source, &["check", "pin.arcl"]);
    assert_ne!(checked, EXIT_OK, "{members}");
    assert!(said.contains(&format!("pin.arcl:{place}: ")) && said.contains(wanted), "{members}\n{said}");
}

#[test]
fn a_part_that_builds_passes() {
    let source = pin("    bore = cut(cylinder(d: 20 mm @ H7, length: 10 mm))\n    join bore in cap.end\n    paper = Paper { size: \"A3\", views: [View { from: \"front\" }] }");
    assert_eq!(run(&source, &["build", "pin.arcl", "--emit", "svg"]).0, EXIT_OK);
    assert_eq!(run(&source, &["check", "pin.arcl"]).0, EXIT_OK);
}

#[test]
fn what_build_refuses_check_refuses_with_its_place() {
    refused("    a = 4 mm / (bar.d - 40 mm)", "8:9", "division by zero");
    refused("    a = 40 mm\n    b = a.min", "9:9", "`.min` needs a size with a tolerance or a fit");
    refused("    require bar.d > 50 mm, \"too thin\"", "8:5", "too thin");
    refused("    hole = cut(cylinder(d: 5 mm, length: 5 mm))\n    join hole in bar.edn", "9:22", "it has start, end, side");
    refused(
        "    hole = cut(cylinder(d: 5 mm, length: 5 mm))\n    join hole in bar.end {\n        at = 300 mm\n    }",
        "8:5",
        "`pin.hole` removes nothing",
    );
    refused("    peg = cylinder(d: 0 mm - 4 mm, length: 5 mm)\n    join peg on cap.end", "8:20", "`d` must be more than zero");
    refused("    paper = Paper { views: [View { from: \"front\" }], marks: [Mark { of: \"baar\", sizes: [\"diameter\"] }] }", "8:74", "`baar`");
}

#[test]
fn a_part_that_needs_inputs_is_not_worked_out() {
    let source = "use std.mcad.shape.{cylinder}\npart Pin(d: Length) {\n    bar = cylinder(d: d, length: 60 mm)\n    require d > 50 mm, \"too thin\"\n}\n";
    assert_eq!(run(source, &["check", "pin.arcl"]).0, EXIT_OK);
}
