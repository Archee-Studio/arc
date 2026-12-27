use std::fs;
use std::process::Command;

fn verified(name: &str, parts: &[String]) -> Vec<serde_json::Value> {
    let folder = crate::place::own(module_path!()).join("hand");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.dxf"));
    let body = parts.concat();
    let head = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$HANDSEED\n5\nFFFF\n0\nENDSEC\n";
    let layers = ["OUTLINE", "HIDDEN", "CENTER", "THIN", "DIM"].map(|name| {
        let own = handle();
        format!("0\nLAYER\n5\n{own}\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{name}\n70\n0\n62\n7\n6\nCONTINUOUS\n")
    });
    let own = handle();
    let table = format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n5\n{own}\n100\nAcDbSymbolTable\n70\n5\n{}0\nENDTAB\n0\nENDSEC\n",
        layers.concat()
    );
    let text = format!("{head}{table}0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n");
    fs::write(&file, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let told: serde_json::Value =
        serde_json::from_str(&said).unwrap_or_else(|_| panic!("{name}: {said}"));
    told["findings"].as_array().unwrap().clone()
}

fn blocks(found: &[serde_json::Value], kind: &str) -> Vec<String> {
    let own = found
        .iter()
        .filter(|one| one["kind"] == kind && one["sure"] == "measured");
    own.map(|one| one["say"].as_str().unwrap().to_owned())
        .collect()
}

fn handle() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0x100);
    format!("{:X}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn thing(kind: &str, layer: &str, class: &str, rest: &str) -> String {
    let own = handle();
    format!("0\n{kind}\n5\n{own}\n100\nAcDbEntity\n8\n{layer}\n100\n{class}\n{rest}")
}

fn line(layer: &str, a: (f64, f64), b: (f64, f64)) -> String {
    let rest = format!(
        "10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n",
        a.0, a.1, b.0, b.1
    );
    thing("LINE", layer, "AcDbLine", &rest)
}

fn boxed(layer: &str, a: (f64, f64), b: (f64, f64)) -> String {
    [
        line(layer, a, (b.0, a.1)),
        line(layer, (b.0, a.1), b),
        line(layer, b, (a.0, b.1)),
        line(layer, (a.0, b.1), a),
    ]
    .concat()
}

fn circle(layer: &str, at: (f64, f64), r: f64) -> String {
    let rest = format!("10\n{}\n20\n{}\n30\n0.0\n40\n{r}\n", at.0, at.1);
    thing("CIRCLE", layer, "AcDbCircle", &rest)
}

fn arc(layer: &str, at: (f64, f64), r: f64, (from, to): (f64, f64)) -> String {
    let rest = format!(
        "10\n{}\n20\n{}\n30\n0.0\n40\n{r}\n100\nAcDbArc\n50\n{from}\n51\n{to}\n",
        at.0, at.1
    );
    thing("ARC", layer, "AcDbCircle", &rest)
}

fn words(at: (f64, f64), text: &str) -> String {
    let rest = format!(
        "10\n{}\n20\n{}\n30\n0.0\n40\n3.5\n1\n{text}\n100\nAcDbText\n",
        at.0, at.1
    );
    thing("TEXT", "DIM", "AcDbText", &rest)
}

fn lead(tip: (f64, f64), end: (f64, f64)) -> String {
    let rest = format!(
        "3\nStandard\n71\n1\n72\n0\n73\n3\n76\n2\n10\n{}\n20\n{}\n30\n0.0\n10\n{}\n20\n{}\n30\n0.0\n",
        tip.0, tip.1, end.0, end.1
    );
    thing("LEADER", "DIM", "AcDbLeader", &rest)
}

fn note(tip: (f64, f64), end: (f64, f64), text: &str) -> String {
    [lead(tip, end), words((end.0, end.1 + 1.0), text)].concat()
}

fn size(a: (f64, f64), b: (f64, f64), turn: f64, value: f64) -> String {
    let own = handle();
    let line = if turn == 0.0 {
        (b.0, a.1 - 10.0)
    } else {
        (a.0 - 10.0, b.1)
    };
    format!(
        "0\nDIMENSION\n5\n{own}\n100\nAcDbEntity\n8\nDIM\n100\nAcDbDimension\n10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n70\n32\n42\n{value}\n3\nStandard\n100\nAcDbAlignedDimension\n13\n{}\n23\n{}\n33\n0.0\n14\n{}\n24\n{}\n34\n0.0\n50\n{turn}\n100\nAcDbRotatedDimension\n",
        line.0, line.1, line.0, line.1, a.0, a.1, b.0, b.1
    )
}

fn wide(from: f64, to: f64, y: f64) -> String {
    size((from, y), (to, y), 0.0, to - from)
}

