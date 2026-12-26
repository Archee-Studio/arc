use std::fmt::Write;
use std::path::Path;

use arc::{Form, Record};

type Pairs = Vec<(i32, String)>;

const DRAWN: [&str; 17] = [
    "ACAD_TABLE",
    "ATTRIB",
    "SEQEND",
    "INSERT",
    "LINE",
    "ARC",
    "CIRCLE",
    "ELLIPSE",
    "LWPOLYLINE",
    "SPLINE",
    "TEXT",
    "DIMENSION",
    "HATCH",
    "LEADER",
    "SOLID",
    "VIEWPORT",
    "WIPEOUT",
];

fn drawn(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    sheet(&folder, name)
}

fn made(name: &str, text: &str) -> Vec<Pairs> {
    let folder = crate::place::own(module_path!()).join(format!("ink_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.arcl")), text).unwrap();
    objects(&sheet(&folder, name))
}

fn sheet(folder: &Path, name: &str) -> Vec<u8> {
    let file = format!("{name}.arcl");
    let record = Record::read(folder).unwrap();
    record.draw(&file, None, Form::Dxf).unwrap().bytes
}

fn objects(bytes: &[u8]) -> Vec<Pairs> {
    let text = std::str::from_utf8(bytes).unwrap();
    let mut lines = text.lines();
    let mut out: Vec<Pairs> = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let code = code.trim().parse().unwrap();
        if code == 0 {
            out.push(Vec::new());
        }
        if let Some(object) = out.last_mut() {
            object.push((code, value.trim().to_owned()));
        }
    }
    out
}

fn kind(object: &Pairs) -> &str {
    &object[0].1
}

fn text(object: &Pairs, code: i32) -> Option<&str> {
    let found = object.iter().find(|(known, _)| *known == code);
    found.map(|(_, value)| value.as_str())
}

fn number(object: &Pairs, code: i32) -> f64 {
    text(object, code).map_or(0.0, |value| value.parse().unwrap())
}

fn tied(object: &Pairs) -> Option<&str> {
    let at = object
        .iter()
        .position(|(code, value)| *code == 100 && value == "AcDbDimAssoc")?;
    object[at..]
        .iter()
        .find(|(code, _)| *code == 330)
        .map(|(_, value)| value.as_str())
}

fn entities(all: &[Pairs]) -> &[Pairs] {
    let is = |name: &str| {
        all.iter()
            .position(|object| kind(object) == "SECTION" && text(object, 2) == Some(name))
            .unwrap()
    };
    &all[is("ENTITIES") + 1..is("OBJECTS") - 1]
}

fn ends(object: &Pairs) -> Vec<(f64, f64)> {
    match kind(object) {
        "LINE" => vec![
            (number(object, 10), number(object, 20)),
            (number(object, 11), number(object, 21)),
        ],
        "ARC" => [50, 51]
            .map(|code| {
                let (sin, cos) = number(object, code).to_radians().sin_cos();
                let r = number(object, 40);
                (
                    r.mul_add(cos, number(object, 10)),
                    r.mul_add(sin, number(object, 20)),
                )
            })
            .to_vec(),
        _ => Vec::new(),
    }
}

#[test]
fn the_same_design_gives_the_same_bytes() {
    assert_eq!(drawn("gearbox"), drawn("gearbox"));
}

#[test]
fn a_drawing_is_true_shapes_on_named_layers() {
    for name in ["shaft", "bracket", "cooling", "gearbox"] {
        let all = objects(&drawn(name));
        for object in entities(&all) {
            assert!(DRAWN.contains(&kind(object)), "{name}: {object:?}");
            let paper = kind(object) == "VIEWPORT" && text(object, 69) == Some("1");
            assert_eq!(text(object, 8) == Some("0"), paper, "{name}: {object:?}");
            for code in [6, 62, 370] {
                assert_eq!(text(object, code), None, "{name}: {object:?}");
            }
            assert!(matches!(text(object, 230), None | Some("1.0")));
        }
    }
    let bent = made(
        "bent",
        "arc 0.1.0\n\npart bent {\n  run = sweep { path = [[0 mm, 0 mm, 0 mm], [80 mm, 0 mm, 0 mm], [140 mm, 0 mm, 60 mm]], d = 20 mm, bend = 30 mm }\n}\n",
    );
    let kinds: Vec<&str> = entities(&bent).iter().map(kind).collect();
    assert!(kinds.contains(&"ELLIPSE"));
}

