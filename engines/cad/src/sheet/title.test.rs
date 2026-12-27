use super::draw::{ISO_H, ISO_W, TITLE, WIDTH};
use super::{Title, title};
use crate::clash::clashes;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Item, Sheet, TEXT};
use crate::standard::Look;
use crate::tongue::Tongue;
use arc_design::{Design, Library, design};

fn load(cad: &str) -> Design {
    let src =
        format!("arc 0.1.0\n\npart cover {{\n  material = \"C45\"\n  cad = {{ {cad} }}\n}}\n");
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    design(&library, None).unwrap().0
}

fn words(items: &[Item]) -> Vec<String> {
    let flat = items.iter().flat_map(|item| match item {
        Item::Sign(sign) => sign.placed(),
        other => vec![other.clone()],
    });
    flat.filter_map(|item| match item {
        Item::Words(words) => Some(words.text),
        _ => None,
    })
    .collect()
}

#[test]
fn bare_title_keeps_compact_layout() {
    let design = load("title = { name = \"Cover\", note = \"Break edges\" }");
    let mut wrong = Vec::new();
    let made = title(
        &design.root,
        (("A3", 420.0, 297.0), 1.0),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    )
    .unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
    let Title::Plain(plain) = made else {
        panic!("expected plain title");
    };
    assert_eq!(plain.size(), (WIDTH, TITLE));
    let mut items = Vec::new();
    plain.draw(P2::new(270.0, 10.0), &mut items);
    let found = words(&items);
    for wanted in [
        "Cover",
        "Break edges",
        "MATERIAL",
        "SCALE",
        "SHEET",
        "UNITS",
        "A3",
        "mm",
    ] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} in {found:?}"
        );
    }
}

#[test]
fn extended_fields_render_iso7200_grid_without_clashes() {
    let cad = "title = { project = \"PRJ-7\", number = \"DRW-104\", name = \"Drive Cover\", note = \"Deburr\", drawn = [\"A. Smith\", \"2026-12-20\"], checked = [\"B. Ray\", \"2026-12-21\"], approved = [\"C. Lee\", \"2026-12-22\"], organisation = \"Archee\", quantity = 2, mass = \"1.4 kg\", page = 1, pages = 3 }";
    let design = load(cad);
    let mut wrong = Vec::new();
    let made = title(
        &design.root,
        (("A3", 420.0, 297.0), 0.5),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    )
    .unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
    let Title::Plain(plain) = made else {
        panic!("expected plain title");
    };
    assert_eq!(plain.size(), (ISO_W, ISO_H));
    let origin = P2::new(410.0 - ISO_W, 10.0);
    let mut items = Vec::new();
    plain.draw(origin, &mut items);
    let found = words(&items);
    for wanted in [
        "PRJ-7",
        "DRW-104",
        "Drive Cover",
        "Deburr",
        "A. Smith",
        "2026-12-20",
        "B. Ray",
        "2026-12-21",
        "C. Lee",
        "2026-12-22",
        "Archee",
        "2",
        "1.4 kg",
        "1/3",
        "C45",
        "1:2",
        "mm",
        "A3",
    ] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} in {found:?}"
        );
    }
    for (a, b) in [
        (P2::new(10.0, 10.0), P2::new(410.0, 10.0)),
        (P2::new(410.0, 10.0), P2::new(410.0, 287.0)),
    ] {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Line(a, b),
        }));
    }
    let sheet = Sheet {
        name: "A3".to_owned(),
        width: 420.0,
        height: 297.0,
        scale: 0.5,
        text: TEXT,
        arrow: ARROW,
        items: Vec::new(),
        frame: items,
        told: Vec::new(),
        owed: Vec::new(),
        title: None,
        source: None,
        look: Look::usual(),
        parts: Vec::new(),
    };
    let found = clashes(&sheet);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn guided_wins_over_checked_with_warning() {
    let design = load("title = { guided = \"G. One\", checked = \"C. Two\" }");
    let mut wrong = Vec::new();
    let made = title(
        &design.root,
        (("A3", 420.0, 297.0), 1.0),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    )
    .unwrap();
    assert_eq!(wrong.len(), 1);
    assert!(
        wrong
            .first()
            .is_some_and(|s| s.contains("`guided` was written"))
    );
    let Title::Plain(plain) = made else {
        panic!("expected plain title");
    };
    let mut items = Vec::new();
    plain.draw(P2::new(230.0, 10.0), &mut items);
    let found = words(&items);
    assert!(found.iter().any(|text| text == "GUIDED"));
    assert!(found.iter().any(|text| text == "G. One"));
    assert!(!found.iter().any(|text| text == "C. Two"));
}

