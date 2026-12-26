mod agent;
mod knurl;
mod verdict;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use acadrust::{DxfReader, DxfWriter};
use arc_geom::sheet::{Ask, Diff, diff, snapshot};
use arc_geom::sheet::{Mark, Sheet};
use arc_geom::{BBox, Point};
use serde_json::{Value, json};

const EXAMPLES: [&str; 5] = ["bracket", "cooling", "gearbox", "shaft", "spindle"];

fn made(name: &str, kind: &str, dir: &Path) -> PathBuf {
    let source = format!("{}/tests/parts/{name}.arcl", env!("CARGO_MANIFEST_DIR"));
    let out = dir.join(format!("{name}.{kind}"));
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", &source, "--to", kind, "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    out
}

fn read(file: &Path, view: Option<&str>) -> Sheet {
    arc_drawing::scene(file, view).unwrap().unwrap()
}

fn top(sheet: &Sheet) -> impl Iterator<Item = &arc_geom::sheet::Item> {
    sheet.items.iter().chain(sheet.model.iter().flatten())
}

fn records(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix(' '))
        .filter_map(|line| line.split(' ').next())
        .filter(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect()
}

fn counted(line: &str) -> usize {
    line.split(", ")
        .filter_map(|part| {
            let (many, kind) = part.split_once(' ')?;
            let known = [
                "line", "polyline", "circle", "arc", "ellipse", "spline", "point", "solid",
            ];
            known
                .contains(&kind.trim_end_matches('s'))
                .then(|| many.parse::<usize>().unwrap())
        })
        .sum()
}

fn fills(text: &str) -> usize {
    let lines = text.lines().filter(|line| line.starts_with("hatches"));
    lines
        .filter_map(|line| line.strip_suffix(": read a region, a part or their layer for each"))
        .filter_map(|line| line.rsplit(' ').next()?.parse::<usize>().ok())
        .sum()
}

fn told_in_views(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            line.starts_with("view ")
                || line.starts_with("outside the views")
                || line.starts_with("on the paper")
        })
        .map(counted)
        .sum()
}

fn cells(text: &str) -> Vec<&str> {
    let tables = text.lines().filter_map(|line| line.strip_prefix("table "));
    let placed = tables.filter_map(|own| own.split(' ').next());
    let placed = placed.filter(|word| word.bytes().all(|b| b.is_ascii_hexdigit()));
    let rows = text.lines().filter_map(|line| line.strip_prefix(" | "));
    rows.flat_map(|row| row.split(" | "))
        .filter(|cell| !cell.starts_with('"'))
        .filter_map(|cell| cell.split(' ').next())
        .filter(|word| *word != "-")
        .chain(placed)
        .collect()
}

fn cut(text: &str) -> usize {
    text.lines()
        .filter_map(|line| line.strip_prefix(" +")?.split_once(" more not listed"))
        .map(|(many, _)| many.parse::<usize>().unwrap())
        .sum()
}

#[test]
fn every_entity_is_listed_or_counted_in_dxf_and_dwg() {
    let dir = tempfile::tempdir().unwrap();
    let mut seen = 0;
    for name in EXAMPLES {
        for kind in ["dxf", "dwg"] {
            let file = made(name, kind, dir.path());
            for view in [Some("Model"), None] {
                let sheet = read(&file, view);
                let total = sheet.entities().count();
                let whole = snapshot(&sheet, &Ask::default()).unwrap();
                let again = snapshot(&read(&file, view), &Ask::default()).unwrap();
                assert_eq!(whole, again, "{name} {kind}");
                let mut listed = records(&whole.text);
                listed.extend(cells(&whole.text));
                assert_eq!(listed.len(), whole.listed, "{name} {kind}\n{}", whole.text);
                assert_eq!(whole.listed + whole.counted, total, "{name} {kind}");
                let inner: usize = sheet.blocks.iter().map(|own| own.items.len()).sum();
                assert_eq!(
                    listed.len()
                        + cut(&whole.text)
                        + told_in_views(&whole.text)
                        + fills(&whole.text)
                        + inner,
                    total,
                    "{name} {kind}\n{}",
                    whole.text
                );

                let [x0, y0, x1, y1] = [-1e9, -1e9, 1e9, 1e9];
                let ask = Ask {
                    region: Some(BBox {
                        min: Point::new(x0, y0),
                        max: Point::new(x1, y1),
                    }),
                    most: Some(usize::MAX),
                    ..Ask::default()
                };
                let full = snapshot(&sheet, &ask).unwrap();
                let got: BTreeSet<&str> = records(&full.text).into_iter().collect();
                let want: BTreeSet<&str> =
                    top(&sheet).map(|item| item.look.handle.as_str()).collect();
                assert_eq!(got, want, "{name} {kind}");
                assert_eq!(full.listed, top(&sheet).count());
                seen += full.listed;
            }
        }
    }
    assert!(seen > 5000, "{seen}");
}

