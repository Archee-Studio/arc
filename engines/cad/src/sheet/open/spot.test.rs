use arc_design::{Library, design};
use arc_solid::{Box3, V3};

use super::super::{Piece, mask::signed_area};
use super::{Half, Spot, broken, half_corners, matches_prefix, wave};
use crate::camera::Camera;
use crate::flat::{Box2, P2};

fn parse_broken(open_expr: &str) -> (Vec<Spot>, Vec<String>) {
    let text = format!(
        "arc 0.1.0\n\npart asm {{\n  cad = {{ open = {open_expr} }}\n  rim = block {{ length = 30 mm, width = 80 mm, height = 80 mm }}\n}}\n"
    );
    let library = Library::load("test", &|_| Some(text.clone()))
        .unwrap_or_else(|_| panic!("test design loads"));
    let root = design(&library, None)
        .unwrap_or_else(|_| panic!("test design evaluates"))
        .0
        .root;
    broken(&root)
}

#[test]
fn matches_prefix_handles_copies_and_nested_paths() {
    assert!(matches_prefix("asm.mid.wheel.rim", "asm.mid.wheel"));
    assert!(matches_prefix("asm.sub#1.bolt#2", "asm.sub.bolt"));
    assert!(!matches_prefix("asm.mid.wheel_2", "asm.mid.wheel"));
    assert!(!matches_prefix("asm.mid.wheel", ""));
}