#[test]
fn bottom_organisation_clears_inner_border_for_one_and_two_lines() {
    let origin = P2::new(230.0, 10.0);
    let desc = 0.44;
    for (org, expect_two, override_org) in [
        ("BM Thiết kế máy TP.HCM", false, false),
        (
            "Faculty of Mechanical Engineering - Ho Chi Minh City University of Technology",
            true,
            false,
        ),
        ("BM Thiết kế máy\nĐH Bách khoa TP.HCM", true, true),
    ] {
        let cad = if override_org {
            "title = { name = \"Drive\", organisation = \"placeholder\" }".to_owned()
        } else {
            format!("title = {{ name = \"Drive\", organisation = \"{org}\" }}")
        };
        let design = load(&cad);
        let mut wrong = Vec::new();
        let made = title(
            &design.root,
            (("A3", 420.0, 297.0), 1.0),
            Tongue::plain(),
            &|_| None,
            &mut wrong,
        )
        .unwrap();
        let Title::Plain(mut plain) = made else {
            panic!("expected plain title");
        };
        if override_org {
            plain.organisation = org.to_owned();
        }
        let mut items = Vec::new();
        plain.draw(origin, &mut items);
        let Some(Item::Sign(sign)) = items.first() else {
            panic!("expected title sign");
        };
        let org_tags: Vec<_> = sign
            .tags
            .iter()
            .filter(|tag| tag.name.starts_with("ORGANISATION"))
            .collect();
        assert!(!org_tags.is_empty(), "{org}");
        if expect_two {
            assert_eq!(org_tags.len(), 2, "{org}: {org_tags:?}");
        }
        for tag in &org_tags {
            let bottom = tag.words.height.mul_add(-desc, tag.words.at.y);
            assert!(
                bottom >= 1.5,
                "{org}: {} bottom {bottom:.3} mm < 1.5 mm",
                tag.name
            );
        }
        for pair in org_tags.windows(2) {
            let [upper, lower] = pair else {
                continue;
            };
            let upper_low = upper.words.height.mul_add(-desc, upper.words.at.y);
            let lower_top = lower.words.at.y + lower.words.height;
            assert!(
                upper_low >= lower_top,
                "{org}: {upper_low:.3} < {lower_top:.3}"
            );
        }
    }
}