fn high(from: f64, to: f64, x: f64) -> String {
    size((x, from), (x, to), 90.0, to - from)
}

fn stepped(top: f64) -> Vec<String> {
    vec![
        boxed("OUTLINE", (0.0, 0.0), (200.0, 100.0)),
        line("OUTLINE", (0.0, 10.0), (200.0, 10.0)),
        line("OUTLINE", (0.0, top), (200.0, top)),
        line("CENTER", (-5.0, 50.0), (205.0, 50.0)),
        circle("OUTLINE", (60.0, 30.0), 5.0),
        note((63.0, 34.0), (75.0, 45.0), "%%c10"),
        wide(0.0, 200.0, 0.0),
        wide(0.0, 60.0, 0.0),
        high(0.0, 100.0, 0.0),
        high(50.0, 90.0, 0.0),
        high(10.0, 30.0, 0.0),
    ]
}

#[test]
fn an_edge_facing_a_sized_edge_across_the_centre_line_is_placed() {
    let found = verified("facing", &stepped(90.0));
    assert!(blocks(&found, "no place").is_empty(), "{found:?}");
    let found = verified("lone", &stepped(88.0));
    assert_eq!(blocks(&found, "no place").len(), 1, "{found:?}");
}

fn bore(more: &[String]) -> Vec<String> {
    let mut out = vec![
        boxed("OUTLINE", (0.0, 0.0), (200.0, 80.0)),
        circle("OUTLINE", (70.0, 40.0), 15.0),
        circle("OUTLINE", (45.0, 60.0), 4.0),
        circle("OUTLINE", (95.0, 60.0), 4.0),
        note((74.0, 54.0), (110.0, 70.0), "%%c30"),
        note((98.0, 62.6), (130.0, 60.0), "2x %%c8"),
        wide(0.0, 200.0, 0.0),
        wide(0.0, 70.0, 0.0),
        high(0.0, 80.0, 0.0),
        high(0.0, 40.0, 0.0),
        high(0.0, 60.0, 0.0),
    ];
    out.extend_from_slice(more);
    out
}

#[test]
fn a_hole_facing_a_placed_hole_across_a_bore_axis_does_not_block() {
    let axis = line("CENTER", (70.0, -5.0), (70.0, 85.0));
    let sized = wide(0.0, 45.0, 0.0);
    let found = verified("axis", &bore(&[axis.clone(), sized.clone()]));
    assert!(blocks(&found, "no place").is_empty(), "{found:?}");
    assert!(
        found.iter().any(|one| one["kind"] == "no place"),
        "{found:?}"
    );
    let found = verified("axis_none", &bore(&[sized]));
    assert_eq!(blocks(&found, "no place").len(), 1, "{found:?}");
    let found = verified("axis_bare", &bore(&[axis]));
    assert_eq!(blocks(&found, "no place").len(), 2, "{found:?}");
}

fn tapered(large: &str) -> Vec<String> {
    let holes = [(30.0, 30.0), (130.0, 60.0)];
    let mut out = vec![boxed("OUTLINE", (0.0, 0.0), (160.0, 90.0))];
    for at in holes {
        out.push(circle("OUTLINE", at, 5.0));
        out.push(circle("OUTLINE", at, 5.2));
    }
    out.push(note((33.5, 33.6), (50.0, 45.0), "2x %%c10"));
    out.push(note((26.3, 33.7), (10.0, 50.0), large));
    out
}

#[test]
fn a_taper_hole_counts_each_of_its_two_circles_once() {
    let found = verified("taper", &tapered("2x %%c10.4"));
    assert!(blocks(&found, "count").is_empty(), "{found:?}");
    let found = verified("taper_wrong", &tapered("3x %%c10.4"));
    assert_eq!(blocks(&found, "count").len(), 1, "{found:?}");
}

fn cornered(text: &str) -> Vec<String> {
    vec![
        line("OUTLINE", (16.5, 0.0), (143.5, 0.0)),
        line("OUTLINE", (160.0, 16.5), (160.0, 73.5)),
        line("OUTLINE", (143.5, 90.0), (16.5, 90.0)),
        line("OUTLINE", (0.0, 73.5), (0.0, 16.5)),
        arc("OUTLINE", (16.5, 16.5), 16.5, (180.0, 270.0)),
        arc("OUTLINE", (143.5, 16.5), 16.5, (270.0, 360.0)),
        arc("OUTLINE", (143.5, 73.5), 16.5, (0.0, 90.0)),
        arc("OUTLINE", (16.5, 73.5), 16.5, (90.0, 180.0)),
        circle("OUTLINE", (50.0, 45.0), 16.5),
        circle("OUTLINE", (110.0, 45.0), 16.5),
        note((61.7, 56.7), (75.0, 70.0), text),
    ]
}

