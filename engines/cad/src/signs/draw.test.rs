use super::{AROUND_R, AROUND_X, CELL, HIGH, Look, SIGNS, finish, gauge};
use crate::flat::{P2, Path2};
use crate::paper::{Item, Lead, Sign, wide};
use crate::signs::read::Tier;

fn sample(name: &str, value: &str, to: &[&str]) -> Look {
    let sign = SIGNS.iter().position(|s| s.name == name).unwrap();
    Look::Gauge {
        sign,
        value: value.to_owned(),
        round: name == "position",
        material: None,
        zone: None,
        to: to.iter().map(|s| (*s).to_owned()).collect(),
        all_around: false,
        lower: None,
    }
}

fn rings(items: &[Item]) -> Vec<(P2, f64)> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(s) => match s.path {
                Path2::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                } if (sweep - std::f64::consts::TAU).abs() < 1e-6 => Some((center, radius)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn walls(items: &[Item], y0: f64, y1: f64) -> Vec<f64> {
    let mut xs: Vec<f64> = items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(s) => match s.path {
                Path2::Line(a, b)
                    if (a.x - b.x).abs() < 1e-6
                        && (a.y.min(b.y) - y0).abs() < 1e-6
                        && (a.y.max(b.y) - y1).abs() < 1e-6 =>
                {
                    Some(a.x)
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs
}

#[test]
fn finish_places_value_above_bar_without_overlapping_process() {
    let look = Look::Finish {
        text: "Ra 3.2".to_owned(),
        machined: Some(true),
        around: false,
        process: "milled".to_owned(),
    };
    let (sign, _) = finish(&look, P2::default(), 0.0).unwrap();
    let value = sign.tags.iter().find(|t| t.name == "VALUE").unwrap();
    let process = sign.tags.iter().find(|t| t.name == "PROCESS").unwrap();
    assert!(value.words.at.y > HIGH);
    assert!(process.words.at.y > value.words.at.y + value.words.height);
}

#[test]
fn datum_material_modifiers_fit_inside_datum_boxes() {
    let mut look = sample("position", "0.05", &["A(M)", "B(L)"]);
    if let Look::Gauge { material, .. } = &mut look {
        *material = Some('M');
    }
    let drawn = gauge(&look).unwrap();
    let xs = walls(&drawn.parts, 0.0, CELL);
    let mods: Vec<_> = drawn
        .tags
        .iter()
        .filter(|t| t.name == "DATUM_MOD")
        .collect();
    assert_eq!((xs.len(), mods.len()), (5, 2));
    let (a, b) = (mods.first().unwrap(), &mods[1]);
    assert_eq!((a.words.text.as_str(), b.words.text.as_str()), ("M", "L"));
    assert!(a.words.at.x > xs[2] && a.words.at.x < xs[3]);
    assert!(b.words.at.x > xs[3] && b.words.at.x < xs[4]);
    let letter_a = drawn.tags.iter().find(|t| t.words.text == "A").unwrap();
    assert!(letter_a.words.at.x + wide("A", letter_a.words.height) < a.words.at.x - 1.5);
    let code = drawn.code.unwrap();
    assert!(code.contains("A{\\Fgdt;m}") && code.contains("B{\\Fgdt;l}"));
}

#[test]
fn zone_modifiers_render_inside_tolerance_box() {
    for (word, coded) in [("P", true), ("UZ", false), ("CZ", false)] {
        let mut look = sample("surface profile", "0.2", &["A"]);
        if let Look::Gauge { zone, .. } = &mut look {
            *zone = Some(word.to_owned());
        }
        let drawn = gauge(&look).unwrap();
        let xs = walls(&drawn.parts, 0.0, CELL);
        let val = drawn.tags.iter().find(|t| t.name == "VALUE").unwrap();
        let zone = drawn.tags.iter().find(|t| t.name == "ZONE").unwrap();
        assert_eq!(zone.words.text, word);
        assert!(zone.words.at.x > val.words.at.x + wide(&val.words.text, val.words.height));
        assert!(zone.words.at.x < xs[2]);
        assert_eq!(drawn.code.is_some(), coded);
        if coded {
            assert!(drawn.code.unwrap().contains("{\\Fgdt;p}"));
        }
    }
}

#[test]
fn all_around_circle_moves_to_leader_elbow() {
    let mut look = sample("surface profile", "0.2", &["A"]);
    if let Look::Gauge { all_around, .. } = &mut look {
        *all_around = true;
    }
    let drawn = gauge(&look).unwrap();
    assert!(drawn.code.is_none());
    let has_ring = |list: &[(P2, f64)], at: P2| {
        list.iter().any(|(c, r)| {
            (c.x - at.x).abs() < 1e-6 && (c.y - at.y).abs() < 1e-6 && (*r - AROUND_R).abs() < 1e-6
        })
    };
    assert!(has_ring(
        &rings(&drawn.parts),
        P2::new(AROUND_X, CELL / 2.0)
    ));
    let elbow = P2::new(50.0, 20.0);
    let sign = Sign {
        name: "ARC_FRAME",
        at: P2::new(20.0, 16.5),
        turn: 0.0,
        parts: drawn.parts,
        tags: drawn.tags,
        leads: vec![Lead {
            points: vec![P2::new(60.0, 30.0), elbow, P2::new(46.0, 20.0)],
            dot: false,
            arrow: 3.0,
        }],
        code: drawn.code,
        grid: None,
        layer: None,
    };
    assert!(has_ring(&rings(&sign.placed()), elbow));
}

#[test]
fn composite_two_tier_frame_stacks_rows_with_shared_symbol() {
    let mut look = sample("position", "0.5", &["A", "B(M)", "C"]);
    if let Look::Gauge {
        material, lower, ..
    } = &mut look
    {
        *material = Some('M');
        *lower = Some(Tier {
            value: "0.1".to_owned(),
            round: true,
            material: Some('M'),
            zone: None,
            to: vec!["A".to_owned()],
        });
    }
    let drawn = gauge(&look).unwrap();
    assert!(drawn.code.is_none());
    let tall = walls(&drawn.parts, 0.0, 2.0 * CELL);
    assert_eq!(tall.len(), 2);
    assert!(tall.first().unwrap().abs() < 1e-6 && (tall[1] - CELL).abs() < 1e-6);
    let upper_val = drawn.tags.iter().find(|t| t.name == "VALUE").unwrap();
    let lower_val = drawn.tags.iter().find(|t| t.name == "LOWER_VALUE").unwrap();
    assert!(upper_val.words.at.y > CELL && upper_val.words.at.y < 2.0 * CELL);
    assert!(lower_val.words.at.y > 0.0 && lower_val.words.at.y < CELL);
    let upper_xs = walls(&drawn.parts, CELL, 2.0 * CELL);
    let lower_xs = walls(&drawn.parts, 0.0, CELL);
    assert_eq!((upper_xs.len(), lower_xs.len()), (4, 2));
    assert!(*upper_xs.last().unwrap() > *lower_xs.last().unwrap());
}
