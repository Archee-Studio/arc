use std::fs;
use std::process::Command;

use acadrust::entities::{
    Block, BlockEnd, Circle, EntityType, Insert, Leader, LeaderContentType, Line, MultiLeader, Text,
};
use acadrust::{
    BlockRecord, CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle, Vector3,
};

fn at(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn spot(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    path.to_str().unwrap().to_owned()
}

#[derive(Default)]
struct Sheet {
    doc: CadDocument,
}

impl Sheet {
    fn add(&mut self, own: EntityType) -> Handle {
        self.doc.add_entity(own).unwrap()
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64)) -> Handle {
        self.add(EntityType::Line(Line::from_points(
            at(a.0, a.1),
            at(b.0, b.1),
        )))
    }

    fn text(&mut self, text: &str, (x, y): (f64, f64), height: f64) -> Handle {
        let own = Text::with_value(text, at(x, y)).with_height(height);
        self.add(EntityType::Text(own))
    }

    fn lead(&mut self, spots: &[(f64, f64)]) -> Handle {
        let mut own = Leader::new();
        own.vertices = spots.iter().map(|p| at(p.0, p.1)).collect();
        self.add(EntityType::Leader(own))
    }

    fn list(&mut self, rows: &[(&str, &str)]) {
        for (index, (number, name)) in (0_u32..).zip(rows) {
            let y = f64::from(index) * 8.0 - 200.0;
            self.line((300.0, y), (420.0, y));
            self.text(number, (305.0, y + 2.0), 3.5);
            self.text(name, (330.0, y + 2.0), 3.5);
        }
    }

    fn files(&self, name: &str) -> [String; 2] {
        let files = [spot(&format!("{name}.dxf")), spot(&format!("{name}.dwg"))];
        let [dxf, dwg] = &files;
        fs::write(dxf, DxfWriter::new(&self.doc).write_to_vec().unwrap()).unwrap();
        fs::write(dwg, DwgWriter::write_to_vec(&self.doc).unwrap()).unwrap();
        files
    }
}

fn open(path: &str) -> CadDocument {
    if path.ends_with("dwg") {
        DwgReader::from_file(path).unwrap().read().unwrap()
    } else {
        DxfReader::from_file(path).unwrap().read().unwrap()
    }
}

fn run(file: &str, body: &str) -> (i32, String, String) {
    let edit = format!("{file}.arql");
    fs::write(&edit, format!("arc 0.1.0\n\nchange it {{\n  {body}\n}}\n")).unwrap();
    let out = spot(&format!("out_{}", file.rsplit(['/', '\\']).next().unwrap()));
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", file, "--change", &edit, "-o", &out])
        .output()
        .unwrap();
    let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
    (run.status.code().unwrap(), said, out)
}

struct Own {
    sheet: Sheet,
    ring: [Handle; 3],
    drawn: [Handle; 3],
    shelf: [Handle; 2],
    call: Handle,
}

fn mixed() -> Own {
    let mut sheet = Sheet::default();
    for (a, b) in [
        ((0.0, 0.0), (200.0, 0.0)),
        ((200.0, 0.0), (200.0, 100.0)),
        ((200.0, 100.0), (0.0, 100.0)),
        ((0.0, 100.0), (0.0, 0.0)),
    ] {
        sheet.line(a, b);
    }
    let ring = [
        sheet.add(EntityType::Circle(Circle::from_center_radius(
            at(-20.0, 93.0),
            6.0,
        ))),
        sheet.text("3", (-21.2, 91.0), 4.0),
        sheet.lead(&[(30.0, 70.0), (-14.6, 90.2)]),
    ];
    let drawn = [
        sheet.add(EntityType::Circle(Circle::from_center_radius(
            at(60.0, 131.0),
            6.0,
        ))),
        sheet.text("1", (58.8, 129.0), 4.0),
        sheet.line((61.0, 125.1), (80.0, 60.0)),
    ];
    let shelf = [
        sheet.text("4", (148.0, 119.0), 4.0),
        sheet.lead(&[(120.0, 50.0), (145.0, 118.0), (155.0, 118.0)]),
    ];
    let mut call =
        MultiLeader::with_text("2", at(240.0, 42.0), vec![at(170.0, 30.0), at(232.0, 40.0)]);
    call.content_type = LeaderContentType::MText;
    call.context.text_height = 4.0;
    call.text_height = 4.0;
    let call = sheet.add(EntityType::MultiLeader(Box::new(call)));
    sheet.list(&[("1", "Shaft"), ("2", "Cover"), ("3", "Body"), ("4", "Cap")]);
    sheet.text("Parts 3 and 4: grease before fitting", (0.0, -60.0), 3.5);
    Own {
        sheet,
        ring,
        drawn,
        shelf,
        call,
    }
}

