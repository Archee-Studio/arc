#![cfg(test)]

#[path = "dxf_dwg/fixture.rs"]
mod fixture;

use acadrust::entities::{Dimension, EntityType, HatchPatternType, LeaderCreationType};
use acadrust::objects::{AssociativeData, ObjectType};
use acadrust::{CadDocument, DxfVersion};
use arc_cad::{Kind, dwg, dxf, origin};
use fixture::{read_dwg, read_dxf, rich_sheet};

fn check_tables(label: &str, doc: &CadDocument) {
    let defpoints = doc.layers.get("Defpoints").expect("Defpoints missing");
    assert!(!defpoints.is_plottable, "{label}: Defpoints must not plot");
    for name in [
        "THIN", "OUTLINE", "HIDDEN", "CENTER", "DIM", "HATCH", "TEXT", "FRAME",
    ] {
        assert!(doc.layers.get(name).is_some(), "{label}: {name}");
    }
    for lt in ["DASHED", "CENTER"] {
        assert!(doc.line_types.get(lt).is_some(), "{label}: {lt}");
    }
    assert!(doc.text_styles.get("ARC").is_some(), "{label}: ARC text");
    for ds in ["ARC", "ARC_DOT"] {
        assert!(doc.dim_styles.get(ds).is_some(), "{label}: {ds}");
    }
}

fn check_model_entities(label: &str, doc: &CadDocument) {
    let mut counts = [0_usize; 18];
    for entity in doc.model_space_entities() {
        match entity {
            EntityType::Line(_) => counts[0] += 1,
            EntityType::Circle(_) => counts[1] += 1,
            EntityType::Arc(_) => counts[2] += 1,
            EntityType::Ellipse(_) => counts[3] += 1,
            EntityType::LwPolyline(poly) => {
                counts[4] += usize::from(poly.is_closed);
                counts[5] += usize::from(poly.vertices.iter().any(|v| v.bulge.abs() > 1e-6));
            }
            EntityType::Hatch(fill) => {
                counts[6] += 1;
                assert_eq!(fill.pattern_type, HatchPatternType::Predefined, "{label}");
                if fill.paths.len() == 2 {
                    assert!(fill.paths[0].flags.is_external(), "{label}: outer");
                    assert!(!fill.paths[1].flags.is_external(), "{label}: island");
                    assert!(fill.is_associative, "{label}: assoc");
                    assert!(!fill.paths[0].boundary_handles.is_empty(), "{label}");
                }
            }
            EntityType::Dimension(dim) => count_dim(label, dim, &mut counts),
            EntityType::Tolerance(tol) => {
                counts[12] += 1;
                assert!(tol.text.contains("Fgdt"), "{label}: {}", tol.text);
            }
            EntityType::Leader(lead) => {
                counts[13] += 1;
                match lead.creation_type {
                    LeaderCreationType::WithTolerance => counts[14] += 1,
                    LeaderCreationType::WithBlock => counts[15] += 1,
                    _ => {}
                }
            }
            EntityType::Insert(ins) => {
                counts[16] += 1;
                assert!(
                    ins.block_name == "ARC_DATUM" || ins.block_name == "ARC_DATUM_ALT",
                    "{label}: {}",
                    ins.block_name
                );
            }
            EntityType::Text(t) => {
                counts[17] += 1;
                assert!(
                    t.value.contains("%%c") && t.value.contains("%%p") && t.value.contains("%%d")
                );
            }
            _ => {}
        }
    }
    assert_eq!(
        counts,
        [10, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 2, 1],
        "{label}"
    );
}

fn count_dim(label: &str, dim: &Dimension, counts: &mut [usize; 18]) {
    match dim {
        Dimension::Linear(lin) => {
            counts[7] += 1;
            assert!(lin.base.text.contains("<>") && lin.base.text.contains("%%p"));
        }
        Dimension::Angular3Pt(_) => counts[8] += 1,
        Dimension::Arc(arc_dim) => {
            counts[9] += 1;
            assert!(arc_dim.base.text.contains("<>"), "{label}");
        }
        Dimension::Diameter(dia) => {
            counts[10] += 1;
            assert!(dia.base.text.contains("%%c<>"), "{label}");
        }
        Dimension::Radius(rad) => {
            counts[11] += 1;
            assert!(rad.base.text.contains("R<>"), "{label}");
        }
        _ => {}
    }
}

