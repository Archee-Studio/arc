use super::{limits, pair, spelled};

#[test]
fn limits_match_the_printed_standard() {
    for (size, class, upper, lower) in [
        (40.0, "k6", 18.0, 2.0),
        (50.0, "k6", 18.0, 2.0),
        (50.1, "k6", 21.0, 2.0),
        (60.0, "H7", 30.0, 0.0),
        (25.0, "h6", 0.0, -13.0),
        (25.0, "g6", -7.0, -20.0),
        (25.0, "f7", -20.0, -41.0),
        (100.0, "d9", -120.0, -207.0),
        (45.0, "c11", -130.0, -290.0),
        (40.0, "js6", 8.0, -8.0),
        (70.0, "m6", 30.0, 11.0),
        (70.0, "n6", 39.0, 20.0),
        (70.0, "p6", 51.0, 32.0),
        (70.0, "r6", 62.0, 43.0),
        (60.0, "s7", 83.0, 53.0),
        (40.0, "K7", 7.0, -18.0),
        (40.0, "K6", 3.0, -13.0),
        (40.0, "M7", 0.0, -25.0),
        (40.0, "N7", -8.0, -33.0),
        (40.0, "P7", -17.0, -42.0),
        (12.0, "N9", 0.0, -43.0),
        (12.0, "P9", -18.0, -61.0),
        (90.0, "G7", 47.0, 12.0),
        (300.0, "M6", -9.0, -41.0),
        (12.0, "k11", 110.0, 0.0),
    ] {
        assert_eq!(limits(size, class), Some((upper, lower)), "{size} {class}");
    }
    assert_eq!(limits(501.0, "H7"), None);
    assert_eq!(limits(40.0, "x6"), None);
}

#[test]
fn symmetric_widths_survive_the_printed_decimal() {
    const BANDS: [f64; 13] = [
        3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0,
    ];
    let mut checked = 0;
    for grade in 3..=14 {
        for size in BANDS {
            let width = arc_design::it_width_um(size, grade).unwrap();
            for name in ["js", "JS"] {
                let class = format!("{name}{grade}");
                let label = spelled(size, (&class, true)).unwrap();
                let (_, printed) = label.split_once('±').unwrap();
                let full = printed.parse::<f64>().unwrap() * 2000.0;
                assert!((full - width).abs() < 1e-9, "{label} at {size} mm");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 312);
}

#[test]
fn limits_read_as_on_a_sheet() {
    assert_eq!(
        spelled(40.0, ("k6", false)).as_deref(),
        Ok("k6 \u{1f}+0.018\u{1f}+0.002\u{1f}")
    );
    assert_eq!(
        spelled(60.0, ("H7/k6", false)).as_deref(),
        Ok("H7/k6 \u{1f}+0.021\u{1f}+0.002\u{1f}")
    );
    assert_eq!(
        spelled(60.0, ("H7", true)).as_deref(),
        Ok("H7 \u{1f}+0.030\u{1f} 0\u{1f}")
    );
    assert_eq!(
        spelled(25.0, ("h6", false)).as_deref(),
        Ok("h6 \u{1f} 0\u{1f}-0.013\u{1f}")
    );
    assert_eq!(pair(0.0125, -0.0125), " \u{b1}0.0125");
    assert!(spelled(40.0, ("x6", false)).is_err());
}