fn written(doc: &CadDocument, handle: Handle) -> String {
    match doc.get_entity(handle).unwrap() {
        EntityType::Text(own) => own.value.clone(),
        EntityType::MultiLeader(own) => own.context.text_string.clone(),
        other => panic!("{other:?}"),
    }
}

fn circle(doc: &CadDocument, handle: Handle) -> Vector3 {
    let Some(EntityType::Circle(own)) = doc.get_entity(handle) else {
        panic!()
    };
    own.center
}

#[test]
fn every_kind_of_part_number_is_found() {
    let own = mixed();
    for file in own.sheet.files("found") {
        let (_, said, _) = run(
            &file,
            "for b in balloon\n  check count == 4\n  move b { by = [0 mm, 1 mm] }",
        );
        assert!(said.contains("changed 4 balloons"), "{said}");
    }
}

#[test]
fn numbers_stand_in_rows_and_still_point_at_their_parts() {
    let own = mixed();
    for file in own.sheet.files("aligned") {
        let (code, said, out) = run(&file, "for b in balloon\n  align b");
        assert_eq!(code, 0, "{said}");
        let doc = open(&out);
        let spots = own.ring[0];
        let (a, b) = (circle(&doc, spots), circle(&doc, own.drawn[0]));
        for p in [a, b] {
            let outside = p.x < 0.0 || p.x > 200.0 || p.y < 0.0 || p.y > 100.0;
            assert!(outside, "{p:?}");
        }
        let Some(EntityType::Leader(lead)) = doc.get_entity(own.ring[2]) else {
            panic!()
        };
        assert!(
            (lead.vertices[0].x - 30.0).abs() < 1e-6,
            "{:?}",
            lead.vertices
        );
        let end = lead.vertices.last().unwrap();
        assert!(
            ((end.x - a.x).hypot(end.y - a.y) - 6.0).abs() < 1e-6,
            "{end:?} {a:?}"
        );
        let Some(EntityType::Line(line)) = doc.get_entity(own.drawn[2]) else {
            panic!()
        };
        assert!((line.end.x - 80.0).abs() < 1e-6 && (line.end.y - 60.0).abs() < 1e-6);
        assert!(((line.start.x - b.x).hypot(line.start.y - b.y) - 6.0).abs() < 1e-6);
        let Some(EntityType::Leader(lead)) = doc.get_entity(own.shelf[1]) else {
            panic!()
        };
        let [tip, knee, end] = lead.vertices[..] else {
            panic!()
        };
        assert!((tip.x - 120.0).abs() < 1e-6 && (knee.y - end.y).abs() < 1e-6);
        let Some(EntityType::MultiLeader(call)) = doc.get_entity(own.call) else {
            panic!()
        };
        let tip = call.context.leader_roots[0].lines[0].points[0];
        assert!((tip.x - 170.0).abs() < 1e-6 && (tip.y - 30.0).abs() < 1e-6);
    }
}

#[test]
fn balloons_list_and_notes_take_new_numbers_together() {
    let own = mixed();
    for file in own.sheet.files("renumbered") {
        let (code, said, out) = run(&file, "for b in balloon\n  renumber b");
        assert_eq!(code, 0, "{said}");
        let doc = open(&out);
        let numbers = [own.ring[1], own.drawn[1], own.shelf[0], own.call];
        assert_eq!(
            numbers.map(|own| written(&doc, own)),
            ["1", "2", "3", "4"],
            "{said}"
        );
        let texts: Vec<(&str, f64)> = doc
            .entities()
            .filter_map(|own| match own {
                EntityType::Text(own) => Some((own.value.as_str(), own.insertion_point.y)),
                _ => None,
            })
            .collect();
        let y = |name: &str| texts.iter().find(|own| own.0 == name).unwrap().1;
        for (name, row) in [("Body", 0.0), ("Shaft", 1.0), ("Cap", 2.0), ("Cover", 3.0)] {
            assert!((y(name) - 8.0 * row + 198.0).abs() < 1e-6, "{name} {said}");
        }
        assert!(
            texts.iter().any(|own| own.0.starts_with("Parts 1 and 3:")),
            "{said}"
        );
        let (_, said, _) = run(
            &file,
            "for b in balloon\n  where b.number == 2\n  renumber b { order = \"end\" }",
        );
        assert!(said.contains("numbers changed: 2 -> 5"), "{said}");
    }
}