#[test]
fn a_round_corner_as_large_as_a_hole_is_not_counted_as_a_hole() {
    let found = verified("corner", &cornered("2x %%c33"));
    assert!(blocks(&found, "count").is_empty(), "{found:?}");
    let found = verified("corner_wrong", &cornered("3x %%c33"));
    assert_eq!(blocks(&found, "count").len(), 1, "{found:?}");
}

fn framed(text: &str) -> Vec<String> {
    let mut out = vec![boxed("OUTLINE", (0.0, 0.0), (180.0, 120.0))];
    for at in [(20.0, 20.0), (160.0, 20.0), (20.0, 100.0), (160.0, 100.0)] {
        out.push(circle("OUTLINE", at, 4.5));
    }
    out.push(note((22.0, 24.1), (28.0, 34.0), text));
    out.push(lead((155.5, 20.0), (40.0, 27.0)));
    out
}

#[test]
fn a_leader_that_ends_elsewhere_does_not_say_a_note_again() {
    let found = verified("framed", &framed("4x %%c9"));
    assert!(blocks(&found, "count").is_empty(), "{found:?}");
    let found = verified("framed_wrong", &framed("5x %%c9"));
    assert_eq!(blocks(&found, "count").len(), 1, "{found:?}");
}

fn tapped(half: f64) -> Vec<String> {
    let lines = [-half, half, -3.3, 3.3].map(|by| {
        let x = 60.0 + by;
        line("HIDDEN", (x, 140.0), (x, 160.0))
    });
    vec![
        boxed("OUTLINE", (0.0, 0.0), (160.0, 90.0)),
        circle("HIDDEN", (60.0, 45.0), 3.3),
        note((62.4, 47.4), (80.0, 60.0), "M8"),
        boxed("OUTLINE", (0.0, 120.0), (160.0, 160.0)),
        line("CENTER", (60.0, 115.0), (60.0, 165.0)),
        lines.concat(),
    ]
}

#[test]
fn a_thread_hidden_as_its_core_alone_agrees_with_its_side_view() {
    let found = verified("tapped", &tapped(4.0));
    assert!(blocks(&found, "views disagree").is_empty(), "{found:?}");
    let found = verified("tapped_wrong", &tapped(9.0));
    assert_eq!(blocks(&found, "views disagree").len(), 1, "{found:?}");
}

fn drafted(half: f64) -> Vec<String> {
    let lines = [-half, half].map(|by| {
        let x = 60.0 + by;
        line("HIDDEN", (x, 140.0), (x, 160.0))
    });
    vec![
        boxed("OUTLINE", (0.0, 0.0), (160.0, 90.0)),
        circle("HIDDEN", (60.0, 45.0), 5.0),
        line("HIDDEN", (30.0, 0.0), (30.0, 20.0)),
        line("HIDDEN", (90.0, 0.0), (90.0, 20.0)),
        boxed("OUTLINE", (0.0, 120.0), (160.0, 160.0)),
        line("CENTER", (60.0, 115.0), (60.0, 165.0)),
        line("HIDDEN", (55.0, 120.0), (55.0, 130.0)),
        line("HIDDEN", (65.0, 120.0), (65.0, 130.0)),
        lines.concat(),
    ]
}

#[test]
fn an_edge_a_hair_off_its_twin_in_the_other_view_is_that_edge() {
    let found = verified("drafted", &drafted(29.92));
    assert!(blocks(&found, "views disagree").is_empty(), "{found:?}");
    let found = verified("drafted_wrong", &drafted(28.0));
    assert_eq!(blocks(&found, "views disagree").len(), 1, "{found:?}");
}

fn broken(text: &str) -> Vec<String> {
    let mut out = vec![
        boxed("OUTLINE", (0.0, 0.0), (160.0, 90.0)),
        arc("THIN", (40.0, 45.0), 4.0, (95.0, 5.0)),
        arc("OUTLINE", (40.0, 45.0), 3.3, (310.0, 161.0)),
        circle("OUTLINE", (110.0, 45.0), 3.3),
        note((38.6, 48.8), (30.0, 70.0), text),
        boxed("OUTLINE", (0.0, 120.0), (160.0, 200.0)),
    ];
    for x in [36.7, 43.3, 106.7, 113.3] {
        out.push(line("HIDDEN", (x, 120.0), (x, 140.0)));
        out.push(line("HIDDEN", (x, 180.0), (x, 200.0)));
    }
    out
}

#[test]
fn a_thread_half_lost_in_a_broken_out_section_counts_with_its_twin_behind() {
    let found = verified("broken", &broken("4x M8"));
    assert!(blocks(&found, "count").is_empty(), "{found:?}");
    let found = verified("broken_wrong", &broken("6x M8"));
    assert_eq!(blocks(&found, "count").len(), 1, "{found:?}");
}
