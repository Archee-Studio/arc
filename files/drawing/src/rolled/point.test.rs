use acadrust::entities::{BoundaryEdge, BoundaryPath, Hatch, Line, PolylineEdge, Text};
use acadrust::{CadDocument, EntityType, Vector2, Vector3};

use super::numbered;
use crate::rolled::{rolled_parts, rolled_text};
use crate::scene_of;

fn line(doc: &mut CadDocument, a: [f64; 2], b: [f64; 2]) {
    let (a, b) = (Vector3::new(a[0], a[1], 0.0), Vector3::new(b[0], b[1], 0.0));
    doc.add_entity(EntityType::Line(Line::from_points(a, b)))
        .unwrap();
}

fn text(doc: &mut CadDocument, said: &str, [x, y]: [f64; 2], height: f64) {
    let own = Text::with_value(said, Vector3::new(x, y, 0.0)).with_height(height);
    doc.add_entity(EntityType::Text(own)).unwrap();
}

fn hatch(doc: &mut CadDocument, area: [f64; 4], degrees: f64) -> String {
    let mut own = Hatch::new();
    own.is_solid = false;
    own.pattern_angle = degrees.to_radians();
    filled(doc, area, own)
}

fn filled(doc: &mut CadDocument, area: [f64; 4], mut own: Hatch) -> String {
    let [x0, y0, x1, y1] = area;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let corners = corners.map(|(x, y)| Vector2::new(x, y)).to_vec();
    let mut path = BoundaryPath::external();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(corners, true)));
    own.paths.push(path);
    let handle = doc.add_entity(EntityType::Hatch(Box::new(own))).unwrap();
    format!("{:X}", handle.value())
}

fn numbered_at(doc: &mut CadDocument, number: usize, tip: [f64; 2], shelf: [f64; 2]) {
    let [x, y] = shelf;
    line(doc, tip, shelf);
    line(doc, shelf, [x + 10.0, y]);
    text(doc, &number.to_string(), [x + 3.0, y + 1.0], 5.0);
}

fn table(doc: &mut CadDocument, x: f64, from: usize, names: &[&str]) {
    for (at, name) in (0_u32..).zip(names) {
        let y = f64::from(at) * 8.0;
        let number = from + usize::try_from(at).unwrap();
        text(doc, &number.to_string(), [x + 5.0, y + 3.0], 2.5);
        text(doc, "2", [x + 45.0, y + 3.0], 2.5);
        text(doc, name, [x + 60.0, y + 3.0], 2.5);
        line(doc, [x, y], [x + 180.0, y]);
    }
}

fn told(doc: &CadDocument) -> Vec<String> {
    let scene = scene_of(doc, Some("Model")).unwrap().unwrap();
    let text = rolled_text(&scene, &numbered(doc));
    text.lines().map(str::to_owned).collect()
}

fn row(doc: &CadDocument, number: usize) -> String {
    let start = format!(" {number} ");
    let mut lines = told(doc).into_iter();
    let named = format!(": {number} \"");
    lines
        .find(|own| own.starts_with(&start) || own.contains(&named))
        .unwrap()
}

#[test]
fn two_lists_side_by_side_keep_their_own_names() {
    let mut doc = CadDocument::new();
    table(&mut doc, 0.0, 5, &["cap", "seal", "plug", "pin"]);
    table(&mut doc, 180.0, 1, &["body", "lid", "ring", "sleeve"]);
    for number in 1..=8_u32 {
        let x = f64::from(number) * 40.0;
        let own = usize::try_from(number).unwrap();
        numbered_at(&mut doc, own, [x, 200.0], [x + 15.0, 230.0]);
    }
    let names: Vec<String> = numbered(&doc).into_iter().map(|own| own.name).collect();
    let wanted = [
        "body", "lid", "ring", "sleeve", "cap", "seal", "plug", "pin",
    ];
    assert_eq!(names, wanted);
}