#[test]
fn a_dashed_line_is_one_record() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = read(&made("gearbox", "dxf", dir.path()), Some("Model"));
    let ask = Ask {
        layer: Some("CENTER"),
        ..Ask::default()
    };
    let text = snapshot(&sheet, &ask).unwrap().text;
    let index = sheet.layers.iter().position(|own| own.name == "CENTER");
    let lines = top(&sheet)
        .filter(|own| usize::try_from(own.look.layer).ok() == index)
        .filter(|own| matches!(own.mark, Mark::Line(_)))
        .count();
    assert!(lines > 50);
    assert!(
        text.contains(&format!(
            "lines on layer \"CENTER\", linetype \"CENTER\", {lines}:"
        )),
        "{text}"
    );
}

#[test]
fn a_shaft_reads_as_an_engineer_sees_it() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = read(&made("spindle", "dwg", dir.path()), Some("Model"));
    let text = snapshot(&sheet, &Ask::default()).unwrap().text;
    let views = text.lines().filter(|line| line.starts_with("view "));
    assert_eq!(views.count(), 3, "{text}");
    for want in [
        "linear 62 \"Ø62\" from ",
        "linear 14 \"14 N9 0/-0.043\"",
        "linear 15 but written as \"3\"",
        "\"↗ | 0.02 | A-B\"",
        "\"Ra 1.6\"",
        "\"2x 1.5 x 45°\"",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    let handles: BTreeMap<&str, &Mark> = top(&sheet)
        .map(|item| (item.look.handle.as_str(), &item.mark))
        .collect();
    let size = text
        .lines()
        .find(|line| line.contains("linear 62 "))
        .unwrap();
    let ends: Vec<&str> = size.split(" on ").skip(1).collect();
    let level = |words: &str| {
        let mut found = words
            .split([' ', ','])
            .filter_map(|own| match handles.get(own) {
                Some(Mark::Line([_, a, _, b])) if (a - b).abs() < 1e-9 => Some(*a),
                _ => None,
            });
        found.next().unwrap()
    };
    assert!(
        ((level(ends[0]) - level(ends[1])).abs() - 62.0).abs() < 1e-6,
        "{size}"
    );
}

struct Bench {
    bytes: Vec<u8>,
    kind: &'static str,
    dir: tempfile::TempDir,
}

impl Bench {
    fn sheet(&self, bytes: &[u8]) -> Sheet {
        let file = self.dir.path().join(format!("now.{}", self.kind));
        std::fs::write(&file, bytes).unwrap();
        read(&file, Some("Model"))
    }

    fn run(&self, op: &Value) -> (Diff, Vec<u8>) {
        let mut op = op.clone();
        op["id"] = json!("one");
        let ops = [serde_json::from_value(op.clone()).unwrap()];
        let edited = arc::sheet_edit(&self.bytes, self.kind, Some("Model"), &ops).unwrap();
        assert!(edited.dropped.is_empty(), "{op}: {:?}", edited.dropped);
        let own = diff(&self.sheet(&self.bytes), &self.sheet(&edited.bytes));
        (own, edited.bytes)
    }
}

fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn spot(x: f64, y: f64) -> String {
    format!("{},{}", number(x), number(y))
}

fn handle(sheet: &Sheet, wanted: impl Fn(&Mark) -> bool) -> String {
    let found = sheet.items.iter().find(|item| wanted(&item.mark)).unwrap();
    found.look.handle.clone()
}

