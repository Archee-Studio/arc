#![cfg(test)]

#[path = "dxf_dwg/fixture.rs"]
mod fixture;

use std::io::Cursor;

use acadrust::entities::EntityType;
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, LineWeight};
use arc_cad::{
    Anchor, Ink, Item, Leaf, Sheet, Words, compose, dwg, dwg_set, dxf, dxf_set, origin, pdf,
    pdf_set, png, svg,
};
use arc_design::{Design, Library, bodies, design};
use arc_solid::Body;
use fixture::{p, read_dwg, read_dxf, rect_edges, rich_sheet};

fn load(text: &str) -> (Design, Vec<Body>) {
    let source = format!("arc 0.1.0\n\n{text}");
    let library = Library::load("test", &|_| Some(source.clone())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let made = bodies(&built.root).unwrap();
    (built, made)
}

#[test]
fn ansi_layout_paper_size_and_all_twelve_standards_roundtrip() {
    let standards = [
        ("ISO", 50_i16, 46_i16, false),
        ("DIN", 50_i16, 44_i16, false),
        ("TCVN", 50_i16, 44_i16, false),
        ("GOST", 70_i16, 44_i16, false),
        ("ASME", 60_i16, 46_i16, true),
        ("JIS", 50_i16, 46_i16, false),
        ("GB", 50_i16, 46_i16, false),
        ("BS", 50_i16, 46_i16, false),
        ("KS", 50_i16, 46_i16, false),
        ("IS", 50_i16, 46_i16, false),
        ("NF", 50_i16, 44_i16, false),
        ("ANSI", 60_i16, 46_i16, true),
    ];

    for (name, outline_wt, dimdsep, is_ansi) in standards {
        let src = format!(
            "part sample {{\n  body = block {{ length = 60 mm, width = 40 mm, height = 20 mm }}\n  cad = {{ standard = \"{name}\", views = [\"front\", \"left\"], title = {{ number = \"S-1\" }} }}\n}}\n"
        );
        let (built, made) = load(&src);
        let (sheet, _) = compose(&built, &made, &|| Vec::new());
        let dxf_doc = read_dxf(dxf(&sheet).unwrap());
        let dwg_doc = read_dwg(dwg(&sheet).unwrap());

        for (fmt, doc) in [("DXF", &dxf_doc), ("DWG", &dwg_doc)] {
            assert_eq!(
                doc.layers.get("OUTLINE").unwrap().line_weight,
                LineWeight::Value(outline_wt),
                "{name}/{fmt}"
            );
            assert_eq!(
                doc.dim_styles.get("ARC").unwrap().dimdsep,
                dimdsep,
                "{name}/{fmt}"
            );
            assert_eq!(
                i16::try_from(u32::from(doc.header.dim_decimal_separator)).unwrap(),
                dimdsep,
                "{name}/{fmt}: hdr dimdsep"
            );
            let layout = doc
                .objects
                .values()
                .find_map(|obj| match obj {
                    ObjectType::Layout(layout) if layout.name != "Model" => Some(layout),
                    _ => None,
                })
                .unwrap();
            assert_eq!(layout.plot_style_sheet, "monochrome.ctb", "{name}/{fmt}");
            let want = if is_ansi { "ANSI_" } else { "ISO_A" };
            assert!(
                layout.paper_size.starts_with(want),
                "{name}/{fmt}: got {}",
                layout.paper_size
            );
        }
    }
}

#[test]
fn dwg_is_compact_and_previews_render_cleanly() {
    let src = "part plate {\nname = \"Plate\"\nbody = cylinder { d = 60 mm, length = 20 mm }\nbore = cylinder { d = 24 mm, length = 20 mm, cut = true }\njoin bore in body.end\n}\npart pin {\nname = \"Pin\"\nbody = cylinder { d = 24 mm, length = 36 mm }\n}\npart asm {\na = plate {}\nb = pin {}\njoin b on a.body.end\ncad = { standard = \"ISO\", views = [\"section\", \"left\"], title = { number = \"ASM-1\" } }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());

    let dxf_bytes = dxf(&sheet).unwrap();
    let dwg_bytes = dwg(&sheet).unwrap();
    let svg_out = svg(&sheet);
    let pdf_bytes = pdf(&sheet).unwrap();
    let png_bytes = png(&sheet).unwrap();

    assert!(
        dwg_bytes.len() < dxf_bytes.len(),
        "dwg={} dxf={}",
        dwg_bytes.len(),
        dxf_bytes.len()
    );
    assert!(svg_out.contains("<svg"));
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert!(png_bytes.starts_with(b"\x89PNG"));

    let doc = read_dwg(dwg_bytes);
    assert!(
        doc.model_space_entities()
            .any(|e| matches!(e, EntityType::Hatch(_)))
    );
    assert!(
        doc.entities_in_block("*Paper_Space")
            .any(|e| matches!(e, EntityType::Table(_)))
    );
}

#[test]
fn dxf_versions_r12_through_r2018_roundtrip_via_acadrust() {
    let base_doc = read_dxf(dxf(&rich_sheet()).unwrap());
    for (label, version) in [
        ("R12", DxfVersion::AC1009),
        ("R2000", DxfVersion::AC1015),
        ("R2004", DxfVersion::AC1018),
        ("R2007", DxfVersion::AC1021),
        ("R2010", DxfVersion::AC1024),
        ("R2013", DxfVersion::AC1027),
        ("R2018", DxfVersion::AC1032),
    ] {
        let mut doc = base_doc.clone();
        doc.version = version;
        let written = DxfWriter::new(&doc)
            .with_version(version)
            .write_to_vec()
            .unwrap();
        let read_back = DxfReader::from_reader(Cursor::new(written))
            .unwrap()
            .read()
            .unwrap();
        let count = read_back.model_space_entities().count();
        assert!(count > 0, "{label}");
    }
}

fn check_layouts(label: &str, doc: &CadDocument) {
    let mut ls: Vec<_> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) if l.name != "Model" => Some(l),
            _ => None,
        })
        .collect();
    ls.sort_by_key(|l| l.tab_order);
    assert_eq!(ls.len(), 2, "{label}");
    assert_eq!(
        (ls[0].name.as_str(), ls[1].name.as_str()),
        ("A3", "A4"),
        "{label}"
    );
    assert!(
        ls[0].tab_order < ls[1].tab_order && ls[0].block_record != ls[1].block_record,
        "{label}"
    );
    let mut cx = Vec::new();
    for l in ls {
        let br = doc
            .block_records
            .iter()
            .find(|b| b.handle == l.block_record)
            .unwrap();
        let vps: Vec<_> = doc
            .entities_in_block(&br.name)
            .filter_map(|e| match e {
                EntityType::Viewport(v) => Some(v),
                _ => None,
            })
            .collect();
        let vp2 = vps.iter().find(|v| v.id == 2).unwrap();
        assert!(
            vps.len() == 2 && vp2.status.locked && vp2.common.layer == "Defpoints",
            "{label}/{}",
            l.name
        );
        cx.push(vp2.view_center.x);
    }
    assert!(cx[1] > cx[0] + 400.0, "{label}: {cx:?}");
    let meta = origin(doc).expect("ARC_ORIGIN missing");
    assert!(
        meta.said.iter().any(|s| s.text == "DETAIL-SHEET-2"),
        "{label}"
    );
    assert!(meta.said.iter().any(|s| s.text == "Shaft"), "{label}");
    if label == "DWG" {
        let h = &doc.header;
        assert_eq!(
            (
                h.paper_space_extents_max.x,
                h.paper_space_extents_max.y,
                h.paper_space_limits_max.x,
                h.paper_space_limits_max.y
            ),
            (420.0, 297.0, 420.0, 297.0),
            "{label}"
        );
    }
}

