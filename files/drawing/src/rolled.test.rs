use arc_geom::sheet::{Block, Color, Curve, Fill, Item, Label, Layer, Look, Mark, Placed, Sheet};

use super::flat::flat;
use super::teeth::{cuts, section_at};
use super::{Parts, near, rolled, rolled_parts, rolled_text};

fn item(handle: &str, mark: Mark) -> Item {
    Item {
        id: 0,
        look: Look {
            handle: handle.to_owned(),
            layer: 0,
            color: None,
            linetype: None,
            lineweight: None,
            stretch: None,
        },
        mark,
    }
}

fn hatch(handle: &str, [x0, y0, x1, y1]: [f64; 4]) -> Item {
    let fill = Fill {
        loops: vec![vec![x0, y0, x1, y0, x1, y1, x0, y1]],
        solid: false,
        pattern: None,
        angle: 45.0,
        scale: 1.0,
        lines: Vec::new(),
    };
    item(handle, Mark::Hatch(fill))
}

fn line(a: [f64; 2], b: [f64; 2]) -> Mark {
    Mark::Line([a[0], a[1], b[0], b[1]])
}

fn section([d, outside, width]: [f64; 3], y: f64) -> Vec<Mark> {
    let (inner, outer, half) = (d / 2.0, outside / 2.0, width / 2.0);
    let (at, ball) = (f64::midpoint(inner, outer), (outside - d) * 0.15);
    let lip = (outer - inner) * 0.3;
    let gap = (ball * ball - (at - inner - lip).powi(2)).sqrt();
    let mut out = Vec::new();
    for side in [-1.0_f64, 1.0] {
        out.push(Mark::Circle {
            centre: [side * at, y],
            radius: ball,
        });
        out.push(line([side * at, y - ball], [side * at, y + ball]));
        for level in [inner, outer] {
            out.push(line([side * level, y - half], [side * level, y + half]));
        }
        for end in [-1.0_f64, 1.0] {
            let face = end.mul_add(half, y);
            out.push(line([side * inner, face], [side * outer, face]));
            for level in [inner + lip, outer - lip] {
                out.push(line(
                    [side * level, face],
                    [side * level, end.mul_add(gap, y)],
                ));
            }
        }
    }
    out
}

fn loose(size: [f64; 3], y: f64, name: &str) -> Vec<Item> {
    let marks = section(size, y).into_iter().enumerate();
    marks
        .map(|(at, mark)| item(&format!("{name}{at}"), mark))
        .collect()
}

fn sheet(items: Vec<Item>, blocks: Vec<Block>) -> Sheet {
    Sheet {
        layers: vec![Layer {
            name: "0".to_owned(),
            color: Color::Index(7),
            linetype: "Continuous".to_owned(),
            lineweight: None,
            off: false,
            locked: false,
        }],
        items,
        blocks,
        ..Sheet::default()
    }
}

fn placed(handle: &str, at: [f64; 2], scale: [f64; 2], rotation: f64) -> Item {
    let own = Placed {
        block: "*U1".to_owned(),
        at,
        scale,
        rotation,
        attribs: Vec::new(),
        array: None,
    };
    item(handle, Mark::Insert(own))
}

fn block(size: [f64; 3]) -> Block {
    Block {
        name: "*U1".to_owned(),
        base: None,
        items: loose(size, 0.0, "in"),
    }
}

#[test]
fn a_block_takes_the_loose_hatch_inside_it_and_no_neighbour() {
    let items = vec![
        placed("B", [100.0, 50.0], [1.0, 1.0], 0.0),
        hatch("H", [113.0, 42.0, 118.0, 58.0]),
        hatch("NEXT", [113.0, 58.5, 118.0, 70.0]),
        item("FACE", line([112.5, 58.5], [131.0, 58.5])),
    ];
    let found = rolled(&sheet(items, vec![block([25.0, 62.0, 17.0])]));
    assert_eq!(found.len(), 1, "{found:?}");
    let own = found.first().unwrap();
    assert_eq!(own.name.as_deref(), Some("6305 or 7305 AC"));
    assert_eq!(own.handles, ["B", "H"]);
    assert!(!own.shared);
}

