use super::{Form, Side, Stand};
use crate::flat::P2;
use crate::norm::Number;

#[test]
fn stacked_shelf_own_catches_leader_through_stacked_numbers() {
    let stacked = Form::new(Stand::Shelf, Number::USUAL).many(3);
    let center = P2::new(100.0, 60.0);
    let leader = (P2::new(100.0, 20.0), P2::new(100.0, 55.0));
    assert!(stacked.own(leader, center, Side::Right));
    let top_leader = (P2::new(100.0, 100.0), P2::new(100.0, 75.0));
    assert!(stacked.own(top_leader, center, Side::Top));
    let clear = (P2::new(140.0, 60.0), P2::new(106.0, 60.0));
    assert!(!stacked.own(clear, center, Side::Right));
}

#[test]
fn left_side_shelf_balloons_stay_at_least_pitch_apart() {
    use crate::flat::Box2;
    use crate::sheet::ring::{Field, Tip, Wish, ring};

    let form = Form::new(Stand::Shelf, Number::USUAL).tall(7.0);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(180.0, 120.0),
    };
    let rules = [
        (P2::new(0.0, 52.0), P2::new(90.0, 52.0)),
        (P2::new(0.0, 62.0), P2::new(90.0, 62.0)),
    ];
    let wishes = [
        Wish {
            numbers: vec![5],
            tips: vec![
                Tip {
                    at: P2::new(6.0, 56.0),
                    beside: Vec::new(),
                },
                Tip {
                    at: P2::new(6.0, 48.0),
                    beside: Vec::new(),
                },
            ],
        },
        Wish {
            numbers: vec![6],
            tips: vec![
                Tip {
                    at: P2::new(6.0, 66.0),
                    beside: Vec::new(),
                },
                Tip {
                    at: P2::new(6.0, 60.0),
                    beside: Vec::new(),
                },
            ],
        },
    ];
    let field = Field {
        area,
        rules: &rules,
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [true, true, false, true],
    };
    let spots = ring(&wishes, &field);
    assert_eq!(spots.len(), 2);
    let dy = (spots[0].center.y - spots[1].center.y).abs();
    assert!(
        dy >= form.pitch() - 1e-6,
        "left balloons too close: dy={dy} pitch={} spots={spots:?}",
        form.pitch()
    );
}

#[test]
fn stacked_shelf_balloons_clear_full_font_glyph_bounds() {
    use super::super::row::MIN_GAP;
    use super::{ASCENT, DESCENT};
    use crate::TALL;
    use crate::flat::Box2;
    use crate::sheet::ring::{Pick, Wish, part_in};

    let face =
        ttf_parser::Face::parse(include_bytes!("../../../font/ArcLettering.ttf"), 0).unwrap();
    let units = f64::from(face.units_per_em());
    let font_asc = f64::from(face.ascender()) / units;
    let font_desc = -f64::from(face.descender()) / units;
    assert!((ASCENT - font_asc).abs() < 1e-6, "{ASCENT} vs {font_asc}");
    assert!(
        (DESCENT - font_desc).abs() < 1e-6,
        "{DESCENT} vs {font_desc}"
    );

    let digit_bb = face
        .glyph_bounding_box(face.glyph_index('8').unwrap())
        .unwrap();
    let digit_h = 7.0 * TALL * f64::from(digit_bb.y_max - digit_bb.y_min) / units;
    let span_h = 7.0 * TALL * (ASCENT + DESCENT);
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let pitch = base.pitch();
    assert!(
        pitch >= digit_h + MIN_GAP - 1e-6,
        "pitch {pitch} < digit_h {digit_h} + gap {MIN_GAP}"
    );
    assert!(pitch > span_h, "pitch {pitch} <= font span height {span_h}");
    assert!(
        3.0 * pitch <= 6.0 * base.height() + 1e-6,
        "4-item stack span {} exceeds 6 * h ({})",
        3.0 * pitch,
        6.0 * base.height()
    );

    let stack = Wish {
        numbers: vec![15, 16, 17],
        tips: vec![],
    };
    let neighbor = Wish {
        numbers: vec![26],
        tips: vec![],
    };
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 120.0),
    };
    let mut picks = vec![
        Pick {
            wish: &stack,
            side: Side::Right,
            tip: P2::new(110.0, 80.0),
            center: P2::new(136.0, 80.0),
            form: base.many(stack.numbers.len()),
        },
        Pick {
            wish: &neighbor,
            side: Side::Right,
            tip: P2::new(110.0, 48.0),
            center: P2::new(136.0, 48.0),
            form: base.many(neighbor.numbers.len()),
        },
    ];
    part_in(&mut picks, Some(area));

    let size = base.height() * TALL;
    let digit_min = f64::from(digit_bb.y_min) / units;
    let digit_max = f64::from(digit_bb.y_max) / units;
    let mut bands = Vec::new();
    for pick in &picks {
        let last = pick.wish.numbers.len().saturating_sub(1);
        for index in 0..pick.wish.numbers.len() {
            let steps = if pick.side == Side::Top {
                index..last
            } else {
                0..index
            };
            let offset = steps.fold(0.0, |sum, _| sum + pick.form.pitch());
            let shelf_y = if pick.side == Side::Top {
                pick.center.y + offset
            } else {
                pick.center.y - offset
            };
            let baseline = shelf_y + base.rule.gap;
            bands.push((
                pick.wish.numbers[index],
                shelf_y,
                digit_min.mul_add(size, baseline),
                digit_max.mul_add(size, baseline),
            ));
        }
    }
    bands.sort_by(|a, b| a.1.total_cmp(&b.1));
    for pair in bands.windows(2) {
        let (low, high) = (pair[0], pair[1]);
        assert!(
            high.1 - low.1 >= digit_h + MIN_GAP - 1e-6,
            "{} and {} center dist {} < {}",
            low.0,
            high.0,
            high.1 - low.1,
            digit_h + MIN_GAP
        );
        assert!(
            high.2 - low.3 >= MIN_GAP - 1e-6,
            "{} ({}) overlaps {} ({}): gap {}",
            low.0,
            low.3,
            high.0,
            high.2,
            high.2 - low.3
        );
    }
}