#[test]
fn multi_layout_sheet_set_roundtrips_dxf_and_dwg() {
    let (mut s1, mut s2) = (rich_sheet(), Sheet::blank(1.0));
    s1.name = "A3".to_owned();
    (s2.name, s2.width, s2.height) = ("A4".to_owned(), 297.0, 210.0);
    s2.items = rect_edges(0.0, 0.0, 30.0, 20.0, Ink::Outline);
    s2.frame.push(Item::Words(Words {
        at: p(10.0, 10.0),
        text: "DETAIL-SHEET-2".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
    let sheets = [("A3", &s1), ("A4", &s2)].map(|(name, sheet)| Leaf { name, sheet });
    let (dxf_b, dwg_b) = (dxf_set(&sheets).unwrap(), dwg_set(&sheets).unwrap());
    assert!(dwg_b.starts_with(b"AC1032"));
    assert_eq!(dxf_set(&sheets[..1]).unwrap(), dxf(&s1).unwrap());
    assert!(dwg_set(&sheets[..1]).unwrap().starts_with(b"AC1032"));
    check_layouts("DXF", &read_dxf(dxf_b));
    check_layouts("DWG", &read_dwg(dwg_b));
}

#[test]
fn a_set_keeps_the_scale_of_every_sheet() {
    let part = "part one {\n  body = block { length = SIZE mm, width = 40 mm, height = 30 mm }\n  cad = { title = { number = \"S-1\" } }\n}\n";
    let sheets = ["60", "2000"].map(|size| {
        let (built, made) = load(&part.replace("SIZE", size));
        compose(&built, &made, &|| Vec::new()).0
    });
    let [near, far] = &sheets;
    assert!((near.scale - far.scale).abs() > 0.1);
    let leaves = [("one", near), ("two", far)].map(|(name, sheet)| Leaf { name, sheet });
    let set = dxf_set(&leaves).unwrap();
    for doc in [read_dxf(set), read_dwg(dwg_set(&leaves).unwrap())] {
        let mut found: Vec<f64> = Vec::new();
        for own in doc.model_space_entities() {
            if let EntityType::Dimension(own) = own {
                let style = doc.dim_styles.get(&own.base().style_name).unwrap();
                found.push(style.dimscale);
            }
        }
        for sheet in &sheets {
            let wanted = 1.0 / sheet.scale;
            assert!(
                found.iter().any(|own| (own - wanted).abs() < 1e-6),
                "{found:?} {wanted}"
            );
        }
        let mut names: Vec<&str> = doc
            .objects
            .values()
            .filter_map(|own| match own {
                ObjectType::Layout(own) if own.name != "Model" => Some(own.name.as_str()),
                _ => None,
            })
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["one", "two"]);
    }
    let sheets = [near, far];
    let pdf = pdf_set(&sheets).unwrap();
    let boxes = String::from_utf8_lossy(&pdf).matches("/MediaBox").count();
    assert_eq!(boxes, 2);
}