#[test]
fn each_kind_of_op_gives_its_own_diff() {
    for kind in ["dxf", "dwg"] {
        let dir = tempfile::tempdir().unwrap();
        let bytes = std::fs::read(made("spindle", kind, dir.path())).unwrap();
        let bench = Bench { bytes, kind, dir };
        let was = bench.sheet(&bench.bytes);
        let line = handle(&was, |mark| matches!(mark, Mark::Line(_)));
        let arc = handle(&was, |mark| matches!(mark, Mark::Arc { .. }));
        let sign = handle(
            &was,
            |mark| matches!(mark, Mark::Insert(own) if own.block == "ARC_FINISH"),
        );
        let text = handle(&was, |mark| matches!(mark, Mark::Text(_)));
        let mark = |wanted: &String| {
            let own = was.items.iter().find(|item| item.look.handle == *wanted);
            own.unwrap().mark.clone()
        };
        let (Mark::Line([x0, y0, x1, y1]), Mark::Arc { centre, .. }) = (mark(&line), mark(&arc))
        else {
            panic!("a line and an arc");
        };
        let on = |kind: &str, handles: &[&String], params: Value| json!({"kind": kind, "handles": handles, "params": params});
        let new = json!({"t": "L", "layer": "OUTLINE", "p": [0, 0, 10, 0]});
        let cases = [
            (
                on("move", &[&line, &arc], json!({"dx": 5, "dy": -2.5})),
                [0, 0, 2, 0],
                format!("~ 1 line, 1 arc: moved 5,-2.5: {line} {arc}\n"),
            ),
            (
                on("copy", &[&line], json!({"dx": 5, "dy": 0})),
                [1, 0, 0, 0],
                format!(
                    "on layer \"OUTLINE\": {} > {}\n",
                    spot(x0 + 5.0, y0),
                    spot(x1 + 5.0, y1)
                ),
            ),
            (
                on("delete", &[&line, &arc, &text], json!({})),
                [0, 3, 0, 0],
                format!("- 1 line on layer \"OUTLINE\": {line}\n"),
            ),
            (
                on("rotate", &[&line], json!({"angle": 90, "cx": 0, "cy": 0})),
                [0, 0, 1, 0],
                format!(
                    "~ line {line}: {} > {} => {} > {}\n",
                    spot(x0, y0),
                    spot(x1, y1),
                    spot(-y0, x0),
                    spot(-y1, x1)
                ),
            ),
            (
                on("scale", &[&arc], json!({"factor": 2, "cx": 0, "cy": 0})),
                [0, 0, 1, 0],
                format!(
                    "r7 from 90 to 270 deg => {} r14 from 90 to 270 deg\n",
                    spot(2.0 * centre[0], 2.0 * centre[1])
                ),
            ),
            (
                on(
                    "mirror",
                    &[&line],
                    json!({"x0": 0, "y0": 0, "x1": 0, "y1": 1}),
                ),
                [0, 0, 1, 0],
                format!("~ line {line}: moved {},0\n", number(-2.0 * x0)),
            ),
            (
                on(
                    "set_props",
                    &[&line],
                    json!({"color": 1, "layer": "HIDDEN", "lineweight": 35}),
                ),
                [0, 0, 1, 0],
                format!(
                    "~ line {line}: layer \"OUTLINE\" => \"HIDDEN\"; color by layer => 1; weight by layer => 0.35 mm\n"
                ),
            ),
            (
                on(
                    "create",
                    &[],
                    json!({"cmd": "line", "items": [new], "new_handles": ["~1"]}),
                ),
                [1, 0, 0, 0],
                "on layer \"OUTLINE\": 0,0 > 10,0\n".to_owned(),
            ),
            (
                on(
                    "replace",
                    &[&arc],
                    json!({"cmd": "offset", "distance": 2, "new_handles": ["~1"]}),
                ),
                [1, 0, 0, 0],
                "+ arc ".to_owned(),
            ),
            (
                on(
                    "layer",
                    &[],
                    json!({"action": "rename", "name": "OUTLINE", "new_name": "EDGE"}),
                ),
                [0, 0, 0, 1],
                "~ layer \"OUTLINE\" is now named \"EDGE\"\n".to_owned(),
            ),
            (
                on("layer", &[], json!({"action": "lock", "name": "DIM"})),
                [0, 0, 0, 1],
                "~ layer \"DIM\": unlocked => locked\n".to_owned(),
            ),
            (
                on("group", &[&line], json!({"action": "split"})),
                [0, 0, 0, 1],
                "- group ".to_owned(),
            ),
            (
                on("group", &[&line, &text], json!({"action": "make"})),
                [0, 0, 0, 1],
                format!(": {line} {text}\n"),
            ),
            (
                on("att", &[&sign], json!({"tag": "VALUE", "value": "Ra 3.2"})),
                [0, 0, 1, 0],
                "\"VALUE\"=\"Ra 0.8\" => ".to_owned(),
            ),
        ];
        for (op, [added, removed, changed, other], want) in cases {
            let (own, _) = bench.run(&op);
            assert_eq!(
                [own.added, own.removed, own.changed, own.other],
                [added, removed, changed, other],
                "{kind} {op}\n{}",
                own.text
            );
            assert!(own.text.contains(&want), "{kind} {op}\n{want}{}", own.text);
        }
    }
}