fn upright(all: &[Pairs]) -> Vec<f64> {
    let mut long: Vec<f64> = entities(all)
        .iter()
        .filter(|object| text(object, 8) == Some("OUTLINE") && kind(object) == "LINE")
        .filter(|object| (number(object, 10) - number(object, 11)).abs() < 1e-6)
        .map(|object| (number(object, 20) - number(object, 21)).abs())
        .collect();
    long.sort_by(f64::total_cmp);
    long
}

#[test]
fn a_blunt_edge_is_drawn_and_a_shared_surface_is_not() {
    let cone = "arc 0.1.0\n\npart cone_end {\n  cad = { views = [\"front\"] }\n  body = revolve { outline = [[0 mm, 0 mm], [0 mm, 50 mm], [20 mm, 50 mm], [30 mm, 30 mm], [40 mm, 24 mm], [40 mm, 0 mm]] }\n";
    let plain = upright(&made("cone_end", &format!("{cone}}}\n")));
    let expected = [48.0, 60.0, 100.0, 100.0];
    assert_eq!(plain.len(), expected.len());
    for (got, want) in plain.iter().zip(expected) {
        assert!((got - want).abs() < 1e-9, "{plain:?} != {expected:?}");
    }
    let sleeve =
        "  ring = tube { d = 100 mm, bore = 40 mm, length = 15 mm }\n  join ring on body\n}\n";
    let shared = upright(&made("cone_end", &format!("{cone}{sleeve}")));
    assert_eq!(shared.len(), plain.len());
    for (got, want) in shared.iter().zip(&plain) {
        assert!((got - want).abs() < 1e-9, "{shared:?} != {plain:?}");
    }
}

#[test]
fn lines_meet_exactly_or_not_at_all() {
    for name in ["shaft", "bracket", "cooling", "gearbox"] {
        let all = objects(&drawn(name));
        let spots: Vec<(f64, f64)> = entities(&all)
            .iter()
            .filter(|object| matches!(text(object, 8), Some("OUTLINE" | "HIDDEN")))
            .flat_map(ends)
            .collect();
        for (index, a) in spots.iter().enumerate() {
            for b in &spots[index + 1..] {
                let gap = (a.0 - b.0).hypot(a.1 - b.1);
                assert!(!(1e-6..0.01).contains(&gap), "{name}: {a:?} {b:?}");
            }
        }
    }
}

#[test]
fn model_space_is_full_size_and_the_sheet_is_a_layout() {
    let all = objects(&drawn("gearbox"));
    let paper = |object: &&Pairs| text(object, 67) == Some("1");
    let views: Vec<&Pairs> = entities(&all)
        .iter()
        .filter(|object| kind(object) == "VIEWPORT" && text(object, 69) == Some("2"))
        .collect();
    let [view] = views.as_slice() else {
        panic!("{} views", views.len());
    };
    assert!(paper(view));
    assert!((number(view, 45) / number(view, 41) - 2.0).abs() < 1e-9);
    let size = entities(&all)
        .iter()
        .filter(|object| kind(object) == "DIMENSION")
        .map(|object| number(object, 42))
        .fold(0.0, f64::max);
    assert!((size - 607.0).abs() < 1e-9, "{size}");
    let frames = entities(&all)
        .iter()
        .filter(|object| text(object, 8) == Some("FRAME"));
    let long = |object: &&Pairs| {
        let side = |a: i32, b: i32| number(object, a) - number(object, b);
        side(10, 11).hypot(side(20, 21)) > 10.0
    };
    assert!(frames.clone().filter(long).count() > 4);
    assert!(frames.clone().filter(long).all(|object| paper(&object)));
}