fn check_paper_and_origin(label: &str, doc: &CadDocument, source: Option<&str>) {
    let dimassoc = doc
        .objects
        .values()
        .filter(|obj| {
            matches!(
                obj,
                ObjectType::Associative(assoc)
                    if matches!(&assoc.data, AssociativeData::DimensionAssociation(link) if link.associativity == 3)
            )
        })
        .count();
    assert_eq!(dimassoc, 1, "{label}: DIMASSOC");

    let (mut viewports, mut tables) = (0, 0);
    for entity in doc.entities_in_block("*Paper_Space") {
        match entity {
            EntityType::Viewport(vp) => {
                viewports += 1;
                if vp.id == 2 {
                    assert!(vp.status.locked, "{label}: vp locked");
                    assert_eq!(vp.common.layer, "Defpoints", "{label}");
                }
            }
            EntityType::Table(tbl) => {
                tables += 1;
                assert_eq!((tbl.rows.len(), tbl.columns.len()), (2, 3), "{label}");
                assert_eq!(tbl.rows[1].cells[1].text_value(), "Shaft", "{label}");
            }
            _ => {}
        }
    }
    assert_eq!((viewports, tables), (2, 1), "{label}: paper space");

    let layout = doc
        .objects
        .values()
        .find_map(|obj| match obj {
            ObjectType::Layout(layout) if layout.name == "A3" => Some(layout),
            _ => None,
        })
        .expect("layout A3 missing");
    assert_eq!(layout.plot_style_sheet, "monochrome.ctb", "{label}");
    assert_eq!(layout.paper_size, "ISO_A3_(420.00_x_297.00_MM)", "{label}");
    let pf = layout.plot_flags;
    assert!(
        pf.plot_centered
            && pf.use_standard_scale
            && pf.plot_plot_styles
            && pf.print_lineweights
            && pf.show_plot_styles,
        "{label}: {pf:?}"
    );
    assert_eq!(layout.plot_rotation, 0, "{label}");
    let h = &doc.header;
    assert_eq!(
        (
            h.insertion_units,
            h.measurement,
            h.linear_unit_precision,
            h.dimension_associativity,
            h.dim_decimal_places,
            h.dim_zero_suppression,
            h.dim_text_above
        ),
        (4, 1, 2, 2, 2, 8, 1),
        "{label}"
    );
    assert!(h.lineweight_display && h.plotstyle_mode, "{label}");
    assert_eq!(
        (
            h.current_text_style_name.as_str(),
            h.current_dimstyle_name.as_str()
        ),
        ("ARC", "ARC"),
        "{label}"
    );

    let meta = origin(doc).expect("ARC_ORIGIN missing");
    assert_eq!(meta.source.as_deref(), source, "{label}");
    assert!(meta.said.iter().any(|s| s.kind == Kind::Note), "{label}");
    assert!(
        meta.said
            .iter()
            .any(|s| matches!(s.kind, Kind::Cell { row: 1, column: 1 }) && s.text == "Shaft"),
        "{label}"
    );
    assert!(meta.said.iter().any(|s| s.kind == Kind::Size), "{label}");
}

#[test]
fn dxf_and_dwg_roundtrip_all_core_entities_and_tables() {
    let sheet = rich_sheet();
    let dxf_bytes = dxf(&sheet).unwrap();
    let dwg_bytes = dwg(&sheet).unwrap();
    assert!(dwg_bytes.starts_with(b"AC1032"));

    let dxf_doc = read_dxf(dxf_bytes);
    let dwg_doc = read_dwg(dwg_bytes);

    for (label, doc) in [("DXF", &dxf_doc), ("DWG", &dwg_doc)] {
        check_tables(label, doc);
        check_model_entities(label, doc);
        check_paper_and_origin(label, doc, sheet.source.as_deref());
    }

    assert_eq!(
        dwg_doc.summary_info.keywords,
        sheet.source.as_deref().unwrap_or("")
    );
    assert_eq!(dxf_doc.version, DxfVersion::AC1032);
    assert_eq!(dwg_doc.version, DxfVersion::AC1032);
}
