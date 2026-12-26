use super::Font;
use crate::flat::{Ink, P2};
use crate::paper::{Anchor, Words};
use crate::print::page::{Mark, Plot, Step};
use crate::print::png_plot;

fn words(text: &str, at: P2, turn: f64) -> Words {
    Words {
        at,
        text: text.to_owned(),
        height: 3.5,
        turn,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    }
}

fn gray_pixels(plot: &Plot) -> (u32, u32, Vec<u8>) {
    let bytes = png_plot(plot).unwrap();
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    let mut buf = vec![0_u8; reader.output_buffer_size().unwrap()];
    let out = reader.next_frame(&mut buf).unwrap();
    buf.truncate(out.buffer_size());
    (w, h, buf)
}

#[test]
fn mask_box_rotates_with_text_and_skips_blank_strings() {
    let font = Font::shared().unwrap();
    assert!(
        font.mask_steps(&font.line(&words("   ", P2::new(10.0, 10.0), 0.0)), 3.5)
            .is_none()
    );

    let horiz = font.line(&words("\u{2300}100 k6", P2::new(20.0, 20.0), 0.0));
    let [
        Step::Move(a),
        Step::Line(b),
        Step::Line(c),
        Step::Line(d),
        Step::Close,
    ] = font.mask_steps(&horiz, 3.5).unwrap()
    else {
        panic!("expected closed quad");
    };
    assert!((a.y - b.y).abs() < 1e-9 && (c.y - d.y).abs() < 1e-9);
    assert!(b.x - a.x > c.y - b.y);

    let vert = font.line(&words(
        "\u{2300}100 k6",
        P2::new(20.0, 20.0),
        std::f64::consts::FRAC_PI_2,
    ));
    let [
        Step::Move(a),
        Step::Line(b),
        Step::Line(c),
        Step::Line(d),
        Step::Close,
    ] = font.mask_steps(&vert, 3.5).unwrap()
    else {
        panic!("expected closed quad");
    };
    assert!((a.x - b.x).abs() < 1e-9 && (c.x - d.x).abs() < 1e-9);
    assert!(b.y - a.y > a.x - d.x);
}

#[test]
fn png_masks_centerline_behind_horizontal_and_rotated_dim_text() {
    let sample = |w: u32, h: u32, px: &[u8], x_mm: f64, y_mm: f64| -> u8 {
        let scale = f64::from(w) / 40.0;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::as_conversions,
            reason = "test pixel coordinates inside 40 mm square"
        )]
        let coord = |v: f64, limit: u32| {
            ((v * scale).floor() as usize).min(usize::try_from(limit).unwrap() - 1)
        };
        let col = coord(x_mm, w);
        let row = coord(40.0 - y_mm, h);
        px[row * usize::try_from(w).unwrap() + col]
    };
    let horiz_masked = Plot {
        width: 40.0,
        height: 40.0,
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(0.0, 21.5)),
                    Step::Line(P2::new(40.0, 21.5)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Text(words("I    I", P2::new(20.0, 20.0), 0.0), true),
        ],
        ..Plot::default()
    };
    let (w, h, px) = gray_pixels(&horiz_masked);
    assert_eq!(sample(w, h, &px, 20.0, 21.5), 255);
    assert_eq!(sample(w, h, &px, 5.0, 21.5), 0);

    let rot_masked = Plot {
        width: 40.0,
        height: 40.0,
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(18.5, 0.0)),
                    Step::Line(P2::new(18.5, 40.0)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Text(
                words("I    I", P2::new(20.0, 20.0), std::f64::consts::FRAC_PI_2),
                true,
            ),
        ],
        ..Plot::default()
    };
    let (w, h, px) = gray_pixels(&rot_masked);
    assert_eq!(sample(w, h, &px, 18.5, 20.0), 255);
    assert_eq!(sample(w, h, &px, 18.5, 5.0), 0);

    let unmasked = Plot {
        width: 40.0,
        height: 40.0,
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(0.0, 21.5)),
                    Step::Line(P2::new(40.0, 21.5)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Text(words("I    I", P2::new(20.0, 20.0), 0.0), false),
        ],
        ..Plot::default()
    };
    let (w, h, px) = gray_pixels(&unmasked);
    assert_eq!(sample(w, h, &px, 20.0, 21.5), 0);
}