#[test]
fn a_turned_and_mirrored_block_keeps_its_size() {
    for (scale, rotation) in [
        ([-1.0, 1.0], 180.0),
        ([1.0, 1.0], 90.0),
        ([1.0, -1.0], 30.0),
    ] {
        let items = vec![placed("B", [7.0, 9.0], scale, rotation)];
        let found = rolled(&sheet(items, vec![block([30.0, 72.0, 19.0])]));
        assert_eq!(found.len(), 1, "{rotation}");
        assert_eq!(
            found.first().unwrap().name.as_deref(),
            Some("6306 or 7306 AC")
        );
    }
}

#[test]
fn loose_lines_are_found_whole() {
    let items = loose([25.0, 62.0, 17.0], 0.0, "L");
    let all = items.len();
    let found = rolled(&sheet(items, Vec::new()));
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().unwrap().handles.len(), all);
}

#[test]
fn a_size_outside_the_table_is_told_without_a_name() {
    let own = sheet(loose([45.0, 78.0, 17.0], 0.0, "L"), Vec::new());
    assert_eq!(rolled(&own).first().unwrap().name, None);
    assert!(rolled_text(&own, &[]).contains("45x78x17, size not in the table"));
}

#[test]
fn balls_of_two_on_one_shaft_are_not_paired_across() {
    for size in [[80.0, 140.0, 26.0], [45.0, 75.0, 16.0]] {
        let mut items = loose(size, 0.0, "A");
        items.extend(loose(size, 291.0, "B"));
        let found = rolled(&sheet(items, Vec::new()));
        assert_eq!(found.len(), 2, "{size:?} {found:?}");
        assert!(found.iter().all(|own| (own.size[0] - size[0]).abs() < 1e-6));
    }
}

#[test]
fn two_equal_holes_in_a_plate_are_nothing() {
    let mut items = Vec::new();
    for x in [-30.0, 30.0] {
        let hole = Mark::Circle {
            centre: [x, 0.0],
            radius: 5.0,
        };
        items.push(item("O", hole));
    }
    for x in [-50.0, -10.0, 10.0, 50.0] {
        items.push(item("V", line([x, -20.0], [x, 20.0])));
    }
    for y in [-20.0, 20.0] {
        items.push(item("H", line([-50.0, y], [50.0, y])));
    }
    let own = sheet(items, Vec::new());
    assert!(rolled(&own).is_empty());
    assert!(rolled_text(&own, &[]).is_empty());
}

#[test]
fn a_part_the_file_already_names_is_not_told_again() {
    let mut own = sheet(loose([25.0, 62.0, 17.0], 0.0, "L"), Vec::new());
    own.bundles = vec![vec!["L0".to_owned()]];
    own.labels = vec![Label::default()];
    assert!(!rolled_text(&own, &[]).is_empty());
    own.labels = vec![Label {
        name: "given".to_owned(),
        about: String::new(),
    }];
    assert!(rolled_text(&own, &[]).is_empty());
}

fn beziers([x, y]: [f64; 2], r: f64) -> Mark {
    let k = r * 0.552_284_75;
    let turn = [
        [r, 0.0],
        [r, k],
        [k, r],
        [0.0, r],
        [-k, r],
        [-r, k],
        [-r, 0.0],
        [-r, -k],
        [-k, -r],
        [0.0, -r],
        [k, -r],
        [r, -k],
        [r, 0.0],
    ];
    let knots = [0.0, 1.0, 2.0, 3.0, 4.0].into_iter().enumerate();
    let knots = knots.flat_map(|(at, knot)| vec![knot; if at % 4 == 0 { 4 } else { 3 }]);
    Mark::Spline(Curve {
        control: turn.iter().flat_map(|[a, b]| [a + x, b + y]).collect(),
        fit: Vec::new(),
        degree: 3,
        knots: knots.collect(),
        weights: Vec::new(),
        closed: false,
    })
}

