mod make;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use arc_design::{Library, design};
use arc_solid::{Body, V3};
use make::{Part, part};

const RAYS: i32 = 37;

fn arc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap()
}

fn body(text: &str) -> Option<Body> {
    let reader = |path: &str| (path == "p.arcl").then(|| text.to_owned());
    let library = Library::load("p.arcl", &reader).ok()?;
    let (_, mut bodies) = design(&library, None).ok()?;
    (bodies.len() == 1).then(|| bodies.remove(0))
}

fn turns() -> Vec<[V3; 3]> {
    let ways = [V3::X, V3::Y, V3::Z, -V3::X, -V3::Y, -V3::Z];
    let pairs = ways.into_iter().flat_map(|x| ways.map(|y| (x, y)));
    pairs
        .filter(|(x, y)| x.dot(*y).abs() < 0.5)
        .map(|(x, y)| [x, y, x.cross(y)])
        .collect()
}

fn merged(spans: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from - last.1 < 1e-4 => last.1 = to,
            _ => out.push((from, to)),
        }
    }
    out.retain(|(from, to)| to - from > 1e-4);
    out
}

fn alike(a: &Body, b: &Body) -> bool {
    let (one, two) = (a.bounds().unwrap(), b.bounds().unwrap());
    let size = one.size();
    turns().into_iter().any(|[x, y, z]| {
        let turn = |v: V3| x * v.x + y * v.y + z * v.z;
        let far = turn(size);
        let wide = two.size();
        let same = (far.x.abs() - wide.x).abs() < 2e-3
            && (far.y.abs() - wide.y).abs() < 2e-3
            && (far.z.abs() - wide.z).abs() < 2e-3;
        let low = V3::new(far.x.min(0.0), far.y.min(0.0), far.z.min(0.0));
        let go = |p: V3| turn(p - one.low) - low + two.low;
        same && (0..3).all(|axis| {
            (0..RAYS * RAYS).all(|index| {
                let at = |slot: i32| (f64::from(slot) + 0.4137) / f64::from(RAYS);
                let (u, v) = (at(index / RAYS), at(index % RAYS));
                let (way, p) = match axis {
                    0 => (V3::X, V3::new(0.0, u * size.y, v * size.z)),
                    1 => (V3::Y, V3::new(u * size.x, 0.0, v * size.z)),
                    _ => (V3::Z, V3::new(u * size.x, v * size.y, 0.0)),
                };
                let from = one.low + p;
                let ours = merged(a.spans(from, way));
                let theirs = merged(b.spans(go(from), turn(way)));
                let held = ours.len() == theirs.len()
                    && ours
                        .iter()
                        .zip(&theirs)
                        .all(|(a, b)| (a.0 - b.0).abs() < 5e-3 && (a.1 - b.1).abs() < 5e-3);
                if !held && std::env::var("ARC_TELL").is_ok() {
                    println!("{x:?} {y:?} {from:?} {way:?} {ours:?} {theirs:?}");
                }
                held
            })
        })
    })
}

fn judged(folder: &Path, name: &str, own: &Part) -> (&'static str, String) {
    let path = |end: &str| {
        let file = folder.join(format!("{name}{end}"));
        file.to_str().unwrap().to_owned()
    };
    let (first, sheet, second) = (path(".arcl"), path(".dxf"), path(".back.arcl"));
    fs::write(&first, &own.text).unwrap();
    let Some(truth) = body(&own.text) else {
        return ("unmade", String::new());
    };
    if !arc(&["render", &first, "--to", "dxf", "-o", &sheet])
        .status
        .success()
    {
        return ("unmade", String::new());
    }
    let out = arc(&["read", &sheet, "-o", &second]);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return ("refused", said);
    }
    let found = fs::read_to_string(&second).unwrap();
    let right = body(&found).is_some_and(|found| alike(&truth, &found));
    let word = match (said.contains("whole: "), right) {
        (true, true) if said.contains("taken as square") => "whole, taken",
        (true, true) => "whole",
        (true, false) => "WRONG",
        (false, true) if said.contains("so does another") => "told, right",
        (false, false) if said.contains("so does another") => "told, other",
        _ => "partial",
    };
    (word, said)
}

fn number(name: &str, other: usize) -> usize {
    let value = std::env::var(name).ok();
    value.and_then(|text| text.parse().ok()).unwrap_or(other)
}

#[test]
fn a_random_part_comes_back_from_its_views() {
    let (first, count) = (number("ARC_SEED", 0), number("ARC_PARTS", 48));
    let folder: PathBuf = crate::place::own(module_path!()).join("rebuild");
    fs::create_dir_all(&folder).unwrap();
    let next = AtomicUsize::new(0);
    let rows: Vec<(usize, &'static str, &'static str, String)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut rows = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            return rows;
                        }
                        let seed = first + index;
                        let own = part(seed);
                        let (word, said) = judged(&folder, &format!("p{seed}"), &own);
                        rows.push((seed, word, own.kind, said));
                    }
                })
            })
            .collect();
        let all = hands.into_iter().flat_map(|hand| hand.join().unwrap());
        all.collect()
    });
    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rows = rows;
    rows.sort_by_key(|row| row.0);
    for (seed, word, kind, said) in &rows {
        *tally.entry(word).or_default() += 1;
        let last = said.lines().last().unwrap_or_default();
        println!("{seed} {kind}: {word}: {last}");
    }
    println!("{tally:?}");
    assert_eq!(tally.get("WRONG"), None, "{tally:?}");
    let held = |word: &str| tally.get(word).copied().unwrap_or(0);
    let made = count - held("unmade");
    let whole = held("whole") + held("whole, taken");
    assert!(10 * whole >= 7 * made, "{tally:?}");
}