#[test]
fn sizes_and_hatches_are_tied_to_the_shape() {
    for name in ["shaft", "bracket", "cooling", "gearbox"] {
        let all = objects(&drawn(name));
        let sizes: Vec<&Pairs> = entities(&all)
            .iter()
            .filter(|object| kind(object) == "DIMENSION")
            .collect();
        assert!(
            sizes
                .iter()
                .all(|object| text(object, 1).unwrap().contains("<>"))
        );
        let mut dims: Vec<&str> = sizes.iter().filter_map(|object| text(object, 5)).collect();
        let mut ties: Vec<&str> = all
            .iter()
            .filter(|object| kind(object) == "DIMASSOC")
            .filter_map(tied)
            .collect();
        assert_eq!(ties.len(), dims.len(), "{name}");
        dims.sort_unstable();
        ties.sort_unstable();
        assert_eq!(ties, dims, "{name}");
        for hatch in entities(&all).iter().filter(|o| kind(o) == "HATCH") {
            assert_eq!(text(hatch, 71), Some("1"), "{name}");
        }
    }
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, low: u32, high: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + u32::try_from(self.0 % u64::from(high - low + 1)).unwrap()
    }
}

const HOUSE: &str = "arc 0.1.0

part cover {
  in d = 100 mm
  in bolts = 4
  plate = cylinder { d = d, length = 12 mm }
  eye = cylinder { d = 0.4 * d, length = 12 mm, cut = true }
  join eye in plate.end
  screw = cylinder { d = 10 mm, length = 8 mm }
  join screw on plate.end { count = bolts, across = 0.36 * d }
}
part axle {
  in d = 40 mm
  in long = 90 mm
  body = cylinder { d = d, length = long }
}
part stud {
  in d = 12 mm
  body = cylinder { d = d, length = 30 mm }
}
";

fn house(dice: &mut Dice) -> String {
    let count = dice.roll(1, 3);
    let (wide, deep, high) = (
        dice.roll(0, 200) + 170 * count,
        dice.roll(90, 260),
        dice.roll(180, 420),
    );
    let top = i64::from(dice.roll(0, high / 2)) - i64::from(high / 4);
    let mut parts = format!(
        "part box {{\n  body = block {{ length = {wide} mm, width = {deep} mm, height = {high} mm }}\n  room = block {{ length = {} mm, width = {} mm, height = {} mm, cut = true }}\n  join room in body.top {{ centred = true, lift = -15 mm }}\n}}\n",
        wide - 30,
        deep - 30,
        high - 30,
    );
    let mut body = String::new();
    let mut sizes = Vec::new();
    for index in 0..count {
        let (d, axle, long) = (dice.roll(70, 150), dice.roll(16, 28), dice.roll(20, 120));
        let at = 85 + index * (wide / count);
        let up = i64::from(dice.roll(0, 60)) - 30;
        let bolts = dice.roll(3, 8);
        write!(body,
            "  c{index} = cover {{ d = {d} mm, bolts = {bolts} }}\n  join c{index} on box.body.front {{ at = {at} mm, across = {up} mm }}\n  a{index} = axle {{ d = {axle} mm, long = {long} mm }}\n  join a{index} on c{index}.plate.end\n  s{index} = stud {{ d = {} mm }}\n  join s{index} on box.body.top {{ at = {at} mm, across = 0 mm }}\n",
            10 + 2 * index,
        ).unwrap();
        sizes.push(format!(
            "{{ diameter = \"a{index}.body\", say = \"<> k6\" }}"
        ));
    }
    write!(body,
        "  side = cover {{ d = {} mm }}\n  join side on box.body.right {{ centred = true }}\n  tail = axle {{ d = 28 mm }}\n  join tail on side.plate.end\n",
        dice.roll(60, 80)
    ).unwrap();
    let sizes = if dice.roll(0, 1) == 0 {
        format!(", dims = [\"all\", {}]", sizes.join(", "))
    } else {
        String::new()
    };
    let views = [
        "\"front\", \"left\"",
        "\"front\", \"top\"",
        "\"front\", \"section_front\", \"right\"",
    ];
    let views = views[usize::try_from(dice.roll(0, 2)).unwrap()];
    write!(parts,
        "part house {{\n  cad = {{ views = [{views}], oil = {{ of = \"box.room\", high = {top} mm, low = {} mm }}{sizes} }}\n  box = box {{}}\n{body}}}\n",
        top - i64::from(dice.roll(12, 30)),
    ).unwrap();
    format!("{HOUSE}{parts}")
}

