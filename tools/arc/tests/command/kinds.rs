use std::fs;
use std::path::{Path, PathBuf};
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

fn place(name: &str) -> PathBuf {
    let place = crate::place::own(module_path!()).join("kinds").join(name);
    if place.exists() {
        fs::remove_dir_all(&place).unwrap();
    }
    fs::create_dir_all(&place).unwrap();
    place
}

fn files(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(path).unwrap())
        })
        .collect();
    out.sort();
    out
}

#[test]
fn many_kinds_match_single_calls() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let mut designs: Vec<PathBuf> = fs::read_dir(examples)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "arcl"))
        .collect();
    designs.sort();
    assert!(designs.len() >= 9, "{designs:?}");
    for design in &designs {
        let name = design.file_stem().unwrap().to_string_lossy().into_owned();
        let at = place(&name);
        let file = design.to_str().unwrap();
        let many = at.join("many.dxf");
        let (pass, text) = run(&[
            "render",
            file,
            "--to",
            "dxf,svg,png,pdf",
            "-o",
            many.to_str().unwrap(),
        ]);
        assert!(pass, "{name}: {text}");
        let mut lines = text.lines();
        for kind in ["dxf", "svg", "png", "pdf"] {
            let one = at.join(format!("one.{kind}"));
            let (pass, said) = run(&["render", file, "--to", kind, "-o", one.to_str().unwrap()]);
            assert!(pass, "{name}: {said}");
            let head = lines.next().unwrap();
            assert!(
                head.starts_with(&*arc_syntax::slashed(
                    &many.with_extension(kind).to_string_lossy()
                )),
                "{head}"
            );
            let alone = said.lines().next().unwrap();
            assert_eq!(
                head.split_once("  ").map(|(_, about)| about),
                alone.split_once("  ").map(|(_, about)| about)
            );
            let bytes = fs::read(&one).unwrap();
            assert!(!bytes.is_empty(), "{name} {kind}");
            assert_eq!(
                bytes,
                fs::read(many.with_extension(kind)).unwrap(),
                "{name} {kind}"
            );
        }
    }
}

#[test]
fn parts_solids_and_report_in_one_call() {
    let file = "tests/parts/gearbox.arcl";
    let all = place("all");
    let (pass, text) = run(&[
        "render",
        file,
        "--to",
        "dxf,svg,step,stl",
        "--parts",
        "--dossier",
        "typ",
        "-o",
        all.to_str().unwrap(),
    ]);
    assert!(pass, "{text}");
    let mut alone: Vec<(String, Vec<u8>)> = Vec::new();
    for kind in ["dxf", "svg", "step", "stl"] {
        let one = place(&format!("parts.{kind}"));
        let (pass, said) = run(&[
            "render",
            file,
            "--to",
            kind,
            "--parts",
            "-o",
            one.to_str().unwrap(),
        ]);
        assert!(pass, "{said}");
        alone.extend(files(&one));
    }
    let report = place("report");
    let (pass, said) = run(&[
        "render",
        file,
        "--dossier",
        "typ",
        "-o",
        report.to_str().unwrap(),
    ]);
    assert!(pass, "{said}");
    alone.extend(files(&report));
    alone.sort();
    assert_eq!(files(&all), alone);
    assert_eq!(text.matches("the dossier").count(), 1, "{text}");
}

#[test]
fn one_view_takes_one_kind() {
    let (pass, text) = run(&[
        "render",
        "tests/parts/shaft.arcl",
        "--view",
        "front",
        "--to",
        "dxf,png",
    ]);
    assert!(!pass);
    assert!(text.contains("give --to one kind"), "{text}");
    let (pass, text) = run(&[
        "render",
        "tests/parts/shaft.arcl",
        "--parts",
        "--to",
        "dxf,typ",
    ]);
    assert!(!pass);
    assert!(text.contains("--dossier typ"), "{text}");
}

#[test]
fn verify_writes_the_kinds_render_writes() {
    let file = "tests/parts/shaft.arcl";
    let checked = place("verify");
    let sheet = checked.join("shaft.dxf");
    let (pass, text) = run(&[
        "verify",
        file,
        "--to",
        "dxf,pdf,png",
        "-o",
        sheet.to_str().unwrap(),
    ]);
    let (alone_pass, alone) = run(&["verify", file]);
    assert_eq!(pass, alone_pass, "{text}");
    assert!(text.starts_with(&alone), "{text}");
    let drawn = place("verify.render");
    let (drew, said) = run(&[
        "render",
        file,
        "--to",
        "dxf,pdf,png",
        "-o",
        drawn.join("shaft.dxf").to_str().unwrap(),
    ]);
    assert!(drew, "{said}");
    for kind in ["dxf", "pdf", "png"] {
        let out = sheet.with_extension(kind);
        assert!(
            text.contains(&*arc_syntax::slashed(&out.to_string_lossy())),
            "{text}"
        );
        let made = fs::read(drawn.join(format!("shaft.{kind}"))).unwrap();
        assert_eq!(fs::read(&out).unwrap(), made, "{kind}");
    }
    assert!(!text.contains("warning: "), "{text}");
}

#[test]
fn verify_writes_even_when_a_check_fails() {
    let at = place("failing");
    let design = at.join("rod.arcl");
    fs::write(
        &design,
        "arc 0.1.0\n\npart rod {\n  bar = cylinder { d = 20 mm, length = 50 mm }\n  check bar.length > 3 * bar.d, \"too short\"\n}\n",
    )
    .unwrap();
    let file = design.to_str().unwrap();
    let (pass, text) = run(&["verify", file, "--to", "dxf"]);
    assert!(!pass, "{text}");
    assert!(text.contains("too short"), "{text}");
    assert!(at.join("rod.dxf").exists(), "{text}");
    assert!(text.contains("rod.dxf"), "{text}");
}

#[test]
fn verify_to_leaves_json_alone() {
    let (pass, text) = run(&["verify", "tests/parts/shaft.arcl", "--json", "--to", "dxf"]);
    assert!(!pass);
    assert!(text.contains("--json"), "{text}");
}
