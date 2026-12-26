#![cfg(test)]

use arc_cad::{Anchor, Ink, Item, P2, Path2, Sheet, Stroke, Words, clashes};

fn lcg(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    let top = u32::try_from(*seed >> 33).unwrap_or(0);
    f64::from(top) / f64::from(u32::MAX)
}

fn line(a: P2, b: P2, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(a, b),
    })
}

fn label(x: f64, y: f64, text: String) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text,
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    })
}

fn build_sheet(count: usize) -> Sheet {
    let mut seed = 0x5CA1_E500_u64 ^ u64::try_from(count).unwrap_or(0);
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 1189.0;
    sheet.height = 841.0;
    sheet.frame = vec![
        line(P2::new(0.0, 0.0), P2::new(1189.0, 0.0), Ink::Frame),
        line(P2::new(1189.0, 0.0), P2::new(1189.0, 841.0), Ink::Frame),
        line(P2::new(1189.0, 841.0), P2::new(0.0, 841.0), Ink::Frame),
        line(P2::new(0.0, 841.0), P2::new(0.0, 0.0), Ink::Frame),
    ];
    let half = count / 2;
    for i in 0..count {
        let (x, y) = if i < half {
            let fi = f64::from(u32::try_from(i).unwrap_or(0));
            let fh = f64::from(u32::try_from(half.max(1)).unwrap_or(1));
            (90.0 + lcg(&mut seed) * 18.0, 30.0 + fi / fh * 760.0)
        } else {
            let idx = i - half;
            let cols = 8_usize;
            let col = f64::from(u32::try_from(idx % cols).unwrap_or(0));
            let row = f64::from(u32::try_from(idx / cols).unwrap_or(0));
            (220.0 + col * 110.0, 60.0 + row * 90.0)
        };
        sheet.items.push(label(x, y, format!("P{i}")));
        sheet.items.push(line(
            P2::new(x - 10.0, y - 6.0),
            P2::new(x + 10.0, y - 6.0),
            Ink::Dim,
        ));
    }
    sheet
}

#[test]
fn deterministic_sheet_with_borders_column_and_grid_clashes_consistently() {
    let sheet = build_sheet(64);
    let first = clashes(&sheet);
    let second = clashes(&sheet);
    assert_eq!(first, second);
    let mut border_hit = build_sheet(64);
    border_hit.items.push(label(200.0, -1.5, "EDGE".to_owned()));
    let hits = clashes(&border_hit);
    assert!(hits.iter().any(|msg| msg.contains("\"EDGE\"")), "{hits:?}");
}

#[test]
fn separated_grid_items_with_sheet_borders_do_not_false_positive() {
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 1189.0;
    sheet.height = 841.0;
    sheet.frame = vec![
        line(P2::new(0.0, 0.0), P2::new(1189.0, 0.0), Ink::Frame),
        line(P2::new(1189.0, 0.0), P2::new(1189.0, 841.0), Ink::Frame),
        line(P2::new(1189.0, 841.0), P2::new(0.0, 841.0), Ink::Frame),
        line(P2::new(0.0, 841.0), P2::new(0.0, 0.0), Ink::Frame),
    ];
    for i in 0..64_usize {
        let col = f64::from(u32::try_from(i % 8).unwrap_or(0));
        let row = f64::from(u32::try_from(i / 8).unwrap_or(0));
        sheet.items.push(label(
            120.0 + col * 120.0,
            80.0 + row * 90.0,
            format!("G{i}"),
        ));
    }
    assert!(clashes(&sheet).is_empty());
}
