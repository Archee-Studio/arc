use std::fs;
use std::path::Path;

use arc_compiler::check::faults;

fn std_text(path: &str) -> Option<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    fs::read_to_string(root.join(path)).ok()
}

fn lives(name: &str) -> Option<String> {
    (name == "cylinder").then(|| "std.mcad.shape".to_owned())
}

fn said(source: &str) -> Vec<String> {
    let read = |path: &str| {
        if path == "unit.arcl" {
            Some(source.to_owned())
        } else {
            std_text(path)
        }
    };
    let found = faults("unit.arcl", &read, &lives);
    found
        .iter()
        .map(|one| {
            let (line, col) = one.span().map_or((0, 0), |span| span.line_col(source));
            format!("{line}:{col} {one}")
        })
        .collect()
}

fn inside(member: &str) -> Vec<String> {
    said(&format!(
        "use std.mcad.shape.{{cylinder, revolve}}\nuse std.paper.{{Paper, View, Mark, Table}}\npart Pin() {{\n    {member}\n}}\n"
    ))
}

fn one(member: &str, expected: &str) {
    let found = inside(member);
    let alone = matches!(found.as_slice(), [only] if only.contains(expected));
    assert!(alone, "{member}\nwanted {expected}\ngot {found:#?}");
}

#[test]
fn a_right_part_is_accepted() {
    assert_eq!(
        inside("bar = cylinder(d: 40 mm, length: 60 mm)"),
        Vec::<String>::new()
    );
    assert_eq!(
        inside("size = bar.d + 1 mm\n    bar = cylinder(d: 40 mm, length: 60 mm)"),
        Vec::<String>::new()
    );
}

#[test]
fn a_wrong_unit_says_what_the_input_is() {
    one(
        "bar = cylinder(d: 40 kg, length: 60 mm)",
        "4:23 `d` of `cylinder` is a length, such as `40 mm`; this is a mass",
    );
    one(
        "bar = cylinder(d: 40, length: 60 mm)",
        "`d` of `cylinder` is a length, such as `40 mm`; this is a whole number",
    );
}

#[test]
fn a_wrong_input_names_the_nearest_and_lists_them_all() {
    let found = inside("bar = cylinder(d: 40 mm, len: 60 mm)");
    assert!(found.iter().any(|one| one.contains("`cylinder` has no `len`; did you mean `length`? it takes `d`, `length` and optionally `start_chamfer`")), "{found:#?}");
    one(
        "bar = cylinder(d: 40 mm)",
        "4:11 `cylinder` needs `length`; it takes `d`, `length`",
    );
}

#[test]
fn unknown_names_point_to_the_right_one() {
    one(
        "bar = cylnder(d: 40 mm, length: 60 mm)",
        "there is no function or part `cylnder` here; did you mean `cylinder`?",
    );
    one(
        "size = 40 mm\n    twice = sise * 2",
        "5:13 there is no name `sise` here; did you mean `size`?",
    );
    one(
        "size: Lenght = 40 mm",
        "there is no type `Lenght` here; did you mean `Length`?",
    );
    one(
        "bar = cylinder(d: 40 mm, length: 60 mm)\n    wide = bar.lenght",
        "`cylinder` has no `lenght`; did you mean `length`?",
    );
    let away = said("part Pin() {\n    bar = cylinder(d: 40 mm, length: 60 mm)\n}\n");
    assert!(
        matches!(away.as_slice(), [only] if only.contains("add `use std.mcad.shape.{cylinder}` at the top")),
        "{away:#?}"
    );
}

#[test]
fn a_wrong_import_names_the_nearest() {
    let name = said("use std.mcad.shape.{cylindr}\n");
    assert!(
        matches!(name.as_slice(), [only] if only.contains("1:21 `std.mcad.shape` has no `cylindr`; did you mean `cylinder`?")),
        "{name:#?}"
    );
    let file = said("use std.mcad.shapes.{cylinder}\n");
    assert!(
        matches!(file.as_slice(), [only] if only.contains("there is no file `std/mcad/shapes.arcl`")),
        "{file:#?}"
    );
}

#[test]
fn paper_settings_are_inputs_too() {
    one(
        "paper = Paper { sise: \"A3\" }",
        "`Paper` has no `sise`; did you mean `size`?",
    );
    one(
        "paper = Paper { views: [View { form: \"front\" }] }",
        "`View` has no `form`; did you mean `from`?",
    );
    one(
        "paper = Paper { marks: [Mark { diametr: \"bar\" }] }",
        "`Mark` has no `diametr`; did you mean `diameter`?",
    );
    one(
        "paper = Paper { tables: [Table { place: \"top right\", rows: [], widht: 3 mm }] }",
        "`Table` has no `widht`; did you mean `widths`?",
    );
}