#[test]
fn half_corners_split_target_bounds_on_centerline_with_outer_pad() {
    let bounds = Box2 {
        low: P2::new(-15.0, -40.0),
        high: P2::new(15.0, 40.0),
    };
    assert_eq!(
        half_corners(bounds, Half::Right, 0.5, 2.0),
        vec![
            P2::new(0.0, -42.0),
            P2::new(17.0, -42.0),
            P2::new(17.0, 42.0),
            P2::new(0.0, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Left, 0.5, 2.0),
        vec![
            P2::new(-17.0, -42.0),
            P2::new(0.0, -42.0),
            P2::new(0.0, 42.0),
            P2::new(-17.0, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Top, 0.5, 2.0),
        vec![
            P2::new(-17.0, 0.0),
            P2::new(17.0, 0.0),
            P2::new(17.0, 42.0),
            P2::new(-17.0, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Bottom, 0.5, 2.0),
        vec![
            P2::new(-17.0, -42.0),
            P2::new(17.0, -42.0),
            P2::new(17.0, 0.0),
            P2::new(-17.0, 0.0),
        ]
    );
}

#[test]
fn half_corners_and_spot_honor_custom_span_fraction() {
    let bounds = Box2 {
        low: P2::new(-15.0, -40.0),
        high: P2::new(15.0, 40.0),
    };
    assert_eq!(
        half_corners(bounds, Half::Right, 0.15, 2.0),
        vec![
            P2::new(10.5, -42.0),
            P2::new(17.0, -42.0),
            P2::new(17.0, 42.0),
            P2::new(10.5, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Left, 0.15, 2.0),
        vec![
            P2::new(-17.0, -42.0),
            P2::new(-10.5, -42.0),
            P2::new(-10.5, 42.0),
            P2::new(-17.0, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Top, 0.15, 2.0),
        vec![
            P2::new(-17.0, 28.0),
            P2::new(17.0, 28.0),
            P2::new(17.0, 42.0),
            P2::new(-17.0, 42.0),
        ]
    );
    assert_eq!(
        half_corners(bounds, Half::Bottom, 0.15, 2.0),
        vec![
            P2::new(-17.0, -42.0),
            P2::new(17.0, -42.0),
            P2::new(17.0, -28.0),
            P2::new(-17.0, -28.0),
        ]
    );

    let camera = Camera::named("front").unwrap();
    let (default_spots, default_err) = parse_broken("{ of = \"rim\", half = \"right\" }");
    assert!(default_err.is_empty(), "{default_err:?}");
    let (narrow_spots, narrow_err) =
        parse_broken("{ of = \"rim\", half = \"right\", span = 0.15 }");
    assert!(narrow_err.is_empty(), "{narrow_err:?}");
    let default_piece = default_spots[0].piece(&camera, 0.0);
    let narrow_piece = narrow_spots[0].piece(&camera, 0.0);
    let mid_right = P2::new(20.0, 40.0);
    let outer_right = P2::new(28.0, 40.0);
    assert!(default_piece.holds(mid_right));
    assert!(!narrow_piece.holds(mid_right));
    assert!(narrow_piece.holds(outer_right));
}

#[test]
fn broken_rejects_invalid_span_or_span_without_half() {
    for expr in [
        "{ of = \"rim\", half = \"right\", span = 0 }",
        "{ of = \"rim\", half = \"right\", span = -0.1 }",
        "{ of = \"rim\", half = \"right\", span = 1 }",
        "{ of = \"rim\", half = \"right\", span = 1.25 }",
        "{ of = \"rim\", half = \"right\", span = 10 mm }",
        "{ of = \"rim\", span = 0.2 }",
    ] {
        let (spots, wrong) = parse_broken(expr);
        assert!(spots.is_empty(), "{expr} unexpectedly produced spots");
        assert_eq!(wrong.len(), 1, "{expr} expected 1 error, got {wrong:?}");
        assert!(
            wrong[0].contains("span"),
            "{expr} error should mention span: {}",
            wrong[0]
        );
    }
}

#[test]
fn half_spot_tracks_doubled_diameter_and_custom_pad() {
    let camera = Camera::named("front").unwrap();
    let make = |r: f64, pad: Option<f64>| Spot {
        around: Box3 {
            low: V3::new(-15.0, -r, -r),
            high: V3::new(15.0, r, r),
        },
        path: "asm.wheel".to_owned(),
        view: Some("section".to_owned()),
        margin: None,
        named: false,
        mode: super::Mode::Exterior,
        half: Some(Half::Right),
        span: None,
        pad,
        at: None,
        r: None,
        outline: Vec::new(),
        exclude: Vec::new(),
        slice: Vec::new(),
        ring: Vec::new(),
        veil: Vec::new(),
    };
    let small = make(40.0, None);
    assert!(small.polygon());
    let small_piece = small.piece(&camera, 0.0);
    assert!(small_piece.holds(P2::new(10.0, 39.0)));
    assert!(!small_piece.holds(P2::new(-1.0, 10.0)));
    assert!(!small_piece.holds(P2::new(10.0, 45.0)));
    let large_piece = make(80.0, Some(3.0)).piece(&camera, 0.0);
    assert!(large_piece.holds(P2::new(10.0, 79.0)));
    assert!(large_piece.holds(P2::new(17.5, 82.0)));
    assert!(!large_piece.holds(P2::new(-1.0, 20.0)));
    assert!(!large_piece.holds(P2::new(10.0, 84.0)));
}

#[test]
fn a_wavy_section_keeps_the_whole_face_and_its_round_edges() {
    let camera = Camera::named("front").unwrap();
    let ring = wave(P2::default(), 60.0, 40.0);
    let whole = signed_area(&ring).abs();
    let piece = Piece::with_exclude(None, ring, 0.0, camera, Vec::new());
    let wall = |side: f64| {
        vec![
            (P2::new(-side, -side), 0.0),
            (P2::new(side, -side), 0.0),
            (P2::new(side, side), 0.0),
            (P2::new(-side, side), 0.0),
        ]
    };
    let made = piece.faces(&[wall(100.0)]);
    let points: Vec<P2> = made.iter().flatten().map(|(p, _)| *p).collect();
    assert_eq!(made.len(), 1);
    assert!((signed_area(&points).abs() - whole).abs() < 0.01 * whole);

    let disc = vec![(P2::new(20.0, 0.0), 1.0), (P2::new(-20.0, 0.0), 1.0)];
    let kept = piece.faces(&[disc]);
    assert!(kept.iter().flatten().any(|(_, bulge)| bulge.abs() > 0.1));
}

#[test]
fn broken_merges_descendant_open_dedups_and_lets_root_override() {
    let src = r#"
arc 0.1.0

part sub {
  cad = {
    open = [
      { of = "cavity", view = "front", half = "bottom", span = 0.45 },
      { of = "cavity", view = "front", half = "bottom", span = 0.45 },
      { of = "boss", view = "front", exclude = ["cavity"] },
    ]
  }
  cavity = block { length = 60 mm, width = 40 mm, height = 40 mm }
  boss = block { length = 20 mm, width = 20 mm, height = 20 mm }
  join boss on cavity
}

part asm {
  cad = {
    open = [
      { of = "top_cap", view = "front" },
      { of = "sub.boss", view = "front", r = 30 mm },
      { of = "sub.cavity", view = "left" },
    ]
  }
  sub = sub {}
  top_cap = block { length = 30 mm, width = 30 mm, height = 10 mm }
  join top_cap on sub
}
"#;
    let library = Library::load("test", &|_| Some(src.to_owned())).unwrap();
    let root = design(&library, None).unwrap().0.root;
    let (spots, wrong) = broken(&root);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(spots.len(), 4, "{spots:?}");
    assert!(
        spots
            .iter()
            .any(|s| s.path == "asm.top_cap" && s.view.as_deref() == Some("front"))
    );
    assert!(
        spots
            .iter()
            .any(|s| s.path == "asm.sub.cavity" && s.view.as_deref() == Some("front"))
    );
    assert!(
        spots
            .iter()
            .any(|s| s.path == "asm.sub.cavity" && s.view.as_deref() == Some("left"))
    );
    let boss: Vec<&Spot> = spots.iter().filter(|s| s.path == "asm.sub.boss").collect();
    assert_eq!(boss.len(), 1);
    assert_eq!(boss[0].r, Some(30.0));
    assert!(boss[0].exclude.is_empty());

    let opt_out = r#"
arc 0.1.0

part sub {
  cad = { open = [{ of = "cavity", view = "front" }] }
  cavity = block { length = 60 mm, width = 40 mm, height = 40 mm }
}

part asm {
  cad = { open = false }
  sub = sub {}
}
"#;
    let library = Library::load("test", &|_| Some(opt_out.to_owned())).unwrap();
    let root = design(&library, None).unwrap().0.root;
    let (spots, wrong) = broken(&root);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(spots.is_empty());
}
