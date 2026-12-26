use super::super::{Color, Item, Layer, Look, Mark};
use super::*;

#[test]
fn a_sheet_reopens_as_it_was_kept() {
    let mut sheet = Sheet {
        units: "millimeters".to_owned(),
        layout: "Model".to_owned(),
        views: vec!["Model".to_owned()],
        extents: [0.0, 0.0, 100.0, 50.0],
        layers: vec![Layer {
            name: "0".to_owned(),
            color: Color::Index(7),
            linetype: "Continuous".to_owned(),
            lineweight: None,
            off: false,
            locked: false,
        }],
        ..Sheet::default()
    };
    let id = sheet.take_id();
    sheet.items.push(Item {
        id,
        look: Look {
            handle: "2F".to_owned(),
            layer: 0,
            color: Some(Color::Rgb([255, 0, 0])),
            linetype: None,
            lineweight: Some(50),
            stretch: Some(0.5),
        },
        mark: Mark::Line([0.0, 0.0, 100.0, 50.0]),
    });
    let kept = to_snapshot(&sheet, fastest).unwrap();
    assert_eq!(open_snapshot(&kept).unwrap(), sheet);
    let mut broken = kept.clone();
    broken[4] = 9;
    assert!(matches!(
        open_snapshot(&broken),
        Err(SnapshotError::Version(9))
    ));
    assert!(matches!(
        open_snapshot(b"nope"),
        Err(SnapshotError::NotSnapshot)
    ));
    let cut = &kept[..kept.len() / 2];
    assert!(open_snapshot(cut).is_err());
    let mut short = kept.clone();
    short[5..13].copy_from_slice(&1_u64.to_le_bytes());
    assert!(matches!(
        open_snapshot(&short),
        Err(SnapshotError::Damaged(_))
    ));
    let mut huge = b"ARSH\x06".to_vec();
    huge.extend_from_slice(&(MOST_BYTES - 1).to_le_bytes());
    huge.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x00]);
    assert!(open_snapshot(&huge).is_err());
    let mut tail = kept.clone();
    tail.extend_from_slice(b"junk");
    assert!(matches!(
        open_snapshot(&tail),
        Err(SnapshotError::Damaged(_))
    ));
}
