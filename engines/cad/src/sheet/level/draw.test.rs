use arc_solid::{Box3, V3};

use super::{LevelInk, draw_bath_with_callouts};
use crate::flat::{P2, Path2};
use crate::paper::Item;
use crate::sheet::level::{DrawMode, Medium, MediumKind};

fn bath_medium(words: Vec<(f64, String, bool)>) -> Medium {
    Medium {
        of: "base.room".to_owned(),
        room: Box3 {
            low: V3::new(0.0, -40.0, 0.0),
            high: V3::new(160.0, 40.0, 120.0),
        },
        kind: MediumKind::Oil,
        mode: DrawMode::Bath,
        up: V3::Z,
        high: 80.0,
        words,
        views: None,
    }
}

#[test]
fn bath_emits_clipped_lines_and_localized_max_min_callouts() {
    let cavity = (20.0, 140.0, 0.0, 90.0);
    let inside = |p: P2| p.x >= cavity.0 && p.x <= cavity.1 && p.y >= cavity.2 && p.y <= cavity.3;

    for (style, want_hi, want_lo) in [
        (LevelInk::Hidden, "Mức dầu cao nhất", "Mức dầu thấp nhất"),
        (LevelInk::Thin, "Max oil level", "Min oil level"),
    ] {
        let medium = bath_medium(vec![]);
        let mut items = Vec::new();
        draw_bath_with_callouts(&medium, (0.0, 160.0), 1.0, style, &inside, &mut items);

        let strokes: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                Item::Stroke(s) => Some(s),
                _ => None,
            })
            .collect();
        assert!(
            !strokes.is_empty(),
            "{style:?}: expected clipped bath strokes"
        );
        for stroke in &strokes {
            let Path2::Line(a, b) = stroke.path else {
                panic!("expected line ripple");
            };
            let lo_x = a.x.min(b.x);
            let hi_x = a.x.max(b.x);
            assert!(
                lo_x >= cavity.0 - 0.05 && hi_x <= cavity.1 + 0.05,
                "ripple protruded past cavity x: [{lo_x}, {hi_x}] vs [{}, {}]",
                cavity.0,
                cavity.1
            );
            assert!(
                a.y >= cavity.2 - 0.05 && a.y <= cavity.3 + 0.05,
                "ripple protruded past cavity y: {}",
                a.y
            );
        }

        let words: Vec<&str> = items
            .iter()
            .filter_map(|item| match item {
                Item::Words(w) => Some(w.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            words
                .iter()
                .any(|t| t.contains(want_hi) && t.contains("80")),
            "{style:?}: missing max callout `{want_hi}` in {words:?}"
        );
        assert!(
            words.iter().any(|t| t.contains(want_lo)),
            "{style:?}: missing min callout `{want_lo}` in {words:?}"
        );
    }
}

#[test]
fn bath_respects_existing_custom_label_without_duplicating() {
    let inside = |p: P2| p.x >= 20.0 && p.x <= 140.0 && p.y >= 0.0 && p.y <= 90.0;
    let medium = bath_medium(vec![
        (80.0, "Custom high".to_owned(), true),
        (55.0, "Custom low".to_owned(), false),
    ]);
    let mut items = vec![Item::Words(crate::paper::Words {
        at: P2::new(80.0, 95.0),
        text: "Custom high".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: crate::paper::Anchor::Middle,
        ink: crate::flat::Ink::Text,
    })];
    draw_bath_with_callouts(
        &medium,
        (0.0, 160.0),
        1.0,
        LevelInk::Thin,
        &inside,
        &mut items,
    );
    let count = items
        .iter()
        .filter(|item| matches!(item, Item::Words(_)))
        .count();
    assert_eq!(
        count, 1,
        "must not emit duplicate callouts when custom label exists"
    );
}

#[test]
fn bath_fill_keeps_4_to_6mm_paper_pitch_across_packed_scales() {
    let medium = bath_medium(vec![]);
    let inside = |p: P2| p.x >= 0.0 && p.x <= 160.0 && p.y >= 0.0 && p.y <= 120.0;
    for scale in [0.2, 0.25, 0.4, 0.5, 1.0] {
        let mut strokes = Vec::new();
        super::emit(
            &medium,
            0.0,
            160.0,
            scale,
            LevelInk::Hidden,
            &inside,
            &mut strokes,
        );
        let mut ys: Vec<f64> = strokes
            .iter()
            .filter_map(|s| match s.path {
                Path2::Line(a, b) if (a.y - b.y).abs() < 1e-6 => Some(a.y),
                _ => None,
            })
            .collect();
        ys.sort_by(|a, b| b.total_cmp(a));
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        assert!(ys.len() >= 2, "scale={scale}: expected >= 2 bath rows");
        for pair in ys.windows(2).skip(1) {
            let paper_pitch = (pair[0] - pair[1]) * scale;
            assert!(
                (4.0 - 1e-3..=6.0 + 1e-3).contains(&paper_pitch),
                "scale={scale}: paper pitch {paper_pitch:.3} mm outside [4, 6] mm"
            );
        }
    }
    let camera = crate::camera::Camera::named("front").unwrap();
    let plane = crate::sight::Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let set = super::super::FillSet::new(
        vec![medium],
        &[],
        LevelInk::Hidden,
        vec![super::super::FillJob {
            view: "section".to_owned(),
            camera,
            plane: Some(plane),
            pieces: Vec::new(),
        }],
    );
    let at_one = set.strokes("section", 1.0);
    let at_quarter = set.strokes("section", 0.25);
    assert!(
        at_quarter.len() < at_one.len(),
        "expected sparse quarter-scale bath ({}) < full-scale bath ({})",
        at_quarter.len(),
        at_one.len()
    );
}