#[test]
fn touching_halves_are_one_part_only_when_hatched_alike() {
    let mut doc = CadDocument::new();
    let left = hatch(&mut doc, [0.0, 100.0, 50.0, 120.0], 45.0);
    let right = hatch(&mut doc, [50.0, 100.0, 100.0, 120.0], 45.0);
    let upper = hatch(&mut doc, [200.0, 120.0, 230.0, 140.0], 45.0);
    let lower = hatch(&mut doc, [200.0, 100.0, 230.0, 120.0], 135.0);
    numbered_at(&mut doc, 1, [20.0, 110.0], [30.0, 160.0]);
    numbered_at(&mut doc, 2, [215.0, 130.0], [240.0, 160.0]);
    numbered_at(&mut doc, 3, [215.0, 110.0], [280.0, 160.0]);
    let one = row(&doc, 1);
    assert!(one.contains(&left) && one.contains(&right), "{one}");
    let two = row(&doc, 2);
    assert!(two.contains(&upper) && !two.contains(&lower), "{two}");
    let three = row(&doc, 3);
    assert!(three.contains(&lower) && !three.contains(&upper), "{three}");
}

#[test]
fn a_number_pointing_at_empty_paper_says_so() {
    let mut doc = CadDocument::new();
    hatch(&mut doc, [0.0, 0.0, 50.0, 20.0], 45.0);
    numbered_at(&mut doc, 1, [300.0, 300.0], [330.0, 340.0]);
    assert!(row(&doc, 1).ends_with("nothing found there"));
}

#[test]
fn a_bent_pointer_is_followed_to_its_dot() {
    let mut doc = CadDocument::new();
    let part = hatch(&mut doc, [0.0, 100.0, 50.0, 120.0], 45.0);
    line(&mut doc, [60.0, 125.0], [40.5, 110.3]);
    let mut dot = Hatch::new();
    dot.is_solid = true;
    filled(&mut doc, [39.4, 109.4, 40.6, 110.6], dot);
    numbered_at(&mut doc, 1, [60.0, 125.0], [80.0, 160.0]);
    let one = row(&doc, 1);
    assert!(one.contains(&part) && !one.contains("60,125"), "{one}");
}

fn toothed_halves(doc: &mut CadDocument) {
    for side in [-1.0_f64, 1.0] {
        let mut corners = vec![[20.0, 0.0], [30.0, 0.0]];
        corners.extend((0..12_u32).map(|at| {
            let deep = if at % 2 == 0 { 32.0 } else { 30.0 };
            [deep, 2.0_f64.mul_add(f64::from(at), 2.0)]
        }));
        corners.extend([[30.0, 26.0], [20.0, 26.0]]);
        let corners = corners.iter().map(|[x, y]| Vector2::new(side * x, *y));
        let mut path = BoundaryPath::external();
        let rim = PolylineEdge::new(corners.collect(), true);
        path.add_edge(BoundaryEdge::Polyline(rim));
        let mut own = Hatch::new();
        own.is_solid = false;
        own.paths.push(path);
        doc.add_entity(EntityType::Hatch(Box::new(own))).unwrap();
    }
}

#[test]
fn a_number_on_a_toothed_part_names_what_was_found_there() {
    let mut doc = CadDocument::new();
    toothed_halves(&mut doc);
    numbered_at(&mut doc, 1, [25.0, 13.0], [60.0, 80.0]);
    let one = row(&doc, 1);
    assert!(one.contains("the toothed ring x-32..32"), "{one}");
}

fn closed(doc: &mut CadDocument, corners: &[[f64; 2]]) -> Vec<String> {
    let next = corners.iter().cycle().skip(1);
    let sides: Vec<_> = corners.iter().zip(next).collect();
    let first = doc.entities().count();
    for (a, b) in sides {
        line(doc, *a, *b);
    }
    let made = doc.entities().skip(first);
    made.map(|own| format!("{:X}", own.common().handle.value()))
        .collect()
}