#[test]
fn joins_name_their_options() {
    let bars =
        "a = cylinder(d: 40 mm, length: 60 mm)\n    b = cylinder(d: 40 mm, length: 60 mm)\n    ";
    one(
        &format!("{bars}join a on b.end {{ acros: 3 mm }}"),
        "a join takes no `acros`; did you mean `across`?",
    );
    one(
        &format!("{bars}join a on c.end"),
        "there is no part `c` here",
    );
}

#[test]
fn every_fault_is_told_at_once() {
    let found = inside(
        "a = cylinder(d: 40 kg, length: 60 mm)\n    b = cylinder(d: 40 mm, long: 60 mm)\n    c = nothing + 1",
    );
    assert!(found.len() >= 3, "{found:#?}");
}

fn files(folder: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "arcl")
            && !path.ends_with("package.arcl")
        {
            out.push(path);
        }
    }
}

#[test]
fn std_has_no_faults() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut all = Vec::new();
    files(&root.join("std"), &mut all);
    let mut wrong = Vec::new();
    for path in all {
        let Some(name) = path.strip_prefix(&root).ok().and_then(Path::to_str) else {
            continue;
        };
        let source = std_text(name).unwrap_or_default();
        for fault in faults(name, &std_text, &lives) {
            let (line, col) = fault.span().map_or((0, 0), |span| span.line_col(&source));
            wrong.push(format!("{name}:{line}:{col} {fault}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_inch_is_written_inch() {
    let found = inside("bar = cylinder(d: 1 inch, length: 2.5 inch)");
    assert!(found.is_empty(), "{found:#?}");
    for value in ["1 in", "cylinder(d: 1 in, length: 2 mm)"] {
        let source = format!("part Pin() {{\n    a = {value}\n    b = 2 mm\n}}\n");
        let parsed = arc_compiler::syntax::parse(&source);
        let told = parsed
            .errors
            .iter()
            .any(|error| error.to_string().contains("write `inch`"));
        assert!(told, "{value}: {:?}", parsed.errors);
    }
}

#[test]
fn an_unknown_fit_class_is_named() {
    one("size = 40 mm @ zz99", "ISO 286 has no fit class `zz99`; it knows c d e f g h js k");
    one("size = 40 mm @ H7/kk6", "ISO 286 has no fit class `kk6`");
    assert_eq!(inside("size = 40 mm @ H7/k6"), Vec::<String>::new());
}

#[test]
fn a_misspelled_setting_is_refused_with_the_right_words() {
    one(r#"paper = Paper { standard: "Tcvm" }"#, "`standard` of `Paper` cannot be `Tcvm`; did you mean `TCVN`?");
    one(r#"paper = Paper { size: "A33" }"#, "`size` of `Paper` cannot be `A33`; did you mean `A3`?");
    one(r#"paper = Paper { language: "enn" }"#, "did you mean `en`?");
    one(r#"paper = Paper { views: [View { from: "frnt" }] }"#, "did you mean `front`?");
    one(r#"paper = Paper { marks: [Mark { tolerance: "flatnes", value: 0.02 mm }] }"#, "did you mean `flatness`?");
    one(r#"paper = Paper { tables: [Table { place: "top rigth" }] }"#, "did you mean `top right`?");
    let right = r#"paper = Paper { standard: "iso", size: "A2", language: "vi", views: [View { from: "cover.top" }] }"#;
    assert_eq!(inside(right), Vec::<String>::new());
    assert_eq!(inside(r#"paper = Paper { standard: "uploads/ours.dwg" }"#), Vec::<String>::new());
}

#[test]
fn a_misspelled_setting_of_a_join_is_refused() {
    let join = |option: &str| {
        format!("bar = cylinder(d: 40 mm, length: 60 mm)\n    cap = cylinder(d: 60 mm, length: 10 mm)\n    join cap on bar.end {{\n        {option}\n    }}")
    };
    one(&join(r#"facing = "outt""#), "`facing` of a join cannot be `outt`; did you mean `out`?");
    one(&join(r#"fit = "H7/k6""#), "a join takes no `fit`: a fit belongs to the size: `d: 40 mm @ k6`");
    one(&join("nut = true"), "a join takes no `nut`: a nut is a part of its own");
    one(&join("mesh = 3 mm"), "`mesh` of a join is true or false, as in `join wheel on pinion { mesh = true }`; this is a length");
    one(&join("flip = \"yes\""), "`flip` of a join is true or false, as in `join ring on shaft { at = 40 mm, flip = true }`; this is a text");
    one(&join("lift = true"), "`lift` of a join is a length, as in");
}

#[test]
fn gearbox_imports_resolve_from_windows_paths() {
    let path = r"std\kits\gearbox\assembly.arcl";
    let read = |name: &str| std_text(&name.replace('\\', "/"));
    assert!(read(path).is_some());
    let wrong = faults(path, &read, &lives);
    assert!(wrong.is_empty(), "{wrong:?}");
}
