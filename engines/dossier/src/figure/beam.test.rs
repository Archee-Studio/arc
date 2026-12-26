use super::super::load::{Beam, tests};
use super::super::tongue::Tongue;
use super::drawn;

#[test]
fn no_text_meets_a_line_or_another_text() {
    for language in ["en", "vi"] {
        let design = tests::built(language);
        let tongue = Tongue::of(&design.root);
        for name in ["middle", "last", "bare"] {
            let node = design.root.find(name).unwrap();
            let beam = Beam::of(node, Some(&design.root)).unwrap();
            let crowded = drawn(&beam, tongue).crowded();
            assert!(crowded.is_empty(), "{language} {name}: {crowded:?}");
        }
    }
}

#[test]
fn shear_force_diagrams_appear_in_english_and_vietnamese_svg() {
    for (language, expected) in [
        ("en", ["Shear force Qy, N", "Shear force Qx, N"]),
        ("vi", ["Lực cắt Qy, N", "Lực cắt Qx, N"]),
    ] {
        let design = tests::built(language);
        let tongue = Tongue::of(&design.root);
        let node = design.root.find("middle").unwrap();
        let beam = Beam::of(node, Some(&design.root)).unwrap();
        let drawing = drawn(&beam, tongue).drawing();
        let svg = drawing.svg();
        for label in expected {
            assert!(svg.contains(label), "{language}: missing {label}\n{svg}");
        }
        let horizontal_steps = drawing
            .lines
            .iter()
            .filter(|(a, b, pen)| {
                *pen == crate::drawing::Pen::Bold
                    && (a.y - b.y).abs() < 1e-6
                    && (b.x - a.x).abs() > 1.0
            })
            .count();
        assert!(
            horizontal_steps >= 6,
            "{language}: expected stepped shear bars, got {horizontal_steps}"
        );
        let max_label_y = drawing
            .labels
            .iter()
            .map(|label| label.at.y)
            .fold(0.0_f64, f64::max);
        assert!(
            drawing.high - max_label_y >= 3.0,
            "{language}: bottom clearance too tight ({} vs {})",
            drawing.high,
            max_label_y
        );
    }
}