fn boxed(doc: &mut CadDocument, [x0, y0, x1, y1]: [f64; 4]) -> Vec<String> {
    closed(doc, &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

#[test]
fn a_part_is_the_lines_that_meet_end_to_end_not_the_ones_it_rests_on() {
    let mut doc = CadDocument::new();
    table(&mut doc, 300.0, 1, &["pin", "body", "plug"]);
    let under = boxed(&mut doc, [0.0, 100.0, 100.0, 120.0]);
    let own = boxed(&mut doc, [40.0, 120.0, 60.0, 130.0]);
    numbered_at(&mut doc, 1, [50.0, 125.0], [70.0, 160.0]);
    let said = row(&doc, 1);
    assert!(
        said.contains("the closed outline x40..60 y120..130"),
        "{said}"
    );
    let (_, held) = said.rsplit_once(": ").unwrap();
    let held: Vec<&str> = held.split(' ').collect();
    assert_eq!(held, own);
    assert!(under.iter().all(|handle| !held.contains(&handle.as_str())));
}

#[test]
fn parts_that_share_a_corner_keep_the_outline_around_the_tip_apart() {
    let mut doc = CadDocument::new();
    table(&mut doc, 300.0, 1, &["pin", "body", "plug"]);
    let left = boxed(&mut doc, [0.0, 100.0, 40.0, 130.0]);
    let right = boxed(&mut doc, [40.0, 100.0, 60.0, 120.0]);
    numbered_at(&mut doc, 1, [50.0, 110.0], [80.0, 160.0]);
    let said = row(&doc, 1);
    let (outline, more) = said.split_once(", joined end to end to ").unwrap();
    assert!(outline.contains("x40..60 y100..120"), "{said}");
    assert!(
        right.iter().all(|handle| outline.contains(handle)),
        "{said}"
    );
    assert!(left.iter().all(|handle| more.contains(handle)), "{said}");
}

fn four(near: [&str; 2], turned: [f64; 2]) -> CadDocument {
    let mut doc = CadDocument::new();
    for (x, name, degrees) in [(0.0, near[0], turned[0]), (52.0, near[1], turned[1])] {
        for y in [100.0, 180.0] {
            let mut own = Hatch::new();
            own.is_solid = false;
            name.clone_into(&mut own.pattern.name);
            own.pattern_angle = degrees.to_radians();
            filled(&mut doc, [x, y, x + 50.0, y + 40.0], own);
        }
    }
    line(&mut doc, [-10.0, 160.0], [112.0, 160.0]);
    numbered_at(&mut doc, 1, [20.0, 200.0], [30.0, 260.0]);
    numbered_at(&mut doc, 2, [80.0, 200.0], [90.0, 260.0]);
    doc
}

#[test]
fn a_half_joins_the_far_half_hatched_like_it_not_the_near_one_hatched_otherwise() {
    let names = ["ANSI31", "ANSI32"];
    for doc in [four(names, [0.0; 2]), four(["ANSI31"; 2], [0.0, 90.0])] {
        let one = row(&doc, 1);
        assert!(one.contains("x0..50 y100..220"), "{one}");
        let two = row(&doc, 2);
        assert!(two.contains("x52..102 y100..220"), "{two}");
    }
}

#[test]
fn two_bolts_with_a_cross_of_their_own_are_not_halves_though_the_middle_is_drawn() {
    for (crossed, wanted) in [(true, "x89..105 y0..16"), (false, "x-105..105 y0..16")] {
        let mut doc = CadDocument::new();
        for x in [-97.0, 97.0] {
            hatch(&mut doc, [x - 8.0, 0.0, x + 8.0, 16.0], 0.0);
            if crossed {
                for at in [-2.0, 3.0, 8.0, 13.0] {
                    line(&mut doc, [x, at], [x, at + 4.0]);
                    line(&mut doc, [x - 8.0 + at, 8.0], [x - 4.0 + at, 8.0]);
                }
            }
        }
        line(&mut doc, [0.0, -20.0], [0.0, 40.0]);
        numbered_at(&mut doc, 1, [100.0, 5.0], [140.0, 60.0]);
        let said = row(&doc, 1);
        assert!(said.contains(wanted), "{said}");
    }
}

#[test]
fn halves_about_a_drawn_middle_line_are_told_apart_as_upper_and_lower() {
    for (drawn, turned) in [(true, false), (true, true), (false, false)] {
        let mut doc = CadDocument::new();
        let flat = |[x0, y0, x1, y1]: [f64; 4]| {
            if turned {
                [y0, x0, y1, x1]
            } else {
                [x0, y0, x1, y1]
            }
        };
        let low = hatch(&mut doc, flat([150.0, 85.0, 220.0, 115.0]), 0.0);
        let high = hatch(&mut doc, flat([150.0, 135.0, 220.0, 165.0]), 0.0);
        if drawn {
            let [x0, y0, x1, y1] = flat([142.0, 125.0, 228.0, 125.0]);
            line(&mut doc, [x0, y0], [x1, y1]);
        }
        let said = told(&doc).join("\n");
        let [over, under] = if turned {
            ["right", "left"]
        } else {
            ["upper", "lower"]
        };
        let wanted = [
            format!("{over} {}135..165 {high}", if turned { "x" } else { "y" }),
            format!("{under} {}85..115 {low}", if turned { "x" } else { "y" }),
        ];
        for own in wanted {
            assert_eq!(said.contains(&own), drawn, "{own}: {said}");
        }
    }
}

fn bolted([through, held]: [bool; 2]) -> bool {
    let mut doc = CadDocument::new();
    let pieces = [[0.0, 10.0], [16.0, 60.0], [66.0, 76.0]];
    let [_, middle, _] = pieces.map(|[x0, x1]| hatch(&mut doc, [x0, 0.0, x1, 20.0], 45.0));
    for x in [10.0, 60.0] {
        if held {
            line(&mut doc, [x, 0.0], [x + 2.0, 0.0]);
            line(&mut doc, [x + 2.0, 0.0], [x + 6.0, 0.0]);
        }
        line(&mut doc, [x, 20.0], [x + 0.5, 20.0]);
        line(&mut doc, [x + 5.5, 20.0], [x + 6.0, 20.0]);
        if through {
            line(&mut doc, [x + 0.5, 0.0], [x + 0.5, 30.0]);
            line(&mut doc, [x + 5.5, 0.0], [x + 5.5, 30.0]);
        }
    }
    numbered_at(&mut doc, 1, [70.0, 12.0], [90.0, 60.0]);
    let said = row(&doc, 1);
    let name = said.split([' ', ',']).find(|own| own.starts_with("all:"));
    let held = name.map(|name| found(&doc, name).unwrap().unwrap());
    held.is_some_and(|held| held.contains(&middle)) || said.contains(&format!("{middle} "))
}

#[test]
fn a_plate_cut_in_three_by_two_bolts_keeps_its_middle() {
    assert!(bolted([true, true]));
    assert!(!bolted([false, true]) && !bolted([true, false]));
}

const APART: [[f64; 4]; 2] = [[0.0, 100.0, 10.0, 200.0], [200.0, 100.0, 210.0, 200.0]];

fn pointed(centre: Option<[[f64; 2]; 2]>) -> String {
    let mut doc = CadDocument::new();
    for area in APART {
        hatch(&mut doc, area, 45.0);
    }
    if let Some([a, b]) = centre {
        line(&mut doc, a, b);
    }
    numbered_at(&mut doc, 1, [205.0, 125.0], [240.0, 90.0]);
    row(&doc, 1)
}

#[test]
fn two_whole_parts_on_one_centre_line_are_not_halves_of_one() {
    let said = pointed(Some([[2.0, 150.0], [208.0, 150.0]]));
    assert!(said.contains("x200..210 y100..200"), "{said}");
}

#[test]
fn halves_of_a_wheel_stay_one_part_though_its_middle_line_runs_through_both() {
    let middle = [[-20.0, 150.0], [230.0, 150.0]];
    let whole = "x0..210 y100..200";
    let mut one = CadDocument::new();
    let mut own = Hatch::new();
    own.is_solid = false;
    for [x0, y0, x1, y1] in APART {
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let corners = corners.map(|(x, y)| Vector2::new(x, y)).to_vec();
        let mut path = BoundaryPath::external();
        path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(corners, true)));
        own.paths.push(path);
    }
    one.add_entity(EntityType::Hatch(Box::new(own))).unwrap();
    let mut two = CadDocument::new();
    for area in APART {
        hatch(&mut two, area, 45.0);
    }
    line(&mut two, [10.0, 110.0], [200.0, 110.0]);
    for mut doc in [one, two] {
        line(&mut doc, middle[0], middle[1]);
        numbered_at(&mut doc, 1, [205.0, 125.0], [240.0, 90.0]);
        let said = row(&doc, 1);
        assert!(said.contains(whole), "{said}");
    }
}