#[test]
fn no_text_is_crossed_whatever_the_sizes_and_shapes() {
    let mut dice = Dice(0x5eed_1a7e);
    let mut faults = Vec::new();
    for round in 0..24 {
        let text = house(&mut dice);
        let record = Record::new([("house.arcl".to_owned(), text.clone())].into());
        let made = record.draw("house.arcl", None, Form::Svg);
        let made = made.unwrap_or_else(|wrong| panic!("{wrong:?}\n{text}"));
        let label = |item: &&arc_cad::Item| matches!(item, arc_cad::Item::Words(words) if words.text.contains("oil"));
        let deep = |item: &&arc_cad::Item| matches!(item, arc_cad::Item::Words(words) if words.text.ends_with("the floor"));
        assert!(
            made.sheet.items.iter().filter(label).count() >= 2
                && made.sheet.items.iter().filter(deep).count() >= 2,
            "{:#?}\n{text}",
            made.notes
        );
        let found = arc_cad::clashes(&made.sheet);
        if !found.is_empty() {
            faults.push(format!("{round}: {found:#?}"));
        }
    }
    assert!(
        faults.is_empty(),
        "{} of 24\n{}",
        faults.len(),
        faults.join("\n")
    );
}

fn limited() -> arc_cad::Words {
    arc_cad::Words {
        at: arc_cad::P2::default(),
        text: "\u{2300}125 H8 \u{1f}+0.063\u{1f}0\u{1f}".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: arc_cad::Anchor::Left,
        ink: arc_cad::Ink::Dim,
    }
}

#[test]
fn a_lower_limit_stands_on_the_line_of_its_size() {
    let words = limited();
    let parts = words.split();
    let [size, upper, lower] = parts.as_slice() else {
        panic!("{parts:?}");
    };
    assert!((lower.at.y - size.at.y).abs() < 1e-9, "{parts:?}");
    assert!(upper.at.y > lower.at.y + lower.height, "{parts:?}");
}

#[test]
fn the_empty_corner_beside_a_limit_is_not_text() {
    let words = limited();
    let mut sheet = arc_cad::Sheet::blank(1.0);
    let above = [4.7, 8.0].map(|y| arc_cad::P2::new(2.0, y));
    sheet.items = vec![
        arc_cad::Item::Words(words),
        arc_cad::Item::Stroke(arc_cad::Stroke {
            path: arc_cad::Path2::Line(above[0], above[1]),
            ink: arc_cad::Ink::Thin,
        }),
    ];
    assert_eq!(arc_cad::clashes(&sheet), Vec::<String>::new());
}

#[test]
fn no_text_meets_a_line_or_another_text_in_the_examples() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let record = Record::read(&folder).unwrap();
    let mut count = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".arcl") {
            count += 1;
            let made = record.draw(&name, None, Form::Svg).unwrap();
            let found = arc_cad::clashes(&made.sheet);
            assert!(found.is_empty(), "{name}: {found:#?}");
        }
    }
    assert!(count >= 4);
}
