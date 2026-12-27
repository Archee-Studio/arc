use super::{Anchor, Dim, STACK, Spot, Words, fit_dash, halo_width};
use crate::flat::{Ink, P2};

#[test]
fn halo_scales_with_height_and_clamps() {
    assert!((halo_width(1.0) - 0.4).abs() < 1e-9);
    assert!((halo_width(2.5) - 0.625).abs() < 1e-9);
    assert!((halo_width(5.0) - 0.9).abs() < 1e-9);
}

#[test]
fn fit_dash_starts_and_ends_on_full_dash_and_goes_solid_when_short() {
    let center = [8.0, 1.5, 1.5, 1.5];
    assert!(fit_dash(4.0, &center).0.is_empty());
    let (mark, _) = fit_dash(10.0, &center);
    let wanted = [3.2, 1.2, 1.2, 1.2, 3.2, 1.2];
    assert_eq!(mark.len(), wanted.len());
    assert!(
        mark.iter()
            .zip(wanted)
            .all(|(own, want)| (own - want).abs() < 1e-9),
        "{mark:?}"
    );
    let (fitted, offset) = fit_dash(20.5, &center);
    assert!(offset.abs() < 1e-9);
    assert_eq!(fitted.len(), 4);
    let Some(&first) = fitted.first() else {
        return;
    };
    assert!((first - 8.0).abs() < 1e-9);
    assert!((fitted.iter().sum::<f64>() + first - 20.5).abs() < 1e-9);
    let (fitted, _) = fit_dash(50.0, &center);
    assert_eq!(fitted.len(), 4);
    let Some(&first) = fitted.first() else {
        return;
    };
    assert!((3.0f64.mul_add(fitted.iter().sum::<f64>(), first) - 50.0).abs() < 1e-9);
    let hidden = [3.0, 1.5];
    assert!(fit_dash(4.0, &hidden).0.is_empty());
    let (fitted, _) = fit_dash(12.0, &hidden);
    let [dash, gap] = fitted.as_slice() else {
        return assert_eq!(fitted.len(), 2);
    };
    assert!((dash - 3.0).abs() < 1e-9 && (gap - 1.5).abs() < 1e-9);
}

#[test]
fn stacked_deviations_align_zero_and_stay_compact() {
    let h = 3.5;
    let words = Words {
        at: P2::default(),
        text: format!("40 {STACK}+0.030{STACK} 0{STACK}"),
        height: h,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Dim,
    };
    let (low, high) = words.tall();
    assert!(low.abs() < 1e-9 && high < 2.0 * h);
    let parts = words.split();
    let [_, upper, lower] = parts.as_slice() else {
        return assert_eq!(parts.len(), 3);
    };
    assert_eq!(upper.text, "+0.030");
    assert_eq!(lower.text, "0");
    assert!(lower.at.x > upper.at.x);
    assert!(upper.at.y - lower.at.y >= 1.34 * h);
    assert!((lower.at.y - low).abs() < 1e-9);
    assert!((upper.at.y + upper.height - high).abs() < 1e-9);
}

#[test]
fn stacked_deviations_clear_vertically_on_horizontal_and_slanted_dims() {
    let h = 3.5;
    let tall = 1.37;
    let font_box = (1.075 + 0.32) * tall;
    for angle_deg in [0.0_f64, 24.46_f64, 90.0_f64] {
        let turn = angle_deg.to_radians();
        let words = Words {
            at: P2::default(),
            text: format!("\u{2300}120 {STACK}+0,03{STACK} 0{STACK}"),
            height: h,
            turn,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        };
        let parts = words.split();
        let [_, upper, lower] = parts.as_slice() else {
            return assert_eq!(parts.len(), 3);
        };
        let normal = P2::new(-turn.sin(), turn.cos());
        let sep = P2::new(upper.at.x - lower.at.x, upper.at.y - lower.at.y).dot(normal);
        let gap = sep - font_box * upper.height;
        assert!(
            gap >= 0.5,
            "angle={angle_deg}: expected >=0.5mm normal glyph clearance, got {gap:.3}mm"
        );
    }
}

#[test]
fn wide_accounts_for_slashed_o_and_vietnamese_uppercase_and_unpaired_stack() {
    let w_diam = super::wide("\u{2300}40 H7/k6", 3.5);
    let w_slash = super::wide("\u{00d8}40 H7/k6", 3.5);
    assert!((w_diam - w_slash).abs() < 1e-9);
    assert!(super::wide("ĐỀ", 3.5) >= super::wide("DE", 3.5));

    let broken = Words {
        at: P2::default(),
        text: format!("40 {STACK}+0.02"),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Dim,
    };
    let joined: String = broken.split().into_iter().map(|w| w.text).collect();
    assert!(joined.contains("+0.02"), "got {joined:?}");
}

#[test]
fn a_size_text_set_far_from_its_arrows_stays_joined_by_the_line() {
    let at = |x: f64, y: f64| P2::new(x, y);
    let dim = Dim {
        a: at(100.0, 0.0),
        b: at(108.0, 0.0),
        line: at(0.0, 10.0),
        turn: 0.0,
        label: "20 N9/h9".to_owned(),
        value: 8.0,
        bare: false,
        slide: 0.0,
        spot: Some(Box::new(Spot {
            starts: (at(100.0, 0.0), at(108.0, 0.0)),
            ends: Some((at(97.0, 10.0), at(111.0, 10.0))),
            text: Some(at(40.0, 10.0)),
            turn: None,
            out: Some(true),
            past: 1.0,
            height: 3.5,
            arrow: 2.5,
        })),
        layer: None,
    };
    let reach = dim
        .lines()
        .iter()
        .map(|(from, to)| from.x.min(to.x))
        .fold(f64::MAX, f64::min);
    assert!(reach < 40.0, "{reach}");
}

#[test]
fn a_size_text_set_beside_a_vertical_line_gets_a_lead_to_it() {
    let at = |x: f64, y: f64| P2::new(x, y);
    let dim = Dim {
        a: at(100.0, 0.0),
        b: at(100.0, 8.0),
        line: at(90.0, 0.0),
        turn: std::f64::consts::FRAC_PI_2,
        label: "8 JS9/h9".to_owned(),
        value: 8.0,
        bare: false,
        slide: 0.0,
        spot: Some(Box::new(Spot {
            starts: (at(100.0, 0.0), at(100.0, 8.0)),
            ends: None,
            text: Some(at(30.0, 4.0)),
            turn: Some(0.0),
            out: Some(true),
            past: 1.0,
            height: 3.5,
            arrow: 2.5,
        })),
        layer: None,
    };
    let lead = dim
        .lines()
        .into_iter()
        .any(|(from, to)| from.x.min(to.x) < 60.0 && from.x.max(to.x) > 80.0);
    assert!(lead);
}