#[test]
fn balls_turned_into_curves_at_half_size_are_still_read() {
    let mut items = loose([17.5, 40.0, 10.5], 0.0, "L");
    for own in &mut items {
        if let Mark::Circle { centre, radius } = own.mark {
            own.mark = beziers(centre, radius);
        }
    }
    let own = sheet(items, Vec::new());
    assert!(
        rolled_text(&own, &[]).contains("17.5x40x10.5, size of 6307 or 7307 AC if drawn at 1:2")
    );
}

fn rim(side: f64, foot: f64) -> Vec<[f64; 2]> {
    [
        [15.0, 0.0],
        [30.0, 0.0],
        [28.0, 1.0],
        [30.0, 2.0],
        [28.0, 3.0],
        [30.0, 4.0],
        [30.0, 6.0],
        [15.0, 6.0],
    ]
    .map(|[x, y]| [x * side, y + foot])
    .to_vec()
}

fn ring(foot: f64) -> (Vec<Item>, Vec<Vec<f64>>) {
    let halves = [-1.0, 1.0].map(|side| rim(side, foot));
    let mut lines = Vec::new();
    for (half, points) in halves.iter().enumerate() {
        let next = points.iter().cycle().skip(1);
        for (at, (a, b)) in points.iter().zip(next).enumerate() {
            lines.push(item(&format!("T{half}{at}"), line(*a, *b)));
        }
    }
    (lines, halves.map(|own| own.concat()).to_vec())
}

fn spelled(own: &Sheet) -> String {
    let parts = rolled_parts(own, &[]);
    let rows = rolled_text(own, &[]);
    let rows = rows.lines().map(|row| {
        let Some((name, rest)) = row
            .split_once(": ")
            .filter(|own| own.0.starts_with(" all:"))
        else {
            return row.to_owned();
        };
        let (name, count) = name.trim_start().split_once(", ").unwrap();
        let held = parts.unfold(&[name.to_owned()]).unwrap();
        assert_eq!(count, format!("{} items", held.len()));
        format!(" {rest}: {}", held.join(" "))
    });
    rows.collect::<Vec<_>>().join("\n")
}

fn filled(handle: &str, loops: Vec<Vec<f64>>) -> Item {
    let mut own = hatch(handle, [0.0; 4]);
    if let Mark::Hatch(fill) = &mut own.mark {
        fill.loops = loops;
    }
    own
}

#[test]
fn teeth_on_both_rims_make_one_ring_that_touches_its_neighbour() {
    let (mut items, loops) = ring(8.5);
    items.push(placed("B", [0.0, 0.0], [1.0, 1.0], 0.0));
    items.push(filled("FILL", loops));
    items.push(item("LONG", line([15.0, 14.5], [60.0, 14.5])));
    let text = spelled(&sheet(items, vec![block([25.0, 62.0, 17.0])]));
    let row = text.lines().last().unwrap();
    assert!(
        row.contains("touches the ball bearing centred 0,0: FILL T00"),
        "{text}"
    );
    assert!(!row.contains("LONG"));
    assert_eq!(row.matches(" T").count(), 16, "{row}");
}

#[test]
fn a_hatch_shared_with_other_parts_is_told_and_left_out() {
    let (mut items, mut loops) = ring(0.0);
    loops.push(vec![90.0, 0.0, 99.0, 0.0, 99.0, 9.0]);
    items.push(filled("FILL", loops));
    let text = spelled(&sheet(items, Vec::new()));
    assert!(
        text.contains("its hatch FILL also fills other parts: T00"),
        "{text}"
    );
}