#[test]
fn halves_on_both_sides_of_a_centre_line_stay_one_part() {
    for centre in [Some([[105.0, 50.0], [105.0, 250.0]]), None] {
        let said = pointed(centre);
        assert!(said.contains("x0..210 y100..200"), "{said}");
    }
}

fn found(doc: &CadDocument, asked: &str) -> Result<Option<Vec<String>>, String> {
    let scene = scene_of(doc, Some("Model")).unwrap().unwrap();
    rolled_parts(&scene, &numbered(doc)).find(asked)
}

#[test]
fn a_number_beside_a_toothed_part_does_not_name_it() {
    let mut doc = CadDocument::new();
    toothed_halves(&mut doc);
    for [a, b] in [
        [[20.0, 0.0], [30.0, 0.0]],
        [[20.0, 0.0], [20.0, 26.0]],
        [[20.0, 26.0], [30.0, 26.0]],
        [[20.0, 0.0], [10.0, 0.0]],
        [[10.0, 0.0], [10.0, 26.0]],
        [[10.0, 26.0], [18.0, 26.0]],
    ] {
        line(&mut doc, a, b);
    }
    numbered_at(&mut doc, 1, [16.0, 13.0], [60.0, 80.0]);
    let one = row(&doc, 1);
    assert!(one.contains("just outside"), "{one}");
    let refused = found(&doc, "1").unwrap_err();
    assert!(refused.contains("just outside"), "{refused}");
    assert!(one.contains("a part of its own or that one: all:"), "{one}");
    numbered_at(&mut doc, 2, [25.0, 13.0], [90.0, 80.0]);
    let (one, two) = (row(&doc, 1), row(&doc, 2));
    assert!(one.contains("which number 2 points into"), "{one} / {two}");
    assert!(!one.contains("all:"), "{one}");
}

