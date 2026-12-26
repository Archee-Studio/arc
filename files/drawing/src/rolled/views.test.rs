use acadrust::entities::{Circle, Line as Stroke};
use acadrust::{CadDocument, EntityType, Vector3};

use super::{Body, Lie, Line, Place, owner, split};
use crate::rolled::{numbered, rolled_text};
use crate::scene_of;

fn line(doc: &mut CadDocument, a: [f64; 2], b: [f64; 2]) {
    let (a, b) = (Vector3::new(a[0], a[1], 0.0), Vector3::new(b[0], b[1], 0.0));
    doc.add_entity(EntityType::Line(Stroke::from_points(a, b)))
        .unwrap();
}

fn circles(doc: &mut CadDocument, [x, y]: [f64; 2], widths: &[f64]) {
    for across in widths {
        let own = Circle::from_center_radius(Vector3::new(x, y, 0.0), across / 2.0);
        doc.add_entity(EntityType::Circle(own)).unwrap();
    }
}

fn steps(doc: &mut CadDocument, lies: Lie, at: f64, steps: &[(f64, f64, f64)]) {
    for (across, low, high) in steps {
        for side in [-0.5, 0.5] {
            let level = across.mul_add(side, at);
            let ends = [[*low, level], [*high, level]];
            let [a, b] = ends.map(|[x, y]| split(lies, [x, y]));
            line(doc, a, b);
        }
    }
}

const FAST: [(f64, f64, f64); 5] = [
    (20.0, -30.0, 0.0),
    (30.0, 0.0, 40.0),
    (90.0, 40.0, 55.0),
    (50.0, 55.0, 160.0),
    (90.0, 160.0, 170.0),
];
const SLOW: [(f64, f64, f64); 4] = [
    (110.0, 40.0, 55.0),
    (70.0, 55.0, 160.0),
    (110.0, 160.0, 175.0),
    (45.0, 175.0, 230.0),
];

fn sheet(lies: Lie) -> CadDocument {
    let mut doc = CadDocument::new();
    circles(&mut doc, [500.0, 1000.0], &[20.0, 30.0, 60.0, 90.0]);
    circles(&mut doc, [650.0, 1000.0], &[70.0, 95.0, 110.0]);
    steps(&mut doc, lies, 500.0, &FAST);
    steps(&mut doc, lies, 650.0, &SLOW);
    doc
}

fn read(doc: &CadDocument) -> String {
    rolled_text(
        &scene_of(doc, Some("Model")).unwrap().unwrap(),
        &numbered(doc),
    )
}

#[test]
fn two_views_of_the_same_axes_are_linked_at_any_quarter_turn() {
    let below = read(&sheet(Lie::Upright));
    assert!(
        below.contains("circles around 500,1000 are the upright axis x500"),
        "{below}"
    );
    assert!(
        below.contains("circles around 650,1000 are the upright axis x650"),
        "{below}"
    );
    let turned = read(&sheet(Lie::Level));
    assert!(
        turned.contains("circles around 500,1000 are the level axis y500"),
        "{turned}"
    );
    assert!(
        turned.contains("circles around 650,1000 are the level axis y650"),
        "{turned}"
    );
}

#[test]
fn the_place_nothing_hides_is_told_for_a_circle() {
    let said = read(&sheet(Lie::Level));
    assert!(said.contains("seen from the low end"), "{said}");
    let row = |across: &str| {
        let head = format!("  diameter {across}, ");
        said.lines()
            .find(|own| own.starts_with(&head))
            .unwrap_or("")
    };
    assert!(row("30").contains("at x0..40"), "{said}");
    assert!(row("90").ends_with("at x40..55"), "{said}");
    assert!(row("110").ends_with("at x40..55"), "{said}");
    assert_eq!(row("60"), "", "{said}");
}

#[test]
fn axes_that_could_be_swapped_or_do_not_match_are_not_linked() {
    let mut doc = CadDocument::new();
    let same = [20.0, 30.0, 60.0, 90.0];
    circles(&mut doc, [500.0, 1000.0], &same);
    circles(&mut doc, [650.0, 1000.0], &same);
    steps(&mut doc, Lie::Level, 500.0, &FAST);
    steps(&mut doc, Lie::Level, 650.0, &FAST);
    assert!(!read(&doc).contains("drawn in two views"));
    let mut doc = CadDocument::new();
    circles(&mut doc, [500.0, 1000.0], &[20.0, 30.0, 60.0, 90.0]);
    circles(&mut doc, [660.0, 1000.0], &[70.0, 95.0, 110.0]);
    steps(&mut doc, Lie::Level, 500.0, &FAST);
    steps(&mut doc, Lie::Level, 650.0, &SLOW);
    assert!(!read(&doc).contains("drawn in two views"));
}

#[test]
fn a_part_that_holds_a_short_stretch_does_not_name_the_whole_place() {
    let line = Line {
        lies: Lie::Level,
        at: 0.0,
        low: 0.0,
        high: 40.0,
    };
    let place = Place {
        low: 0.0,
        high: 40.0,
        across: 36.0,
        handles: ["A".into(), "B".into()],
    };
    let body = |name: &str, from: f64, to: f64| Body {
        name: name.to_owned(),
        numbered: true,
        edges: [-18.0, 18.0].map(|y| [[from, y], [to, y]]).to_vec(),
        axis: None,
        home: None,
    };
    let seal = body("34", 10.0, 18.0);
    assert_eq!(owner(&line, &place, &[seal]), None);
    let both = [body("34", 10.0, 18.0), body("25", 0.0, 40.0)];
    assert_eq!(owner(&line, &place, &both).as_deref(), Some("25"));
}
