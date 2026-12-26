use arc_design::{Library, design};

use crate::marks::measure::{Size, measure};

fn rounds(text: &str) -> Vec<String> {
    let library = Library::load("test.arcl", &|_| Some(text.to_owned())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (sizes, wrong) = measure(&design.root, None, None, &[], bodies.first());
    assert!(wrong.is_empty(), "{wrong:?}");
    let labels = sizes.into_iter().filter_map(|size| match size {
        Size::Round { label, .. } => Some(label),
        _ => None,
    });
    labels.collect()
}

const RELIEF: &str = "arc 0.1.0
part cap {
  body = revolve { outline = [[0 mm, 0 mm], [0 mm, 40 mm], [10 mm, 40 mm], [10 mm, 25 mm], [40 mm, 25 mm], [40 mm, 0 mm]] }
  neck = revolve { cut = true, outline = [[10 mm, 24 mm], [12 mm, 24 mm], [12 mm, 26 mm], [10 mm, 26 mm]] }
  vee = revolve { cut = true, outline = [[20 mm, 25.5 mm], [22 mm, 23 mm], [24 mm, 25.5 mm]] }
  join neck on body { at = 10 mm }
  join vee on body { at = 20 mm }
}
";

#[test]
fn the_side_of_a_cut_that_lies_in_the_air_gets_no_diameter() {
    let found = rounds(RELIEF);
    for real in ["\u{2300}80", "\u{2300}50", "\u{2300}48", "\u{2300}46"] {
        assert!(found.iter().any(|own| own == real), "{real}: {found:?}");
    }
    for air in ["\u{2300}52", "\u{2300}51"] {
        assert!(!found.iter().any(|own| own == air), "{air}: {found:?}");
    }
}

const ROUNDED: &str = "arc 0.1.0
part hub {
  body = cylinder { d = 200 mm, length = 40 mm }
  dish = revolve { cut = true, outline = [[0 mm, 30 mm, 4 mm], [20 mm, 32.5 mm], [20 mm, 77.5 mm], [0 mm, 80 mm, 4 mm]] }
  join dish on body
}
";

#[test]
fn a_rounded_edge_keeps_the_diameter_of_its_sharp_corner() {
    let found = rounds(ROUNDED);
    for real in ["\u{2300}60", "\u{2300}160"] {
        assert!(found.iter().any(|own| own == real), "{real}: {found:?}");
    }
}

const TAPER: &str = "arc 0.1.0
part plate {
  body = block { length = 60 mm, width = 60 mm, height = 25 mm }
  pin = cone { d = 10 mm, d_end = 9 mm, length = 25 mm, cut = true }
  join pin in body.top { left = 30 mm, back = 30 mm }
}
";

#[test]
fn a_taper_hole_keeps_the_diameter_of_its_end() {
    let found = rounds(TAPER);
    assert!(
        found.iter().any(|own| own.contains("\u{2300}10")),
        "{found:?}"
    );
}