#[test]
fn a_name_the_list_gives_twice_is_refused_when_one_is_not_pointed_at() {
    let sheet = |names: &[&str]| {
        let mut doc = CadDocument::new();
        table(&mut doc, 400.0, 1, names);
        for (number, x, wide) in [(1, 0.0, 50.0), (3, 100.0, 40.0), (4, 200.0, 30.0)] {
            hatch(&mut doc, [x, 200.0, x + wide, 220.0], 45.0);
            boxed(&mut doc, [x, 200.0, x + wide, 220.0]);
            numbered_at(&mut doc, number, [x + 15.0, 210.0], [x + 60.0, 260.0]);
        }
        doc
    };
    let one = sheet(&["pin", "plug", "body", "lid"]);
    assert_eq!(found(&one, "pin").unwrap().unwrap().len(), 5);
    let two = sheet(&["pin", "pin", "body", "lid"]);
    let refused = found(&two, "pin").unwrap_err();
    assert!(refused.contains("number 2"), "{refused}");
    assert_eq!(found(&two, "1").unwrap().unwrap().len(), 5);
}

#[test]
fn the_far_edge_of_a_bore_belongs_to_the_sleeve_unless_a_body_stands_against_it() {
    for backed in [false, true] {
        let mut doc = CadDocument::new();
        hatch(&mut doc, [0.0, 0.0, 60.0, 10.0], 45.0);
        hatch(&mut doc, [0.0, 30.0, 60.0, 40.0], 45.0);
        line(&mut doc, [-5.0, 20.0], [65.0, 20.0]);
        let mut edge = |a: [f64; 2], b: [f64; 2]| {
            let (a, b) = (Vector3::new(a[0], a[1], 0.0), Vector3::new(b[0], b[1], 0.0));
            let own = doc.add_entity(EntityType::Line(Line::from_points(a, b)));
            format!("{:X}", own.unwrap().value())
        };
        let part_hidden = [
            edge([0.0, 10.0], [0.0, 13.0]),
            edge([0.0, 27.0], [0.0, 30.0]),
        ];
        let whole = edge([60.0, 10.0], [60.0, 30.0]);
        let past = edge([30.0, 12.0], [30.0, 28.0]);
        if backed {
            edge([60.0, 5.0], [80.0, 5.0]);
            edge([60.0, 35.0], [80.0, 35.0]);
        }
        numbered_at(&mut doc, 1, [20.0, 5.0], [40.0, 80.0]);
        let said = row(&doc, 1);
        let name = said.split([' ', ',']).find(|own| own.starts_with("all:"));
        let held = found(&doc, name.unwrap()).unwrap().unwrap();
        assert!(part_hidden.iter().all(|own| held.contains(own)), "{said}");
        assert_eq!(held.contains(&whole), !backed, "{said}");
        assert!(!held.contains(&past), "{said}");
    }
}

#[test]
fn unequal_halves_join_about_a_shaft_drawn_without_its_middle_line() {
    for shaft in [true, false] {
        let mut doc = CadDocument::new();
        hatch(&mut doc, [0.0, 0.0, 20.0, 40.0], 45.0);
        hatch(&mut doc, [0.0, 60.0, 20.0, 95.0], 45.0);
        if shaft {
            line(&mut doc, [-10.0, 45.0], [30.0, 45.0]);
            line(&mut doc, [-10.0, 55.0], [30.0, 55.0]);
        }
        numbered_at(&mut doc, 1, [10.0, 20.0], [40.0, 120.0]);
        assert_eq!(row(&doc, 1).contains("y0..95"), shaft);
    }
}
