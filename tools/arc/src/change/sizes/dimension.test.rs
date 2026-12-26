use super::*;

#[test]
fn a_dimension_drawn_through_a_scaled_window_grows_with_it() {
    let plain = straight([0.0, 0.0, 40.0, 0.0], [20.0, 10.0], Way::Level, 1.0);
    let grown = straight([0.0, 0.0, 40.0, 0.0], [20.0, 10.0], Way::Level, 2.0);
    let long = |line: &[f64; 4]| (line[2] - line[0]).hypot(line[3] - line[1]);
    let arrows = |picture: &Picture| {
        picture
            .lines
            .iter()
            .filter(|line| {
                let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
                near(line[0], 0.0) && near(line[1], 10.0) && !near(line[3], 10.0)
            })
            .map(long)
            .collect::<Vec<_>>()
    };
    assert_eq!(arrows(&plain).len(), 2);
    for (one, two) in arrows(&plain).iter().zip(arrows(&grown)) {
        assert!((two - 2.0 * one).abs() < 1e-9, "{one} {two}");
    }
    assert!((plain.spot[1] - 11.0).abs() < 1e-9);
    assert!((grown.spot[1] - 12.0).abs() < 1e-9);
    assert_eq!(plain.value, grown.value);
}
