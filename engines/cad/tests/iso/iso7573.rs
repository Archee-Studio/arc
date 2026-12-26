use arc_cad::{Anchor, Ink, Item, Lead, P2, Sheet, Sign, Tag, Words, bom_audit, compose, tally};

use crate::load;

fn assembly_sheet(standard: &str) -> Sheet {
    let src = format!(
        "part plate {{\n  name = \"Plate\"\n  body = cylinder {{ d = 50 mm, length = 16 mm }}\n}}\n\npart dowel {{\n  name = \"Dowel\"\n  body = cylinder {{ d = 20 mm, length = 30 mm }}\n}}\n\npart pair {{\n  base = plate {{}}\n  pin = dowel {{}}\n  join pin on base.end\n  cad = {{ standard = \"{standard}\", views = [\"front\", \"left\"] }}\n}}\n"
    );
    let (built, made) = load(&src);
    compose(&built, &made, &|| Vec::new()).0
}

fn orphan_balloon(number: &str) -> Item {
    Item::Sign(Box::new(Sign {
        name: "ARC_PART",
        at: P2::new(60.0, 60.0),
        turn: 0.0,
        parts: Vec::new(),
        tags: vec![Tag {
            name: "NUMBER",
            words: Words {
                at: P2::new(0.0, 0.0),
                text: number.to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        }],
        leads: vec![Lead {
            points: vec![P2::new(40.0, 40.0), P2::new(60.0, 60.0)],
            dot: true,
            arrow: 3.0,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

#[test]
fn valid_assembly_sheets_satisfy_bom_balloon_bijection() {
    for standard in ["ISO", "TCVN", "ASME"] {
        let sheet = assembly_sheet(standard);
        let audit = bom_audit(&sheet);
        assert_eq!(audit.bom_items, vec![1, 2], "{standard}: {audit:?}");
        assert_eq!(audit.balloon_items, vec![1, 2], "{standard}: {audit:?}");
        assert!(audit.is_bijection(), "{standard}: {audit:?}");
        assert_eq!(tally(&sheet).bom_mismatch, 0, "{standard}");
    }
}

#[test]
fn missing_balloon_and_orphan_balloon_are_reported() {
    let mut dropped = assembly_sheet("ISO");
    let idx = dropped
        .items
        .iter()
        .position(|item| matches!(item, Item::Sign(sign) if sign.name == "ARC_PART"))
        .unwrap();
    dropped.items.remove(idx);
    let audit = bom_audit(&dropped);
    assert!(!audit.is_bijection(), "{audit:?}");
    assert_eq!(audit.uncalled_bom.len(), 1, "{audit:?}");
    assert!(audit.orphan_balloons.is_empty(), "{audit:?}");
    assert_eq!(tally(&dropped).bom_mismatch, 1);

    let mut orphan = assembly_sheet("ISO");
    orphan.items.push(orphan_balloon("99"));
    let audit = bom_audit(&orphan);
    assert!(!audit.is_bijection(), "{audit:?}");
    assert!(audit.uncalled_bom.is_empty(), "{audit:?}");
    assert_eq!(audit.orphan_balloons, vec![99], "{audit:?}");
    assert_eq!(tally(&orphan).bom_mismatch, 1);

    dropped.items.push(orphan_balloon("99"));
    let both = bom_audit(&dropped);
    assert!(!both.is_bijection(), "{both:?}");
    assert_eq!(both.uncalled_bom.len(), 1, "{both:?}");
    assert_eq!(both.orphan_balloons, vec![99], "{both:?}");
    assert_eq!(tally(&dropped).bom_mismatch, 2);
}

#[test]
fn single_part_sheet_without_bom_or_balloons_is_clean() {
    let src = "part single {\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n  cad = { standard = \"ISO\", views = [\"front\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let audit = bom_audit(&sheet);
    assert!(audit.bom_items.is_empty());
    assert!(audit.balloon_items.is_empty());
    assert!(audit.is_bijection());
    assert_eq!(tally(&sheet).bom_mismatch, 0);
}