#[test]
fn a_toothed_half_without_a_mate_is_nothing() {
    let (mut items, mut loops) = ring(0.0);
    loops.truncate(1);
    items.push(filled("FILL", loops));
    assert!(rolled_text(&sheet(items, Vec::new()), &[]).is_empty());
}

fn rollers([d, outside, width]: [f64; 3], long: f64) -> Vec<Item> {
    let (inner, outer, half) = (d / 2.0, outside / 2.0, width / 2.0);
    let (at, thick) = (f64::midpoint(inner, outer), (outer - inner) * 0.2);
    let y = 0.0;
    let mut marks = Vec::new();
    for side in [-1.0_f64, 1.0] {
        let (near, far) = (side * (at - thick), side * (at + thick));
        marks.push(line([far, y - long], [far, y + long]));
        marks.push(line([near, y - long], [far, y - long]));
        marks.push(line([near, y + long], [far, y + long]));
        for level in [inner, outer] {
            marks.push(line([side * level, y - half], [side * level, y + half]));
        }
        for face in [y - half, y + half] {
            marks.push(line([side * inner, face], [side * outer, face]));
        }
    }
    let marks = marks.into_iter().enumerate();
    marks
        .map(|(at, mark)| item(&format!("R{at}"), mark))
        .collect()
}

