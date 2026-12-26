use super::{Figure, decimals, found};
use crate::tongue::Tongue;

#[test]
fn a_value_takes_the_comma_and_a_designation_keeps_its_point() {
    for (text, size, wanted) in [
        ("Ra 6.3", false, "Ra 6,3"),
        ("A (2.5:1)", false, "A (2,5:1)"),
        ("1:2.5", false, "1:2,5"),
        ("R2.5, draft 1.5\u{b0}", false, "R2,5, draft 1,5\u{b0}"),
        ("class 8.8, 20.12.2026", false, "class 8.8, 20.12.2026"),
        ("M48x1.5", true, "M48x1.5"),
        ("Bearing 55x120x31.5", false, "Bearing 55x120x31,5"),
        (
            "2x M30x1.5-20/\u{2300}28.4x25",
            true,
            "2x M30x1.5-20/\u{2300}28,4x25",
        ),
        ("3x 1.5 x 45\u{b0}", true, "3x 1,5 x 45\u{b0}"),
        ("t = 2.5", false, "t = 2,5"),
        ("t=2.5", false, "t=2,5"),
        ("0.5x45\u{b0}", false, "0,5x45\u{b0}"),
        ("3x 0.5x45\u{b0}", false, "3x 0,5x45\u{b0}"),
        ("C0.5", false, "C0,5"),
        ("2x C0.5, C1.5x45\u{b0}", false, "2x C0,5, C1,5x45\u{b0}"),
        (
            "ABC0.5, PN=12.34, 100-01.02x1",
            false,
            "ABC0.5, PN=12.34, 100-01.02x1",
        ),
        ("ISO 2768-1", false, "ISO 2768-1"),
        ("ISO 2768.1", false, "ISO 2768.1"),
    ] {
        assert_eq!(decimals((text, size)), wanted);
    }
}

#[test]
fn a_number_with_a_unit_is_told_from_names_sizes_and_dates() {
    let text = "Motor 11 kW, M10x1.5, 40k6, 8.8, ISO 2768-mK, 20.12.2026, 13,897 rpm.";
    let seen: Vec<_> = found(text)
        .into_iter()
        .filter(|one| one.unit.is_some())
        .collect();
    let told: Vec<&str> = seen.iter().map(|one| one.number.as_str()).collect();
    assert_eq!(told, ["11", "13,897"]);
    assert_eq!(seen[1].values(), [13.897, 13897.0]);
}

#[test]
fn a_value_is_written_with_the_comma_and_the_figures_of_the_sheet() {
    let figure = Figure {
        tongue: Tongue::plain(),
        comma: true,
    };
    let say = |text: &str| figure.text(text);
    assert_eq!(say("at 13.8773 rpm, class 8.8"), "at 13,88 rpm, class 8.8");
    assert_eq!(say("pitch 108.253 mm"), "pitch 108,253 mm");
    assert_eq!(say("0.5 x 45 and 0.0123456 kW"), "0,5 x 45 and 0,01235 kW");
    assert_eq!(say("helix 12.8386 deg"), "helix 12,8386\u{b0}");
}
