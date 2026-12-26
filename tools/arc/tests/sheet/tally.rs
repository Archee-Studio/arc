use std::path::Path;

use arc::{Form, Record};
use arc_cad::{Tally, tally};

const BLOCKS: [(&str, &str); 3] = [
    (
        "comb",
        "  rail = block { length = 200 mm, width = 40 mm, height = 30 mm }
  taps = hole { d = 8.5 mm, depth = 20 mm }
  join taps in rail.top { at = [20 mm, 60 mm, 100 mm, 140 mm, 180 mm] }
  side = hole { d = 12 mm, depth = 40 mm }
  join side in rail.front { at = [50 mm, 150 mm] }
  step = block { length = 30 mm, width = 40 mm, height = 12 mm, cut = true }
  join step.top on rail.top { at = 170 mm, lift = -12 mm }",
    ),
    (
        "yoke",
        "  base = block { length = 14 mm, width = 80 mm, height = 60 mm }
  left = block { length = 55 mm, width = 20 mm, height = 60 mm }
  right = block { length = 55 mm, width = 20 mm, height = 60 mm }
  join left on base.end { at = -30 mm }
  join right on base.end { at = 30 mm }
  eyes = hole { d = 16 mm, depth = 80 mm }
  join eyes in right.back { at = 35 mm }
  feet = hole { d = 9 mm, depth = 14 mm }
  join feet in base.start { across = [-20 mm, 20 mm], at = 0 mm }",
    ),
    (
        "rest",
        "  foot = block { length = 12 mm, width = 140 mm, height = 90 mm }
  back = block { length = 98 mm, width = 140 mm, height = 12 mm }
  join back on foot.end { across = -39 mm }
  rib = extrude { length = 10 mm, outline = [[0 mm, 0 mm], [50 mm, 0 mm], [0 mm, 50 mm]] }
  join rib.side1 on foot.end { at = 5 mm, across = -33 mm }
  bolts = hole { d = 11 mm, depth = 12 mm }
  join bolts in back.top { at = [30 mm, 78 mm], across = [-45 mm, 45 mm] }
  pins = hole { d = 8 mm, depth = 12 mm }
  join pins in foot.end { at = [-30 mm, 30 mm], across = 25 mm }",
    ),
];

fn labels(sheet: &arc_cad::Sheet) -> Vec<String> {
    let label = |item: &arc_cad::Item| match item {
        arc_cad::Item::Dim(dim) => Some(dim.label.clone()),
        _ => None,
    };
    let mut out: Vec<String> = sheet.items.iter().filter_map(label).collect();
    out.sort();
    out
}

#[test]
fn a_block_part_gets_a_chain_that_needs_no_tuning() {
    let wanted = [
        vec![
            "12", "15", "20", "20", "20", "200", "30", "30", "40", "40", "40", "40", "40", "50",
            "50",
        ],
        vec![
            "10", "14", "20", "20", "30", "35", "40", "40", "60", "69", "80",
        ],
        vec![
            "10", "110", "12", "12", "140", "20", "25", "25", "30", "40", "50", "50", "55", "60",
            "78", "90",
        ],
    ];
    for ((name, body), wanted) in BLOCKS.iter().zip(wanted) {
        let folder = crate::place::own(module_path!()).join(format!("tally_{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        let text = format!("arc 0.1.0\n\nuse std/hole\n\npart {name} {{\n{body}\n}}\n");
        std::fs::write(folder.join("a.arcl"), text).unwrap();
        let record = Record::read(&folder).unwrap();
        let made = record.draw("a.arcl", None, Form::Svg).unwrap();
        assert_eq!(made.notes, [], "{name}");
        let found = tally(&made.sheet);
        let clean = Tally {
            sizes: found.sizes,
            ..Tally::default()
        };
        assert_eq!(found, clean, "{name}");
        assert_eq!(labels(&made.sheet), wanted, "{name}");
    }
}

#[test]
fn the_examples_miss_no_place_and_say_no_size_twice() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let record = Record::read(&folder).unwrap();
    let mut crossed = Vec::new();
    for file in record.files.keys().filter(|file| !file.contains('/')) {
        let Ok(made) = record.draw(file, None, Form::Svg) else {
            continue;
        };
        let found = tally(&made.sheet);
        assert_eq!((found.texts, found.loose, found.twice), (0, 0, 0), "{file}");
        crossed.extend(std::iter::repeat_n(file.as_str(), found.crossed));
    }
    assert!(crossed.len() <= 16, "{crossed:?}");
}