#[test]
fn rollers_are_named_only_at_a_size_of_their_own_table() {
    let found = rolled(&sheet(rollers([25.0, 52.0, 15.0], 3.0), Vec::new()));
    assert_eq!(found.len(), 1, "{found:?}");
    let own = found.first().unwrap();
    assert_eq!(own.about, "roller bearing");
    assert!(
        own.name
            .as_deref()
            .is_some_and(|name| name.contains("NU205"))
    );
    assert_eq!(own.handles.len(), 14);
    let other = rolled(&sheet(rollers([26.0, 53.0, 15.0], 3.0), Vec::new()));
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn a_shaft_line_across_the_bore_is_not_the_bearing() {
    let mut items = loose([25.0, 62.0, 17.0], 0.0, "L");
    let all = items.len();
    items.push(item("SHAFT", line([-12.5, 8.5], [12.5, 8.5])));
    let found = rolled(&sheet(items, Vec::new()));
    let own = found.first().unwrap();
    assert!(!own.handles.contains(&"SHAFT".to_owned()));
    assert_eq!(own.handles.len(), all);
}

#[test]
fn a_bearing_with_shut_rollers_is_told_once() {
    for long in [2.4, 2.7, 3.5] {
        let mut items = rollers([25.0, 52.0, 15.0], long);
        for (name, x) in [("S1", -16.55), ("S2", 16.55)] {
            items.push(item(name, line([x, -long], [x, long])));
        }
        let found = rolled(&sheet(items, Vec::new()));
        assert_eq!(found.len(), 1, "{long}: {found:?}");
        assert_eq!(found.first().unwrap().handles.len(), 16);
    }
}

#[test]
fn a_chipped_tooth_still_counts() {
    let (mut items, mut loops) = ring(0.0);
    let first = loops.first_mut().unwrap();
    let points: Vec<[f64; 2]> = first.chunks(2).map(|own| [own[0], own[1]]).collect();
    let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let tips: Vec<usize> = (1..points.len() - 1)
        .filter(|at| {
            let (a, b) = (
                far(points[at - 1], points[*at]),
                far(points[*at], points[at + 1]),
            );
            (a - b).abs() < 1e-6 && a < 4.0
        })
        .collect();
    let middle = tips[tips.len() / 2];
    let toward = |to: [f64; 2]| {
        let from = points[middle];
        let part = 0.02;
        [0, 1].map(|at| (to[at] - from[at]).mul_add(part, from[at]))
    };
    let chip = [toward(points[middle - 1]), toward(points[middle + 1])].concat();
    first.splice(middle * 2..middle * 2 + 2, chip);
    items.push(filled("FILL", loops));
    let text = rolled_text(&sheet(items, Vec::new()), &[]);
    assert!(
        text.contains("toothed rings seen by the teeth on their rim, 1"),
        "{text}"
    );
}

fn unhatched(turn: f64) -> Vec<Item> {
    let teeth = [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0].into_iter().enumerate();
    let half: Vec<[f64; 2]> = teeth
        .map(|(at, deep)| {
            [
                turn.mul_add(-deep, 30.0),
                f64::from(u8::try_from(at).unwrap()),
            ]
        })
        .chain([[20.0, 6.0], [20.0, 0.0]])
        .collect();
    let mut out = Vec::new();
    for side in [-1.0_f64, 1.0] {
        for (at, from) in half.iter().enumerate() {
            let to = half[(at + 1) % half.len()];
            let mark = line([side * from[0], from[1]], [side * to[0], to[1]]);
            out.push(item(&format!("E{side}{at}"), mark));
        }
    }
    out.push(item("ACROSS", line([20.0, 0.0], [-20.0, 0.0])));
    out
}

#[test]
fn a_toothed_ring_without_its_hatch_is_found_by_its_two_shut_halves() {
    let text = spelled(&sheet(unhatched(0.8), Vec::new()));
    assert!(text.contains("on their rim, 1"), "{text}");
    let row = text.lines().last().unwrap();
    assert!(row.starts_with(" x-30..30 y0..6"), "{text}");
    assert_eq!(row.matches(" E").count(), 18, "{text}");
    assert!(!row.contains("ACROSS"));
    let mut open = unhatched(0.8);
    open.retain(|own| own.look.handle != "E17");
    assert!(spelled(&sheet(open, Vec::new())).is_empty());
}

#[test]
fn a_ring_whose_face_runs_on_says_that_lines_are_missing() {
    let whole = spelled(&sheet(unhatched(0.8), Vec::new()));
    assert!(!whole.contains("belong to longer lines"), "{whole}");
    let mut items = unhatched(0.8);
    for own in &mut items {
        if let ("E-16" | "E16", Mark::Line([_, _, x, _])) =
            (own.look.handle.as_str(), &mut own.mark)
        {
            *x /= 2.0;
        }
    }
    let text = spelled(&sheet(items, Vec::new()));
    let told = text
        .lines()
        .skip(2)
        .all(|row| row.contains("belong to longer lines"));
    assert!(told, "{text}");
}

#[test]
fn an_edge_that_runs_over_two_fills_of_one_part_belongs_to_it() {
    let spots = [[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [0.0, 10.0]];
    let ends = spots.iter().zip(spots.iter().cycle().skip(1));
    let mut items: Vec<Item> = ends
        .enumerate()
        .map(|(at, (a, b))| item(&format!("E{at}"), line(*a, *b)))
        .collect();
    items.push(item("PAST", line([30.0, 10.0], [90.0, 10.0])));
    let fills = [0.0, 20.0].map(|x| vec![x, 0.0, x + 20.0, 0.0, x + 20.0, 10.0, x, 10.0]);
    items.push(filled("FILL", fills.to_vec()));
    let own = sheet(items.clone(), Vec::new());
    let (cuts, all) = (cuts(&items), flat(&own, &items));
    let spot = [10.0, 5.0];
    let (_, found) = section_at(&cuts, &all, spot, &[spot]).unwrap();
    let mut tops = found.tops;
    tops.sort_unstable();
    assert_eq!(tops, [0, 1, 2, 3, 5]);
}

#[test]
fn a_neighbours_line_on_another_layer_over_an_edge_is_told_apart() {
    let mut items = loose([25.0, 62.0, 17.0], 0.0, "L");
    let all = items.len();
    let bore = [[-12.5, -8.5], [-12.5, 8.5]];
    let mut shaft = item("SHAFT", line(bore[0], bore[1]));
    shaft.look.layer = 1;
    items.push(shaft);
    let own = sheet(items, Vec::new());
    let found = rolled(&own);
    let first = found.first().unwrap();
    assert_eq!(
        (first.handles.len(), first.over.as_slice()),
        (all, ["SHAFT".to_owned()].as_slice())
    );
    assert!(rolled_text(&own, &[]).contains("; not part of all:L0: SHAFT, lines on another layer"));
}

#[test]
fn a_part_name_stands_for_all_of_its_lines_and_an_unknown_one_is_refused() {
    let mut items = loose([25.0, 62.0, 17.0], 0.0, "A");
    let all = items.len();
    items.extend(loose([25.0, 62.0, 17.0], 200.0, "B"));
    let own = sheet(items, Vec::new());
    let found = rolled(&own);
    let first = found.first().unwrap();
    let name = format!("all:{}", first.handles[0]);
    assert!(rolled_text(&own, &[]).contains(&format!("{name}, {all} items")));
    let parts = rolled_parts(&own, &[]);
    let asked = [
        name.to_lowercase(),
        first.handles[1].clone(),
        "Z9".to_owned(),
    ];
    let mut want = first.handles.clone();
    want.push("Z9".to_owned());
    assert_eq!(parts.unfold(&asked), Ok(want));
    let lost = parts.unfold(&["all:Z9".to_owned()]).unwrap_err();
    assert!(lost.contains("no part is called \"all:Z9\""), "{lost}");
}

#[test]
fn two_parts_that_start_with_one_line_get_no_name() {
    let own = |rest: &[&str]| -> Vec<String> { rest.iter().map(ToString::to_string).collect() };
    let (one, two) = (own(&["1", "2", "3", "4"]), own(&["1", "5", "6", "7"]));
    let parts = Parts::of([one.as_slice(), two.as_slice()].into_iter());
    assert_eq!(parts.said(&one), "1 2 3 4");
    assert!(parts.unfold(&["all:1".to_owned()]).is_err());
}

#[test]
fn a_part_says_whether_it_is_the_lower_or_the_upper_one() {
    let mut items = loose([25.0, 62.0, 17.0], 0.0, "A");
    items.extend(loose([25.0, 62.0, 17.0], 200.0, "B"));
    let found = rolled(&sheet(items.clone(), Vec::new()));
    let text = rolled_text(&sheet(items, Vec::new()), &[]);
    let words = if near(found[0].at[0], found[1].at[0]) {
        [
            "the lowest of 2 on the upright line",
            "the highest of 2 on the upright line",
        ]
    } else {
        [
            "the leftmost of 2 on the level line",
            "the rightmost of 2 on the level line",
        ]
    };
    for (at, word) in [(0.0, words[0]), (200.0, words[1])] {
        let own = found
            .iter()
            .find(|own| near(own.at[0] + own.at[1], at))
            .unwrap();
        let row = text
            .lines()
            .find(|row| row.contains(&format!("all:{}", own.handles[0])));
        assert!(row.unwrap().contains(word), "{text}");
    }
}

#[test]
fn a_list_of_some_lines_names_the_whole_parts_they_belong_to() {
    let mut items = loose([25.0, 62.0, 17.0], 0.0, "A");
    let all = items.len();
    items.extend(loose([25.0, 62.0, 17.0], 200.0, "B"));
    let parts = rolled_parts(&sheet(items, Vec::new()), &[]);
    let first = parts.find("A1").unwrap().unwrap();
    let said = parts.within(&first[..2]);
    let name = format!(
        "all:{}, {all} items, 2 listed here: ball bearing 25x62x17",
        first[0]
    );
    assert!(said.contains(&name), "{said}");
    assert_eq!(said.matches("all:").count(), 2, "{said}");
    assert_eq!(parts.within(&["ZZ".to_owned()]), "");
}
