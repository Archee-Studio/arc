use super::*;

fn square(low: f64, high: f64) -> Vec<Step> {
    vec![
        Step::Move(P2::new(low, low)),
        Step::Line(P2::new(high, low)),
        Step::Line(P2::new(high, high)),
        Step::Line(P2::new(low, high)),
        Step::Close,
    ]
}

fn sheet(marks: Vec<Mark>) -> Plot {
    Plot {
        width: 100.0,
        height: 100.0,
        marks,
        ..Plot::default()
    }
}

fn at(gray: &[u8], view: View, x: f64, y: f64) -> u8 {
    let p = view.at(&P2::new(x, y));
    let column = pixels(p.x.floor()).min(view.size[0] - 1);
    let row = pixels(p.y.floor()).min(view.size[1] - 1);
    let index = usize::try_from(row * view.size[0] + column).unwrap();
    gray[index]
}

#[test]
fn an_area_is_black_and_the_paper_white() {
    let plot = sheet(vec![Mark::Area(square(10.0, 30.0))]);
    let view = View::whole(&plot);
    let gray = gray(&plot, view).unwrap();
    assert_eq!(at(&gray, view, 20.0, 20.0), 0);
    assert_eq!(at(&gray, view, 60.0, 60.0), 255);
}

#[test]
fn a_shade_keeps_its_holes() {
    let mut steps = square(10.0, 50.0);
    steps.extend(square(20.0, 40.0));
    let plot = sheet(vec![Mark::Shade { steps, gray: 0.0 }]);
    let view = View::whole(&plot);
    let gray = gray(&plot, view).unwrap();
    assert_eq!(at(&gray, view, 15.0, 15.0), 0);
    assert_eq!(at(&gray, view, 30.0, 30.0), 255);
}

#[test]
fn a_clip_hides_what_lies_outside_until_freed() {
    let plot = sheet(vec![
        Mark::Clip(square(0.0, 50.0)),
        Mark::Area(square(40.0, 60.0)),
        Mark::Free,
        Mark::Area(square(70.0, 90.0)),
    ]);
    let view = View::whole(&plot);
    let gray = gray(&plot, view).unwrap();
    assert_eq!(at(&gray, view, 45.0, 45.0), 0);
    assert_eq!(at(&gray, view, 55.0, 55.0), 255);
    assert_eq!(at(&gray, view, 80.0, 80.0), 0);
}

#[test]
fn lines_of_one_pen_print_like_lines_drawn_apart() {
    let line = |y: f64| Mark::Line {
        steps: vec![Step::Move(P2::new(10.0, y)), Step::Line(P2::new(90.0, y))],
        width: 0.5,
        dash: Vec::new(),
    };
    let plot = sheet(vec![
        line(20.0),
        line(40.0),
        Mark::Shade {
            steps: square(0.0, 100.0),
            gray: 0.9,
        },
        line(60.0),
    ]);
    let view = View::whole(&plot);
    let gray = gray(&plot, view).unwrap();
    assert_eq!(
        at(&gray, view, 50.0, 60.0),
        0,
        "a line after the shade lies on top"
    );
    assert!(
        at(&gray, view, 50.0, 40.0) > 200,
        "lines before the shade lie under it"
    );
    assert!(at(&gray, view, 50.0, 50.0) > 200);
}

#[test]
fn a_crop_draws_the_same_ink_as_the_whole_sheet() {
    let plot = sheet(vec![
        Mark::Area(square(10.0, 30.0)),
        Mark::Line {
            steps: vec![
                Step::Move(P2::new(0.0, 70.0)),
                Step::Line(P2::new(100.0, 70.0)),
            ],
            width: 1.0,
            dash: Vec::new(),
        },
    ]);
    let crop = Crop {
        low: P2::new(20.0, 20.0),
        high: P2::new(80.0, 80.0),
        wide: 480,
    };
    let view = View::of(&crop).unwrap();
    let gray = gray(&plot, view).unwrap();
    assert_eq!(view.size, [480, 480]);
    assert_eq!(at(&gray, view, 25.0, 25.0), 0);
    assert_eq!(at(&gray, view, 50.0, 70.0), 0);
    assert_eq!(at(&gray, view, 50.0, 50.0), 255);
    let png = png_crop(&plot, &crop).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

#[test]
fn a_tall_or_tiny_crop_shrinks_to_fit_instead_of_cutting() {
    let tall = View::of(&Crop {
        low: P2::new(0.0, 0.0),
        high: P2::new(1.0, 1000.0),
        wide: 4096,
    })
    .unwrap();
    assert_eq!(tall.size[1], 7000);
    assert!(tall.size[0] < 4096);
    let tiny = View::of(&Crop {
        low: P2::new(0.0, 0.0),
        high: P2::new(0.001, 0.001),
        wide: 4096,
    })
    .unwrap();
    assert!(tiny.scale <= CLOSEST);
}

#[test]
fn a_crop_without_size_is_refused() {
    let crop = Crop {
        low: P2::new(20.0, 20.0),
        high: P2::new(20.0, 80.0),
        wide: 100,
    };
    assert!(png_crop(&sheet(Vec::new()), &crop).is_err());
}

#[test]
fn colored_shade_renders_rgb_pixels_and_rgb_png() {
    let plot = sheet(vec![Mark::Shade {
        steps: square(10.0, 40.0),
        gray: 0.5,
    }]);
    let view = View::whole(&plot);
    let rgba = render_rgba(&plot, view, &[[0.8, 0.4, 0.2]]).unwrap();
    let p = view.at(&P2::new(25.0, 25.0));
    let col = pixels(p.x.floor()).min(view.size[0] - 1);
    let row = pixels(p.y.floor()).min(view.size[1] - 1);
    let idx = usize::try_from(row * view.size[0] + col).unwrap() * 4;
    assert!(rgba[idx] > rgba[idx + 1] && rgba[idx + 1] > rgba[idx + 2]);
    let bytes = png_plot_colored(&plot, &[[0.8, 0.4, 0.2]]).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
    assert_eq!(bytes[25], 2);
}
