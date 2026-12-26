use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use arc_cad::{Camera, Ink, P2, Pass, Path2, Stroke, project};
use arc_design::{Library, design};

const NEAR: f64 = 0.01;

fn arc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap()
}

fn passed(args: &[&str]) -> Output {
    let out = arc(args);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {said}");
    out
}

fn folder(name: &str) -> PathBuf {
    let folder = crate::place::own(module_path!()).join(format!("lift_{name}"));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn outline(text: &str, camera: &str) -> Vec<Stroke> {
    let reader = |path: &str| (path == "part.arcl").then(|| text.to_owned());
    let library = Library::load("part.arcl", &reader).unwrap();
    let (made, bodies) = design(&library, None).unwrap();
    let camera = Camera::named(camera).unwrap();
    let mut strokes = project(&made, &bodies, camera, Pass::Outside);
    strokes.retain(|stroke| stroke.ink == Ink::Outline);
    strokes
}

fn points(strokes: &[Stroke]) -> Vec<P2> {
    let all: Vec<P2> = strokes
        .iter()
        .flat_map(|stroke| (0..=64).map(|step| stroke.path.at(f64::from(step) / 64.0)))
        .collect();
    let low = |pick: fn(&P2) -> f64| all.iter().map(pick).fold(f64::INFINITY, f64::min);
    let (x, y) = (low(|p| p.x), low(|p| p.y));
    all.iter().map(|p| P2::new(p.x - x, p.y - y)).collect()
}

fn beside(a: P2, b: P2, p: P2) -> f64 {
    let (wide, high) = (b.x - a.x, b.y - a.y);
    let size = wide.mul_add(wide, high * high).max(1e-18);
    let along = (p.x - a.x).mul_add(wide, (p.y - a.y) * high) / size;
    a.mix(b, along.clamp(0.0, 1.0)).to(p)
}

fn gap(path: &Path2, p: P2) -> f64 {
    let ends = path.at(0.0).to(p).min(path.at(1.0).to(p));
    match path {
        Path2::Line(a, b) => beside(*a, *b, p),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let turn = (p.y - center.y).atan2(p.x - center.x);
            let past = ((turn - from) * sweep.signum()).rem_euclid(std::f64::consts::TAU);
            if past <= sweep.abs() {
                (center.to(p) - radius).abs()
            } else {
                ends
            }
        }
        other => (0..256)
            .map(|step| f64::from(step) / 256.0)
            .map(|t| beside(other.at(t), other.at(t + 1.0 / 256.0), p))
            .fold(ends, f64::min),
    }
}

fn low(strokes: &[Stroke]) -> P2 {
    let ends = strokes
        .iter()
        .flat_map(|stroke| (0..=64).map(|step| stroke.path.at(f64::from(step) / 64.0)));
    ends.fold(P2::new(f64::INFINITY, f64::INFINITY), |low, p| {
        P2::new(low.x.min(p.x), low.y.min(p.y))
    })
}

