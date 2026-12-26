use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn arc(folder: &Path, cache: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(folder)
        .env("ARC_CACHE", cache)
        .args(args)
        .output()
        .unwrap()
}

fn render(folder: &Path, cache: &str, source: &str, kind: &str) -> Vec<u8> {
    let file = format!("sheet.{kind}");
    let out = arc(
        folder,
        cache,
        &["render", source, "--to", kind, "-o", &file],
    );
    assert!(out.status.success(), "{out:?}");
    let bytes = fs::read(folder.join(&file)).unwrap();
    fs::remove_file(folder.join(file)).unwrap();
    assert!(!bytes.is_empty());
    bytes
}

#[test]
fn imported_dimensions_reach_mass_rules_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("unit.arcl"),
        "arc 0.1.0\n\nuse bar\n\npart unit {\n  item = bar {}\n}\n",
    )
    .unwrap();
    fs::write(root.join("mass.arql"), "arc 0.1.0\n\nrule light {\n  for p in bar\n  check p.mass < 1 kg\n  say \"too heavy\"\n}\n").unwrap();
    fs::write(
        root.join("draw.arql"),
        "arc 0.1.0\n\nrule clean {\n  for f in size\n  check f.value > 0 mm\n}\n",
    )
    .unwrap();
    let mut previous = Vec::new();
    for length in [100, 10, 100] {
        fs::write(root.join("bar.arcl"), format!("arc 0.1.0\n\npart bar {{\n  material = \"steel\"\n  body = block {{ length = {length} mm, width = 100 mm, height = 100 mm }}\n}}\n")).unwrap();
        for (one, two) in [("mass.arql", "draw.arql"), ("draw.arql", "mass.arql")] {
            let args = ["verify", "unit.arcl", one, two];
            let cold = arc(root, "off", &args);
            assert_eq!(
                cold.status.code(),
                Some(i32::from(length == 100)),
                "{cold:?}"
            );
            let text =
                String::from_utf8([cold.stdout.clone(), cold.stderr.clone()].concat()).unwrap();
            assert!(
                text.contains("rule tests hold") && !text.contains("tested nothing"),
                "{text}"
            );
            assert_eq!(text.contains("too heavy"), length == 100);
            assert_eq!(arc(root, "cache", &args), cold);
        }
        let sheet = render(root, "cache", "unit.arcl", "dxf");
        assert_eq!(sheet, render(root, "off", "unit.arcl", "dxf"));
        assert_ne!(sheet, previous);
        previous = sheet;
    }
    assert!(fs::read_dir(root.join("cache")).unwrap().count() >= 2);
}

#[test]
fn both_seat_labels_survive_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("shaft.arcl"), "arc 0.1.0\n\npart shaft {\n  seat = cylinder { d = fit(40 mm, \"k6\"), length = 60 mm }\n  end = cylinder { d = fit(30 mm, \"h6\"), length = 40 mm }\n  join end.start on seat.end\n}\n").unwrap();
    for (kind, prefix) in [("svg", "⌀"), ("dxf", "%%c")] {
        let bytes = render(root, "off", "shaft.arcl", kind);
        let text = String::from_utf8_lossy(&bytes);
        let text = text.split("\nOBJECTS").next().unwrap();
        for label in ["40 k6", "30 h6"] {
            assert_eq!(
                text.matches(&format!("{prefix}{label}")).count(),
                1,
                "{kind} {label}"
            );
        }
    }
}
