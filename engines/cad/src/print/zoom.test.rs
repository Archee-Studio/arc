use super::grid::f64_from_usize;
use super::paint::{SHEET_H, SHEET_W};
use super::{MAX_IOU, MAX_ZONES, iou, pick_plot_zones, pick_zones, zoom_plot_png, zoom_png};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Hatch, Item, Sheet, Sign, TITLE, Words};
use crate::print::font::Font;
use crate::print::page::Plot;

fn circle(center: P2, radius: f64, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Arc {
            center,
            radius,
            from: 0.0,
            sweep: std::f64::consts::TAU,
        },
    })
}

fn line(a: P2, b: P2, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(a, b),
    })
}

fn cluster(origin: P2, count: usize) -> Vec<Item> {
    let mut items = Vec::new();
    for i in 0..count {
        let off = f64_from_usize(i) * 1.5;
        items.push(circle(
            P2::new(origin.x + off, origin.y + off),
            4.0,
            Ink::Outline,
        ));
        items.push(line(
            P2::new(origin.x - 6.0, origin.y + off),
            P2::new(origin.x + 6.0, origin.y + off),
            Ink::Thin,
        ));
    }
    items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(origin.x - 8.0, origin.y - 8.0), 0.0),
            (P2::new(origin.x + 12.0, origin.y - 8.0), 0.0),
            (P2::new(origin.x + 12.0, origin.y + 12.0), 0.0),
            (P2::new(origin.x - 8.0, origin.y + 12.0), 0.0),
        ]],
        turn: 0.785,
        gap: 2.0,
        cross: true,
        phase: 0.0,
        origin,
    }));
    items
}

#[test]
fn picks_dense_clusters_spread_across_views_and_ignores_frame() {
    let mut sheet = Sheet::blank(0.5);
    sheet.width = 841.0;
    sheet.height = 594.0;
    sheet.frame.extend(cluster(P2::new(760.0, 40.0), 20));
    sheet.items.push(Item::Sign(Box::new(Sign {
        name: TITLE,
        at: P2::new(760.0, 40.0),
        turn: 0.0,
        parts: cluster(P2::new(0.0, 0.0), 15),
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    })));
    let spots = [
        (120.0, 420.0, "FRONT"),
        (520.0, 420.0, "A-A"),
        (120.0, 180.0, "TOP"),
        (520.0, 180.0, "ISO"),
    ];
    for (x, y, name) in spots {
        sheet.items.extend(cluster(P2::new(x, y), 6));
        sheet.items.push(Item::Words(Words {
            at: P2::new(x, y + 32.0),
            text: name.to_owned(),
            height: 5.0,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        }));
    }
    let zones = pick_zones(&sheet);
    assert!(
        zones.len() >= 4 && zones.len() <= MAX_ZONES,
        "{}",
        zones.len()
    );
    for z in &zones {
        assert!(z.low.x < 700.0, "frame leaked into zone: {z:?}");
    }
    for (i, a) in zones.iter().enumerate() {
        for b in zones.iter().skip(i + 1) {
            assert!(iou(a.low, a.high, b.low, b.high) < MAX_IOU);
        }
    }
    let joined = zones
        .iter()
        .map(|z| z.label.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(joined.contains("FRONT"), "{joined}");
    assert!(joined.contains("A-A"), "{joined}");
}

#[test]
fn renders_valid_1800x1200_zoom_png_quickly() {
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 594.0;
    sheet.height = 420.0;
    for (x, y) in [
        (100.0, 300.0),
        (280.0, 300.0),
        (460.0, 300.0),
        (180.0, 120.0),
    ] {
        sheet.items.extend(cluster(P2::new(x, y), 6));
    }
    let _ = Font::shared().unwrap();
    #[cfg(all(debug_assertions, any(target_os = "linux", target_os = "macos")))]
    let elapsed = {
        use rustix::time::{ClockId, clock_gettime};
        let start = clock_gettime(ClockId::ThreadCPUTime);
        move || {
            std::time::Duration::try_from(clock_gettime(ClockId::ThreadCPUTime) - start).unwrap()
        }
    };
    #[cfg(not(all(debug_assertions, any(target_os = "linux", target_os = "macos"))))]
    let elapsed = {
        let start = std::time::Instant::now();
        move || start.elapsed()
    };
    let bytes = zoom_png(&sheet).unwrap();
    let elapsed = elapsed();
    assert!(bytes.starts_with(b"\x89PNG"));
    let limit = if cfg!(debug_assertions) {
        20_000
    } else {
        2_000
    };
    assert!(elapsed.as_millis() < limit, "zoom render took {elapsed:?}");
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = decoder.read_info().unwrap();
    assert_eq!(reader.info().width, SHEET_W);
    assert_eq!(reader.info().height, SHEET_H);
}

#[test]
fn empty_and_trivial_sheets_return_cleanly() {
    let empty = Sheet::blank(1.0);
    assert!(pick_zones(&empty).is_empty());
    let bytes = zoom_png(&empty).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));

    let mut tiny = Sheet::blank(1.0);
    tiny.items
        .push(line(P2::new(10.0, 10.0), P2::new(12.0, 10.0), Ink::Outline));
    assert!(pick_zones(&tiny).is_empty());
    let bytes = zoom_png(&tiny).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));

    let plot = Plot::default();
    assert!(pick_plot_zones(&plot).is_empty());
    assert!(zoom_plot_png(&plot, &[]).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn font_knows_label_characters() {
    let font = Font::shared().unwrap();
    for ch in "Z123456 [FRONT-A] 120,85 60x60mm".chars() {
        assert!(font.knows(ch), "missing glyph for {ch:?}");
    }
}

#[test]
fn vietnamese_24_char_title_with_multibyte_utf8_is_kept_for_zoom() {
    let title = "Mặt cắt dọc hộp giảm tốc";
    assert_eq!(title.chars().count(), 24);
    assert!(title.len() > 24);
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 420.0;
    sheet.height = 297.0;
    sheet.items.extend(cluster(P2::new(120.0, 150.0), 6));
    sheet.items.push(Item::Words(Words {
        at: P2::new(120.0, 182.0),
        text: title.to_owned(),
        height: 5.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    }));
    let zones = pick_zones(&sheet);
    assert!(!zones.is_empty());
    assert!(
        zones.iter().any(|z| z.label.contains(title)),
        "expected {title:?} in {zones:?}"
    );
}