fn farthest(from: &[Stroke], to: &[Stroke]) -> f64 {
    let by = low(to);
    points(from)
        .into_iter()
        .map(|p| P2::new(p.x + by.x, p.y + by.y))
        .map(|p| {
            to.iter()
                .map(|stroke| gap(&stroke.path, p))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn there_and_back(name: &str, text: &str, kind: &str) -> (String, String) {
    let folder = folder(&format!("{name}_{kind}"));
    let path = |file: &str| folder.join(file).to_str().unwrap().to_owned();
    let (first, sheet) = (path("first.arcl"), path(&format!("first.{kind}")));
    let (second, again) = (path("second.arcl"), path("second.dxf"));
    fs::write(&first, text).unwrap();
    passed(&["render", &first, "--to", kind, "-o", &sheet]);
    let read = passed(&["read", &sheet, "-o", &second]);
    passed(&["verify", &second]);
    passed(&["render", &second, "--to", "dxf", "-o", &again]);
    let found = fs::read_to_string(&second).unwrap();
    (found, String::from_utf8(read.stderr).unwrap())
}

fn same(text: &str, found: &str, pairs: &[(&str, &str)]) {
    for (before, after) in pairs {
        let (old, new) = (outline(text, before), outline(found, after));
        let off = farthest(&old, &new).max(farthest(&new, &old));
        assert!(off < NEAR, "{before}: {off} mm\n{found}");
    }
}

#[test]
fn a_turned_part_comes_back_from_its_sheet() {
    let text = include_str!("../parts/shaft.arcl");
    let (found, said) = there_and_back("turned", text, "dxf");
    same(text, &found, &[("front", "front"), ("top", "top")]);
    for wanted in [
        "d = 60 mm H7/k6, length = 80 mm",
        "d = 72 mm, length = 10 mm",
        "length = 63 mm",
        "at = 8 mm, around = 90 deg",
    ] {
        assert!(found.contains(wanted), "{wanted} in\n{found}");
    }
    assert!(said.contains("33 of 33 lines"), "{said}");
}

#[test]
fn a_part_with_a_relief_and_a_detail_view_comes_back() {
    let text = include_str!("../parts/spindle.arcl");
    let (found, said) = there_and_back("relief", text, "dxf");
    same(text, &found, &[("front", "front"), ("top", "top")]);
    assert!(found.contains("d = 39 mm, length = 3 mm"), "{found}");
    assert!(said.contains("enlarged detail"), "{said}");
}

#[test]
fn a_bent_plate_comes_back_with_its_holes() {
    let text = include_str!("../parts/bracket.arcl");
    let (found, _) = there_and_back("bent", text, "dxf");
    let views = [("front", "front"), ("top", "top"), ("left", "left")];
    same(text, &found, &views);
    assert_eq!(found.matches("hole { d = 11 mm, depth = 8 mm }").count(), 2);
    assert!(found.contains("thickness = 120 mm"), "{found}");
}

const PLATE: &str = "arc 0.1.0\n\nuse std/hole\n\npart plate {\n  body = extrude { length = 6 mm, outline = [[0 mm, 0 mm, 5 mm], [80 mm, 0 mm, 5 mm], [80 mm, 40 mm, 5 mm], [0 mm, 40 mm, 5 mm]] }\n  holes = hole { d = 9 mm, depth = 6 mm }\n  join holes in body.end { at = [20 mm, 60 mm], across = 20 mm }\n  cad = { views = [\"front\", \"right\"] }\n}\n";

#[test]
fn a_flat_plate_comes_back_from_dxf_and_from_dwg() {
    for kind in ["dxf", "dwg"] {
        let (found, _) = there_and_back("flat", PLATE, kind);
        same(PLATE, &found, &[("right", "right")]);
        assert!(found.contains("thickness = 6 mm"), "{found}");
        assert!(found.contains("d = 9 mm"), "{found}");
    }
}

#[test]
fn a_size_the_sheet_does_not_give_stays_open() {
    let folder = folder("open");
    let path = |file: &str| folder.join(file).to_str().unwrap().to_owned();
    let (first, sheet) = (path("first.arcl"), path("first.dxf"));
    let text = PLATE.replace("[\"front\", \"right\"]", "[\"right\"], auto = false");
    fs::write(&first, text).unwrap();
    passed(&["render", &first, "--to", "dxf", "-o", &sheet]);
    let out = passed(&["read", &sheet]);
    let found = String::from_utf8(out.stdout).unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(found.contains("in thickness: length"), "{found}");
    assert!(said.contains("thickness: not on the sheet"), "{said}");
}

#[test]
fn an_assembly_is_refused_and_not_guessed() {
    let folder = folder("many");
    let path = |file: &str| folder.join(file).to_str().unwrap().to_owned();
    let sheet = path("many.dxf");
    let many = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/cooling.arcl");
    passed(&["render", many, "--to", "dxf", "-o", &sheet]);
    let out = arc(&["read", &sheet]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("is not understood"), "{said}");
}