#[test]
fn two_line_vietnamese_title_clears_cell_borders_with_diacritics() {
    use crate::norm::{GLYPH_ASC, GLYPH_DESC};
    let text = "THIẾT KẾ HỆ THỐNG TRUYỀN\nĐỘNG XÍCH TẢI";
    let origin = P2::new(230.0, 10.0);
    let check_bounds = |tags: &[&crate::paper::Tag], low_y: f64, high_y: f64, label: &str| {
        assert_eq!(tags.len(), 2, "{label}: {tags:?}");
        for tag in tags {
            let bot = GLYPH_DESC.mul_add(-tag.words.height, tag.words.at.y);
            let top = GLYPH_ASC.mul_add(tag.words.height, tag.words.at.y);
            assert!(
                bot - low_y >= 0.4,
                "{label} {}: bot {bot:.3} vs low {low_y:.3}",
                tag.name
            );
            assert!(
                high_y - top >= 0.4,
                "{label} {}: top {top:.3} vs high {high_y:.3}",
                tag.name
            );
        }
    };
    for (cad, with_note) in [
        (
            "title = { name = \"placeholder\", project = \"placeholder\" }",
            false,
        ),
        (
            "title = { name = \"placeholder\", project = \"placeholder\", note = \"Ghi chú\" }",
            true,
        ),
    ] {
        let design = load(cad);
        let mut wrong = Vec::new();
        let Title::Plain(mut plain) = title(
            &design.root,
            (("A3", 420.0, 297.0), 1.0),
            Tongue::plain(),
            &|_| None,
            &mut wrong,
        )
        .unwrap() else {
            panic!("expected plain title");
        };
        plain.name = text.to_owned();
        plain.project = text.to_owned();
        let mut items = Vec::new();
        plain.draw(origin, &mut items);
        let Some(Item::Sign(sign)) = items.first() else {
            panic!("expected title sign");
        };
        let name_tags: Vec<_> = sign
            .tags
            .iter()
            .filter(|tag| tag.name.starts_with("NAME"))
            .collect();
        let name_low = if with_note { 16.0 } else { 10.0 };
        check_bounds(&name_tags, name_low, 30.0, "iso NAME");
        let project_tags: Vec<_> = sign
            .tags
            .iter()
            .filter(|tag| tag.name.starts_with("PROJECT"))
            .collect();
        check_bounds(&project_tags, 30.0, 40.0, "iso PROJECT");
    }
    let design = load("title = { name = \"placeholder\" }");
    let mut wrong = Vec::new();
    let Title::Plain(mut plain) = title(
        &design.root,
        (("A3", 420.0, 297.0), 1.0),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    )
    .unwrap() else {
        panic!("expected plain title");
    };
    plain.name = text.to_owned();
    let mut items = Vec::new();
    plain.draw(origin, &mut items);
    let Some(Item::Sign(sign)) = items.first() else {
        panic!("expected title sign");
    };
    let name_tags: Vec<_> = sign
        .tags
        .iter()
        .filter(|tag| tag.name.starts_with("NAME"))
        .collect();
    check_bounds(&name_tags, 9.5, 24.0, "bare NAME");
}

#[test]
fn title_units_follow_standard_and_allow_metric_override() {
    for (cad, paper, wanted) in [
        ("standard = \"ASME\"", "ANSI B", "in"),
        ("standard = \"ANSI\"", "ANSI C", "in"),
        ("standard = { of = \"ASME\", units = \"mm\" }", "A3", "mm"),
        ("standard = \"ISO\"", "A3", "mm"),
        ("standard = \"TCVN\"", "A3", "mm"),
        ("standard = \"DIN\"", "A3", "mm"),
    ] {
        let design = load(&format!("title = {{ name = \"Plate\" }}, {cad}"));
        let mut wrong = Vec::new();
        let Title::Plain(plain) = title(
            &design.root,
            ((paper, 420.0, 297.0), 1.0),
            Tongue::plain(),
            &|_| None,
            &mut wrong,
        )
        .unwrap() else {
            panic!("expected plain title");
        };
        let mut items = Vec::new();
        plain.draw(P2::new(270.0, 10.0), &mut items);
        let found = words(&items);
        assert!(
            found.iter().any(|text| text == wanted),
            "{cad}: expected {wanted} in {found:?}"
        );
        let unexpected = if wanted == "in" { "mm" } else { "in" };
        assert!(
            !found.iter().any(|text| text == unexpected),
            "{cad}: unexpected {unexpected} in {found:?}"
        );
    }
}

