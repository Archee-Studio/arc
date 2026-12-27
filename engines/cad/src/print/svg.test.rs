use super::svg_plot;
use crate::flat::{Ink, P2};
use crate::paper::{Anchor, Words};
use crate::print::page::{Mark, Plot};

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

#[test]
fn dim_text_emits_white_mask_rect_before_glyphs_and_frame_text_does_not() {
    let horiz = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(
            words("\u{2300}100 k6", P2::new(40.0, 40.0), 0.0),
            true,
        )],
        ..Plot::default()
    };
    let svg = svg_plot(&horiz).unwrap();
    let mask = "<path d=\"M";
    let white_pos = svg.find("fill=\"#fff\" stroke=\"none\"/>").unwrap();
    let start = svg[..white_pos].rfind(mask).unwrap();
    let next_path = svg[white_pos..].find("<path d=\"").unwrap();
    assert!(start < white_pos && next_path > 0, "{svg}");
    assert!(svg[start..white_pos].contains('Z'), "{svg}");

    let rot = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(
            words("120", P2::new(40.0, 40.0), std::f64::consts::FRAC_PI_2),
            true,
        )],
        ..Plot::default()
    };
    let rot_svg = svg_plot(&rot).unwrap();
    let rwhite = rot_svg.find("fill=\"#fff\" stroke=\"none\"/>").unwrap();
    let rstart = rot_svg[..rwhite].rfind(mask).unwrap();
    assert!(rstart < rwhite, "{rot_svg}");

    let plain = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(words("TITLE", P2::new(40.0, 40.0), 0.0), false)],
        ..Plot::default()
    };
    let plain_svg = svg_plot(&plain).unwrap();
    assert!(
        !plain_svg.contains("fill=\"#fff\" stroke=\"none\"/>"),
        "{plain_svg}"
    );
    assert!(plain_svg.contains("<path d=\"M"), "{plain_svg}");
}

#[test]
fn svg_plot_emits_metadata_layers_dash_miter_and_precise_rgb() {
    use super::svg_plot_colored;
    use crate::print::page::Step;
    let plot = Plot {
        width: 100.0,
        height: 60.0,
        title: None,
        source: Some("bracket \"A\" & B".to_owned()),
        about: vec!["ISO 128".to_owned()],
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(5.0, 5.0)),
                    Step::Line(P2::new(45.0, 5.0)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(5.0, 15.0)),
                    Step::Line(P2::new(45.0, 15.0)),
                ],
                width: 0.25,
                dash: vec![3.0, 1.0],
            },
            Mark::Shade {
                steps: vec![
                    Step::Move(P2::new(10.0, 20.0)),
                    Step::Line(P2::new(30.0, 20.0)),
                    Step::Line(P2::new(20.0, 40.0)),
                    Step::Close,
                ],
                gray: 0.5,
            },
        ],
        smooth: false,
    };
    let out = svg_plot_colored(&plot, &[[0.5025, 0.255, 0.1275]]).unwrap();
    assert!(out.contains("role=\"img\""), "{out}");
    assert!(
        out.contains("<title>bracket &quot;A&quot; &amp; B</title>"),
        "{out}"
    );
    assert!(
        out.contains("<desc>100.00 x 60.00 mm | ISO 128</desc>"),
        "{out}"
    );
    assert!(out.contains("<g data-layer=\"geometry\">"), "{out}");
    assert!(out.contains("<g data-layer=\"dashed\">"), "{out}");
    assert!(out.contains("<g data-layer=\"shading\">"), "{out}");
    assert!(out.contains("stroke-miterlimit=\"4\""), "{out}");
    assert!(out.contains("fill=\"rgb(50.25%,25.50%,12.75%)\""), "{out}");
}
