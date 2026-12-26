use arc_cad::{Ink, Item, P2, Path2, compose};

use crate::load;

fn frame_bounds(frame: &[Item]) -> (f64, f64, f64, f64) {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for item in frame {
        if let Item::Stroke(stroke) = item
            && stroke.ink == Ink::Frame
            && let Path2::Line(a, b) = stroke.path
        {
            xs.extend([a.x, b.x]);
            ys.extend([a.y, b.y]);
        }
    }
    (
        xs.iter().copied().fold(f64::MAX, f64::min),
        xs.iter().copied().fold(f64::MIN, f64::max),
        ys.iter().copied().fold(f64::MAX, f64::min),
        ys.iter().copied().fold(f64::MIN, f64::max),
    )
}

#[test]
fn frame_border_and_title_respect_standard_margins() {
    for (std_name, left, top, right, bottom) in [
        ("ISO", 10.0, 10.0, 10.0, 10.0),
        ("DIN", 20.0, 10.0, 10.0, 10.0),
        ("TCVN", 20.0, 5.0, 5.0, 5.0),
        ("GOST", 20.0, 5.0, 5.0, 5.0),
    ] {
        let src = format!(
            "part plate {{\n  body = block {{ length = 80 mm, width = 50 mm, height = 10 mm }}\n  cad = {{ standard = \"{std_name}\", sheet = \"A4\", views = [\"front\", \"top\"], title = {{ number = \"A-001\" }} }}\n}}\n"
        );
        let (built, made) = load(&src);
        let (sheet, _) = compose(&built, &made, &|| Vec::new());
        let (lo_x, hi_x, lo_y, hi_y) = frame_bounds(&sheet.frame);
        assert!((lo_x - left).abs() < 1e-6, "{std_name} lo_x={lo_x}");
        assert!(
            (hi_x - (sheet.width - right)).abs() < 1e-6,
            "{std_name} hi_x={hi_x}"
        );
        assert!((lo_y - bottom).abs() < 1e-6, "{std_name} lo_y={lo_y}");
        assert!(
            (hi_y - (sheet.height - top)).abs() < 1e-6,
            "{std_name} hi_y={hi_y}"
        );
        for item in &sheet.frame {
            if let Item::Words(words) = item {
                let p: P2 = words.at;
                assert!(
                    p.x >= left - 1e-3 && p.x <= sheet.width - right + 1e-3,
                    "{std_name}: title word {:?} out of horizontal border",
                    words.text
                );
                assert!(
                    p.y >= bottom - 1e-3 && p.y <= sheet.height - top + 1e-3,
                    "{std_name}: title word {:?} out of vertical border",
                    words.text
                );
            }
        }
    }
}