#[test]
fn vietnamese_dictionary_translates_every_title_block_header() {
    let bare_keys = ["MATERIAL", "SCALE", "SHEET", "MASS", "UNITS"];
    let iso_keys = [
        "DRAWN",
        "DATE",
        "PROJECT",
        "MATERIAL",
        "SCALE",
        "CHECKED",
        "GUIDED",
        "SHEET",
        "APPROVED",
        "QTY",
        "UNITS",
        "DRAWING NO.",
        "ORGANISATION",
        "FORMAT",
        "TITLE",
    ];
    let vi = load(
        "language = \"vi\", standard = \"ISO\", title = { project = \"P\", number = \"N\", name = \"T\", drawn = \"A\", checked = \"B\", approved = \"C\", organisation = \"O\", quantity = 1, mass = \"2 kg\", page = 1, pages = 1 }",
    );
    let tongue = Tongue::of(&vi.root);
    for key in bare_keys.into_iter().chain(iso_keys) {
        let translated = tongue.say(key);
        assert_ne!(
            translated.to_lowercase(),
            key.to_lowercase(),
            "missing Vietnamese translation for title header `{key}`"
        );
    }
    let mut wrong = Vec::new();
    let Title::Plain(plain) = title(
        &vi.root,
        (("A0", 1189.0, 841.0), 0.25),
        tongue,
        &|_| None,
        &mut wrong,
    )
    .unwrap() else {
        panic!("expected plain title");
    };
    assert!(wrong.is_empty(), "{wrong:?}");
    let mut items = Vec::new();
    plain.draw(P2::new(10.0, 10.0), &mut items);
    let found = words(&items);
    for leaked in [
        "PROJECT",
        "DRAWING NO.",
        "ORGANISATION",
        "FORMAT",
        "TITLE",
        "DRAWN",
        "DATE",
        "MATERIAL",
        "SCALE",
        "CHECKED",
        "APPROVED",
        "QTY",
        "SHEET",
        "MASS",
        "UNITS",
    ] {
        assert!(
            !found.iter().any(|text| text.eq_ignore_ascii_case(leaked)),
            "English leak `{leaked}` in {found:?}"
        );
    }
}

#[test]
fn unknown_title_keys_suggest_organisation_and_note() {
    let design = load("title = { name = \"Box\", school = \"Uni\", class = \"ME\" }");
    let mut wrong = Vec::new();
    let _ = title(
        &design.root,
        (("A3", 420.0, 297.0), 1.0),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    );
    assert!(
        wrong
            .iter()
            .any(|msg| msg.contains("`school`") && msg.contains("organisation")),
        "{wrong:?}"
    );
    assert!(
        wrong
            .iter()
            .any(|msg| msg.contains("`class`") && msg.contains("note")),
        "{wrong:?}"
    );
}

#[test]
fn sparse_iso_title_autofills_qty_and_page_and_omits_empty_signature_boxes() {
    let design = load("title = { number = \"DRW-01\", name = \"Large Gear\" }");
    let mut wrong = Vec::new();
    let Title::Plain(plain) = title(
        &design.root,
        (("A2", 594.0, 420.0), 0.5),
        Tongue::plain(),
        &|_| None,
        &mut wrong,
    )
    .unwrap() else {
        panic!("expected plain title");
    };
    assert!(wrong.is_empty(), "{wrong:?}");
    let mut items = Vec::new();
    plain.draw(P2::new(409.0, 5.0), &mut items);
    let found = words(&items);
    assert!(found.iter().any(|t| t == "DRW-01"), "{found:?}");
    assert!(found.iter().any(|t| t == "Large Gear"), "{found:?}");
    assert!(
        found.iter().any(|t| t == "1"),
        "expected qty=1 in {found:?}"
    );
    assert!(
        found.iter().any(|t| t == "1/1"),
        "expected 1/1 in {found:?}"
    );
    for empty_head in [
        "DRAWN",
        "CHECKED",
        "APPROVED",
        "PROJECT",
        "ORGANISATION",
        "MASS",
    ] {
        assert!(
            !found.iter().any(|t| t == empty_head),
            "unexpected empty filler cell `{empty_head}` in {found:?}"
        );
    }
}
