use super::*;

fn a0(numerator: f64, denominator: f64) -> Layout {
    let mut layout = Layout::new("A0");
    layout.paper_width = 1189.0;
    layout.paper_height = 841.0;
    layout.plot_paper_units = 1;
    layout.plot_type = LAYOUT_PLOT;
    layout.plot_scale_type = 16;
    layout.plot_scale_numerator = numerator;
    layout.plot_scale_denominator = denominator;
    layout.min_limits = (0.0, 0.0);
    layout.max_limits = (1189.0, 841.0);
    layout
}

fn drawn() -> Area {
    Area {
        low: P2::new(0.0, 0.0),
        high: P2::new(1189.0, 841.0),
    }
}

#[test]
fn standard_scale_wins_over_a_stale_ratio() {
    let mut layout = a0(0.0078125, 12.0);
    layout.plot_flags.use_standard_scale = true;
    let placed = place(&layout, drawn()).unwrap();
    assert!((placed.scale - 1.0).abs() < 1e-12, "scale {}", placed.scale);
}

#[test]
fn a_standard_scale_on_inch_paper_counts_inches() {
    let mut layout = a0(1.0, 1.0);
    layout.plot_paper_units = 0;
    layout.plot_flags.use_standard_scale = true;
    layout.plot_scale_type = 21;
    let placed = place(&layout, drawn()).unwrap();
    assert!(
        (placed.scale - 25.4 / 16.0).abs() < 1e-12,
        "scale {}",
        placed.scale
    );
}

#[test]
fn custom_ratio_is_kept_without_the_standard_flag() {
    let placed = place(&a0(1.0, 2.0), drawn()).unwrap();
    assert!((placed.scale - 0.5).abs() < 1e-12, "scale {}", placed.scale);
}

#[test]
fn every_standard_scale_is_positive() {
    assert!((1..=33).all(|kind| standard(kind).is_some_and(|s| s > 0.0)));
    assert_eq!(standard(0), None);
    assert!((standard(26).unwrap() - 0.01).abs() < 1e-15);
}