#[test]
fn an_edit_that_changes_nothing_gives_an_empty_diff() {
    for (name, kind) in [("spindle", "dxf"), ("spindle", "dwg"), ("gearbox", "dxf")] {
        let dir = tempfile::tempdir().unwrap();
        let bytes = std::fs::read(made(name, kind, dir.path())).unwrap();
        let mut bench = Bench { bytes, kind, dir };
        let start = bench.sheet(&bench.bytes);
        let line = handle(&start, |mark| matches!(mark, Mark::Line(_)));
        let still = json!({"kind": "move", "handles": [line], "params": {"dx": 0, "dy": 0}});
        let (own, _) = bench.run(&still);
        assert!(own.is_empty(), "{name} {kind}\n{}", own.text);
        assert_eq!(own.text, "nothing changed\n");
        for dx in [7.25, -7.25] {
            let step = json!({"kind": "move", "handles": [line], "params": {"dx": dx, "dy": 0}});
            let (own, bytes) = bench.run(&step);
            assert_eq!(own.changed, 1, "{}", own.text);
            bench.bytes = bytes;
        }
        let back = diff(&start, &bench.sheet(&bench.bytes));
        assert!(back.is_empty(), "{name} {kind}\n{}", back.text);
    }
}

#[test]
fn a_detached_reference_leaves_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let file = made("spindle", "dxf", dir.path());
    let mut doc = DxfReader::from_file(&file).unwrap().read().unwrap();
    doc.block_records
        .get_mut("ARC_FINISH")
        .unwrap()
        .flags
        .is_xref = true;
    let bench = Bench {
        bytes: DxfWriter::new(&doc).write_to_vec().unwrap(),
        kind: "dxf",
        dir,
    };
    let op = json!({"kind": "xref", "params": {"action": "detach", "name": "ARC_FINISH"}});
    let (own, _) = bench.run(&op);
    assert_eq!(
        (own.added, own.removed, own.other),
        (0, 3, 1),
        "{}",
        own.text
    );
    assert!(
        own.text
            .contains("- block definition \"ARC_FINISH\" is not used any more"),
        "{}",
        own.text
    );
}

#[test]
fn text_an_edit_writes_stays_in_its_quotes() {
    let hostile = "x\" height 9\n+ line 77 on layer \"0\"\u{202e}\u{2028}- group 36";
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(made("spindle", "dxf", dir.path())).unwrap();
    let bench = Bench {
        bytes,
        kind: "dxf",
        dir,
    };
    let item = json!({"t": "T", "layer": "TEXT", "p": [1, 1], "s": hostile, "ht": 5});
    let op = json!({"kind": "create", "params": {"cmd": "text", "items": [item], "new_handles": ["~1"]}});
    let (own, bytes) = bench.run(&op);
    let whole = snapshot(&bench.sheet(&bytes), &Ask::default())
        .unwrap()
        .text;
    for text in [own.text, whole] {
        assert!(text.contains("x\\\" height 9"), "{text}");
        assert!(!text.contains(['\u{202e}', '\u{2028}']), "{text}");
        assert!(!text.lines().any(|line| line.starts_with("+ line 77")));
        assert!(!text.lines().any(|line| line.starts_with("- group")));
    }
}

const fn tokens(text: &str) -> usize {
    text.len() * 2 / 5
}

fn median(mut run: impl FnMut()) -> Duration {
    let mut all: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed()
        })
        .collect();
    all.sort();
    all[10]
}

#[test]
#[ignore = "prints sizes and times; run it by name with --ignored --nocapture"]
fn measure() {
    let dir = tempfile::tempdir().unwrap();
    for name in EXAMPLES {
        let file = made(name, "dxf", dir.path());
        let bytes = std::fs::read(&file).unwrap();
        let bench = Bench {
            bytes,
            kind: "dxf",
            dir: tempfile::tempdir().unwrap(),
        };
        let was = bench.sheet(&bench.bytes);
        let line = handle(&was, |mark| matches!(mark, Mark::Line(_)));
        let op = json!({"kind": "move", "handles": [line], "params": {"dx": 5, "dy": 0}});
        let now = bench.sheet(&bench.run(&op).1);
        let part = was
            .bundles
            .iter()
            .max_by_key(|own| own.len())
            .map_or(line, |own| own[0].clone());
        let ask = Ask {
            part: Some(&part),
            ..Ask::default()
        };
        let scene = serde_json::to_string(&was).unwrap();
        println!(
            "{name}: {} entities, scene {} bytes ~{} tokens",
            was.entities().count(),
            scene.len(),
            tokens(&scene)
        );
        let told = |what: &str, text: &str, time: Duration| {
            println!(
                "  {what}: {} bytes ~{} tokens, {}x fewer, {time:?}",
                text.len(),
                tokens(text),
                tokens(&scene) / tokens(text)
            );
        };
        let whole = snapshot(&was, &Ask::default()).unwrap().text;
        let time = median(|| drop(snapshot(&was, &Ask::default())));
        told("overview", &whole, time);
        if let Ok(own) = snapshot(&was, &ask) {
            told("part", &own.text, median(|| drop(snapshot(&was, &ask))));
        }
        let time = median(|| drop(diff(&was, &now)));
        told("diff", &diff(&was, &now).text, time);
    }
}