fn block(sheet: &mut Sheet) -> Handle {
    let doc = &mut sheet.doc;
    let mut record = BlockRecord::new("MARK");
    record.handle = doc.allocate_handle();
    let owner = record.handle;
    let (begin, end) = (doc.allocate_handle(), doc.allocate_handle());
    (record.block_entity_handle, record.block_end_handle) = (begin, end);
    doc.block_records.add(record).unwrap();
    let mut lead = Leader::new();
    lead.vertices = vec![at(90.0, 20.0), at(15.0, -4.0)];
    for (handle, mut own) in [
        (begin, EntityType::Block(Block::new("MARK", at(0.0, 0.0)))),
        (end, EntityType::BlockEnd(BlockEnd::new())),
        (
            Handle::NULL,
            EntityType::Circle(Circle::from_center_radius(at(10.0, 0.0), 6.0)),
        ),
        (
            Handle::NULL,
            EntityType::Text(Text::with_value("8", at(8.8, -2.0)).with_height(4.0)),
        ),
        (Handle::NULL, EntityType::Leader(lead)),
        (
            Handle::NULL,
            EntityType::Circle(Circle::from_center_radius(at(90.0, 20.0), 0.6)),
        ),
    ] {
        let common = own.common_mut();
        (common.handle, common.owner_handle) = (handle, owner);
        doc.add_entity(own).unwrap();
    }
    sheet.add(EntityType::Insert(Insert::new("MARK", at(-40.0, 37.0))))
}

#[test]
fn a_number_whose_leader_is_in_its_block_keeps_its_arrow() {
    let mut own = mixed();
    let mark = block(&mut own.sheet);
    for file in own.sheet.files("block") {
        let (code, said, out) = run(&file, "for b in balloon\n  check count == 5\n  align b");
        assert_eq!(code, 0, "{said}");
        let doc = open(&out);
        let Some(EntityType::Insert(insert)) = doc.get_entity(mark) else {
            panic!()
        };
        let by = insert.insert_point;
        assert!((by.y - 37.0).abs() > 1e-3, "{said}");
        let mut seen = 0;
        for held in doc.entities_in_block("MARK") {
            let tip = match held {
                EntityType::Leader(own) => own.vertices[0],
                EntityType::Circle(own) if own.radius < 1.0 => own.center,
                _ => continue,
            };
            seen += 1;
            assert!((tip.x + by.x - 50.0).abs() < 1e-6, "{tip:?} {by:?}");
            assert!((tip.y + by.y - 57.0).abs() < 1e-6, "{tip:?} {by:?}");
        }
        assert_eq!(seen, 2);
    }
}

#[test]
fn a_new_sheet_counts_as_it_is_told() {
    let body = r#"arc 0.1.0

part low {
  name = "Low"
  body = block { length = 40 mm, width = 30 mm, height = 10 mm }
}
part mid {
  name = "Mid"
  body = block { length = 30 mm, width = 30 mm, height = 20 mm }
}
part top {
  name = "Top"
  body = block { length = 20 mm, width = 30 mm, height = 12 mm }
}

part stack {
  low = low {}
  mid = mid {}
  top = top {}
  join mid on low.body.top
  join top on mid.body.top
  cad = { views = ["front"], numbers = NUMBERS }
}
"#;
    let list = |name: &str, numbers: &str| {
        let folder = spot(name);
        fs::create_dir_all(&folder).unwrap();
        let (file, out) = (
            format!("{folder}/stack.arcl"),
            format!("{folder}/stack.dxf"),
        );
        fs::write(&file, body.replace("NUMBERS", numbers)).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["render", &file, "-o", &out])
            .output()
            .unwrap();
        let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
        assert!(run.status.success(), "{said}");
        let doc = open(&out);
        let texts: Vec<(Vector3, String)> = doc
            .entities()
            .filter_map(|own| match own {
                EntityType::Text(own) => Some((own.insertion_point, own.value.clone())),
                _ => None,
            })
            .collect();
        let row = |name: &str| {
            let at = texts.iter().find(|own| own.1 == name).unwrap().0;
            let same = texts
                .iter()
                .filter(|own| (own.0.y - at.y).abs() < 0.1 && own.0.x < at.x);
            same.filter_map(|own| own.1.parse::<u32>().ok())
                .next()
                .unwrap()
        };
        ["Low", "Mid", "Top"].map(row)
    };
    assert_eq!(
        list("listed", "{ order = \"list\", from = 10 }"),
        [10, 11, 12]
    );
    let usual = list("usual", "{ order = \"list\", last = [\"low\"] }");
    assert_eq!(usual, [3, 1, 2]);
}

