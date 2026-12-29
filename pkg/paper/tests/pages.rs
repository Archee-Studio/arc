use arc_paper::{Drawing, Model, PaperError, model};

const HEAD: &str = "arcl 0.1.0

use std.mcad.shape.{cylinder, revolve, tube}

use std.paper.drafting.{Asme, Drafting, Iso, Tcvn, drafting}

use std.paper.sheet.{Cad, Detail, Dim, Mark, Open, Style, Table, Title}

use std.paper.{Paper, View}

pub layer Shop: Drafting {
    general = \"H8 / h8\"
    hatch = [3, 2] mm
}

pub part Ring() {
    name = \"Ring\"
    material = \"C45\"
    disc = tube(d: 60 mm, bore: 20 mm @ H7, length: 18 mm, end_chamfer: 1 mm)
}

pub part Hub() {
    name = \"Hub\"
    shaft = cylinder(d: 20 mm @ h6, length: 80 mm)
    ring = Ring()
    join ring on shaft { at = 20 mm }
SHEET
}
";

const PIN: &str = "arcl 0.1.0

use std.mcad.shape.{cylinder}

use std.paper.{Paper, View}

pub part Pin() {
    rod = cylinder(d: 20 mm @ h6, length: SIZE)
    paper = Paper { size: \"A4\", views: [View { from: \"front\" }] }
}
";

const PLATE: &str = "arcl 0.1.0

use std.mcad.shape.{block, cylinder}

use std.paper.drafting.{Drafting, Iso, Line, drafting}

use std.paper.{Paper, View}

pub layer Shop: Drafting {
    outline = Line { name: \"BODY\", colour: 2, width: 0.8 mm }
}

pub part Plate() {
    body = block(length: 100 mm, width: 60 mm, height: 20 mm)
    hole_a = cut(cylinder(d: 16 mm, length: 20 mm))
    hole_b = cut(cylinder(d: 10 mm, length: 12 mm))
    join hole_a in body.top { left = 20 mm, front = 15 mm }
    join hole_b in body.top { right = 20 mm, back = 15 mm }
    paper = Paper { size: \"A4\", standard: provide { Iso, Shop } { drafting() }, views: [View { from: \"front\", cut: [\"hole_a\", \"hole_b\"] }, View { from: \"top\" }] }
}
";

const OLD: &str = "    cad = Cad { sheet: \"A3\", scale: 1, standard: \"TCVN\", language: \"en\", views: [\"front\", \"section_top\"], general: \"H8 / h8\", style: Style { hatch: [3, 2] mm }, limits: true, hidden: false, mend: false, shafts: false, teeth: false, requirements: false, heat: false, roughness: \"Ra 6.3\", open: [Open { of: \"ring\", view: \"front\", at: 0 mm, exclude: [\"shaft\"], outline: [[-12, -34], [12, -34], [12, 0], [-12, 0]] mm }], notes: [\"Clean all parts\"], tables: [Table { place: \"top right\", widths: [40, 20] mm, rows: [[\"Speed\", \"60\"]] }], title: Title { name: \"Hub\", number: \"A-01\", drawn: \"Ann\" } }";

const NEW: &str = "    paper = Paper { size: \"A3\", scale: 1, standard: provide { Tcvn, Shop } { drafting() }, language: \"en\", views: [View { from: \"front\" }, View { from: \"top\", cut: [\"axis\"] }, View { of: \"ring\", from: \"front\", cut: [\"axis\"], at: 0 mm, whole: [\"shaft\"], outline: [[-12, -34], [12, -34], [12, 0], [-12, 0]] mm }], marks: [Mark { ra: 6.3 }], notes: [\"Clean all parts\"], tables: [Table { place: \"top right\", widths: [40, 20] mm, rows: [[\"Speed\", \"60\"]] }], title: [[\"name\", \"Hub\"], [\"number\", \"A-01\"], [\"drawn\", \"Ann\"]] }";

fn read(sheet: &str) -> Result<Model, PaperError> {
    let source = HEAD.replace("SHEET", sheet);
    model("hub.arcl", &|_| Some(source.clone()))
}

fn paper(rest: &str) -> String {
    format!("    paper = Paper {{ size: \"A3\", {rest} }}")
}

fn svg(sheet: &str) -> String {
    let made = read(sheet).map(|model| model.draw().svg());
    assert!(made.is_ok(), "{sheet}: {:?}", made.err());
    made.unwrap_or_default()
}

fn refusal(rest: &str) -> String {
    let said = read(&paper(rest)).err().map(|err| err.to_string());
    said.unwrap_or_default()
}

fn pages(model: &Model) -> Vec<(String, Drawing)> {
    let made = model.pages();
    assert!(made.is_ok(), "{:?}", made.err());
    let made = made.unwrap_or_default().into_iter();
    made.map(|(name, page)| (name, page.draw())).collect()
}

#[test]
fn both_forms_give_the_same_drawing() {
    assert!(
        svg(OLD) == svg(NEW),
        "the paper form moved away from the cad form"
    );
}

#[test]
fn a_view_with_a_paper_is_a_page_of_its_own() {
    let own = "View { of: \"ring\", paper: \"A4\", from: \"front\", cut: \"axis\" }";
    let plain = svg(&paper("views: [View { from: \"front\" }]"));
    let sheet = paper(&format!("views: [View {{ from: \"front\" }}, {own}]"));
    let made = read(&sheet);
    assert!(made.is_ok(), "{:?}", made.err());
    let Ok(model) = made else { return };
    let pages = pages(&model);
    let names: Vec<&str> = pages.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["ring"]);
    let main = model.draw();
    assert!(main.svg() == plain, "the first sheet moved");
    let more: Vec<&Drawing> = pages.iter().map(|(_, page)| page).collect();
    let bytes = main.pdf_with(&more).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"), "the PDF has not two pages");
    assert!(more.iter().all(|page| page.svg().contains("Ring")));
}

#[test]
fn a_tolerance_is_read_from_the_number() {
    let text = |size: &str| {
        let source = PIN.replace("SIZE", size);
        let made = model("pin.arcl", &|_| Some(source.clone())).map(|model| model.draw().svg());
        assert!(made.is_ok(), "{:?}", made.err());
        made.unwrap_or_default()
    };
    assert!(text("80 mm +- 0.1 mm").contains("80 \u{b1}0.1"));
    assert!(text("80 mm (+0.03 mm / -0.01 mm)").contains("80.01 \u{b1}0.02"));
    assert!(!text("80 mm").contains("\u{b1}0.1"));
}

#[test]
fn the_standard_is_read_from_the_layer() {
    let on = |layers: &str| {
        svg(&paper(&format!(
            "standard: provide {{ {layers} }} {{ drafting() }}, views: [View {{ from: \"front\" }}]"
        )))
    };
    for name in ["Iso", "Tcvn", "Asme"] {
        let word = paper(&format!(
            "standard: \"{}\", views: [View {{ from: \"front\" }}]",
            name.to_uppercase()
        ));
        assert!(on(name) == svg(&word), "{name} differs as a layer and as a word");
    }
    assert!(on("Tcvn, Shop").contains("H8 / h8"));
}

#[test]
fn a_wrong_view_says_what_to_write() {
    for (rest, words) in [
        ("views: [View(from: \"front\")]", "write `View { … }`"),
        ("frame: true", "`Paper` has no `frame`"),
        ("views: [View { from: \"back\" }]", "no side `back`"),
        (
            "views: [View { from: \"left\", cut: \"axis\" }]",
            "cut from front or top",
        ),
        ("views: [View { paper: \"A4\" }]", "names its part in `of`"),
        ("views: [View { r: 5 mm }]", "name it in `of`"),
        ("views: [View { cut: [\"rng\"] }]", "did you mean `ring`"),
        ("marks: [Mark { of: \"rim\", sizes: [] }]", "which is not here"),
    ] {
        let said = refusal(rest);
        assert!(said.contains(words), "{rest}: {said}");
    }
}

#[test]
fn a_cut_through_parts_steps_and_lines_use_the_layer() {
    let made = model("plate.arcl", &|_| Some(PLATE.to_owned())).map(Model::draw);
    assert!(made.is_ok(), "{:?}", made.err());
    let Ok(drawing) = made else { return };
    assert!(drawing.svg().contains("A-A"));
    let bytes = drawing.dxf().unwrap_or_default();
    assert!(String::from_utf8_lossy(&bytes).contains("BODY"));
}

#[test]
fn a_part_says_its_own_facts() {
    let views = "views: [View { from: \"front\", cut: \"axis\" }]";
    let sheet = |fact: &str| {
        let source = HEAD
            .replace("SHEET", &paper(views))
            .replace("    material = \"C45\"", fact);
        let made = model("hub.arcl", &|_| Some(source.clone())).map(|model| model.draw().svg());
        assert!(made.is_ok(), "{:?}", made.err());
        made.unwrap_or_default()
    };
    let own = sheet("    whole = true");
    assert!(own == sheet("    cad = Cad { whole: true }"));
    assert!(own != sheet("    let whole = true"));
}