#[test]
fn the_list_and_the_numbers_are_checked_against_each_other() {
    let mut own = mixed();
    own.sheet.text("7", (305.0, -166.0), 3.5);
    own.sheet.text("Spacer", (330.0, -166.0), 3.5);
    own.sheet.line((300.0, -168.0), (420.0, -168.0));
    let [file, _] = own.sheet.files("checked");
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", &file])
        .output()
        .unwrap();
    let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
    assert!(
        said.contains("have no number on a view: 7 Spacer"),
        "{said}"
    );
    assert!(!said.contains("has no row"), "{said}");
}

const TIED: &str = r#"arc 0.1.0

part low {
  name = "Low"
  body = block { length = 60 mm, width = 30 mm, height = 20 mm }
}
part mid {
  name = "Mid"
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
}
part top {
  name = "Top"
  body = block { length = 20 mm, width = 30 mm, height = 20 mm }
}

part tied {
  low = low {}
  mid = mid {}
  top = top {}
  join mid on low.body.top
  join top on mid.body.top
  cad = { views = ["front"], numbers = NUMBERS, together = [["low", "mid"]] }
}
"#;

fn verified(file: &str) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", file])
        .output()
        .unwrap();
    String::from_utf8([run.stdout, run.stderr].concat()).unwrap()
}

fn pile(doc: &CadDocument) -> (Vector3, Vec<Leader>) {
    let mut piles = doc.entities().filter_map(|own| match own {
        EntityType::Insert(own) if own.attributes.len() == 2 => Some(own.insert_point),
        _ => None,
    });
    let leads = doc.entities().filter_map(|own| match own {
        EntityType::Leader(own) => Some(own.clone()),
        _ => None,
    });
    (piles.next().unwrap(), leads.collect())
}

#[test]
fn numbers_stacked_on_one_leader_are_each_read() {
    for form in ["shelf", "circle"] {
        let (file, out) = (
            spot(&format!("tied_{form}.arcl")),
            spot(&format!("tied_{form}.dxf")),
        );
        fs::write(&file, TIED.replace("NUMBERS", &format!("\"{form}\""))).unwrap();
        let made = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["render", &file, "-o", &out])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let said = verified(&out);
        assert!(!said.contains("have no number"), "{form}: {said}");
        assert!(!said.contains("has no row"), "{form}: {said}");
        let edit = "for a in attribute\n  where a.tag == \"NUMBER2\"\n  check count == 1\n  set a { text = \"9\" }";
        let (code, said, wrong) = run(&out, edit);
        assert_eq!(code, 0, "{said}");
        let said = verified(&wrong);
        assert!(
            said.contains("1 of 3 parts in the list have no number on a view: 3 Mid"),
            "{form}: {said}"
        );
        assert!(said.contains("number 9 points at a part"), "{form}: {said}");
        let edit = "for b in balloon\n  check count == 2\n  move b { by = [0 mm, 7 mm] }";
        let (code, said, moved) = run(&out, edit);
        assert_eq!(code, 0, "{said}");
        let (old, new) = (pile(&open(&out)), pile(&open(&moved)));
        assert!((new.0.y - old.0.y - 7.0).abs() < 1e-6, "{old:?} {new:?}");
        for (a, b) in old.1.iter().zip(&new.1) {
            let (tip, end) = (a.vertices[0], a.vertices[a.vertices.len() - 1]);
            let last = b.vertices[b.vertices.len() - 1];
            assert!((tip.y - b.vertices[0].y).abs() < 1e-6, "{a:?} {b:?}");
            assert!((last.y - end.y - 7.0).abs() < 1.5, "{a:?} {b:?}");
        }
    }
}
