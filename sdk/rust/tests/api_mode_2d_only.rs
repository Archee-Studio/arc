use arc_sdk::drawing_2d::{
    Draft2DEntity, Draft2DSheetSpec, extract_2d_sheet_from_source, render_2d_sheet_svg,
};

fn mounting_plate_src(width_mm: u32, standard: &str) -> String {
    format!(
        r#"arcl 0.1.0

part Plate2D(width: Length = 100 mm, height: Length = 80 mm, thickness: Length = 8 mm) {{
    w = width
    h = height
    t = thickness
}}

part Hole2D(cx: Length = 0 mm, cy: Length = 0 mm, d: Length = 10 mm, show_dim: Bool = true) {{
    x = cx
    y = cy
    dia = d
}}

part Arc2D(cx: Length = 0 mm, cy: Length = 0 mm, r: Length = 10 mm, start_deg: Angle = 0 deg, end_deg: Angle = 90 deg) {{
    x = cx
    y = cy
}}

part Dim2D(x0: Length = 0 mm, y0: Length = 0 mm, x1: Length = 100 mm, y1: Length = 0 mm, offset: Length = 15 mm) {{
    a = x0
    b = y0
}}

part MountingPlate(width: Length = {width_mm} mm, height: Length = 100 mm, edge: Length = 20 mm) {{
    title = "Base Mounting Plate"
    document_id = "DWG-PLT-001"
    standard = "{standard}"
    plate = Plate2D(width, height, 10 mm)
    hole_bl = Hole2D(edge, edge, 12 mm, true)
    hole_br = Hole2D(width - edge, edge, 12 mm, false)
    hole_tl = Hole2D(edge, height - edge, 12 mm, false)
    hole_tr = Hole2D(width - edge, height - edge, 12 mm, false)
    width_dim = Dim2D(0 mm, 0 mm, width, 0 mm, -16 mm)
    height_dim = Dim2D(0 mm, 0 mm, 0 mm, height, 16 mm)
    invariant width > 2 * edge, "plate wider than margins"
}}
"#
    )
}

#[test]
fn pure_2d_mounting_plate_evaluates_and_renders_without_3d_solid() {
    let spec = extract_2d_sheet_from_source(&mounting_plate_src(160, "ISO"));
    assert!(spec.is_ok(), "extract failed: {spec:?}");
    let Ok(spec) = spec else {
        return;
    };
    assert!(!spec.has_3d_solid);
    assert_eq!(spec.title, "Base Mounting Plate");
    assert_eq!(spec.document_id, "DWG-PLT-001");
    assert_eq!(spec.standard, "ISO");

    let line_count = spec
        .entities
        .iter()
        .filter(|e| matches!(e, Draft2DEntity::Line { .. }))
        .count();
    let circle_count = spec
        .entities
        .iter()
        .filter(|e| matches!(e, Draft2DEntity::Circle { .. }))
        .count();
    let dim_count = spec
        .entities
        .iter()
        .filter(|e| matches!(e, Draft2DEntity::LinearDim { .. }))
        .count();
    let dia_count = spec
        .entities
        .iter()
        .filter(|e| matches!(e, Draft2DEntity::DiaDim { .. }))
        .count();
    assert_eq!(line_count, 4);
    assert_eq!(circle_count, 4);
    assert_eq!(dim_count, 2);
    assert_eq!(dia_count, 1);

    let svg = render_2d_sheet_svg(&spec);
    assert!(svg.is_ok(), "render failed: {svg:?}");
    let Ok(svg) = svg else {
        return;
    };
    assert!(svg.contains("<svg "));
    assert!(svg.contains("data-mode=\"2d\""));
    assert!(svg.contains("data-has-3d-solid=\"false\""));
    assert!(svg.contains("Base Mounting Plate"));
    assert!(svg.contains("DWG-PLT-001"));
    assert!(svg.contains("id=\"title-block\""));
    assert!(svg.contains("data-entity=\"hole_br\" data-cx-mm=\"140.000\" data-cy-mm=\"20.000\""));
    assert!(svg.contains("data-entity=\"plate_right\" data-x0-mm=\"160.000\""));
    assert!(svg.contains("data-label=\"160\""));
}

#[test]
fn changing_width_shifts_outline_and_right_holes_in_emitted_svg() {
    let spec_160 = extract_2d_sheet_from_source(&mounting_plate_src(160, "ISO"));
    let spec_220 = extract_2d_sheet_from_source(&mounting_plate_src(220, "TCVN"));
    assert!(spec_160.is_ok() && spec_220.is_ok());
    let (Ok(spec_160), Ok(spec_220)) = (spec_160, spec_220) else {
        return;
    };
    let svg_160 = render_2d_sheet_svg(&spec_160);
    let svg_220 = render_2d_sheet_svg(&spec_220);
    assert!(svg_160.is_ok() && svg_220.is_ok());
    let (Ok(svg_160), Ok(svg_220)) = (svg_160, svg_220) else {
        return;
    };

    assert!(svg_160.contains("data-entity=\"plate_right\" data-x0-mm=\"160.000\""));
    assert!(svg_160.contains("data-entity=\"hole_br\" data-cx-mm=\"140.000\""));
    assert!(svg_160.contains("data-entity=\"hole_tr\" data-cx-mm=\"140.000\""));

    assert!(svg_220.contains("data-entity=\"plate_right\" data-x0-mm=\"220.000\""));
    assert!(svg_220.contains("data-entity=\"hole_br\" data-cx-mm=\"200.000\""));
    assert!(svg_220.contains("data-entity=\"hole_tr\" data-cx-mm=\"200.000\""));
    assert!(svg_220.contains("data-entity=\"hole_bl\" data-cx-mm=\"20.000\""));
    assert!(svg_220.contains("data-label=\"220\""));
    assert!(svg_220.contains("data-standard=\"TCVN\""));
    assert!(svg_220.contains("Scale 1,"));
    assert_ne!(svg_160, svg_220);
}

#[test]
fn tcvn_decimal_comma_and_arc_entities_render_cleanly() {
    let spec = Draft2DSheetSpec {
        title: "Flange 2D".to_owned(),
        document_id: "DWG-FLG-02".to_owned(),
        standard: "TCVN".to_owned(),
        entities: vec![
            Draft2DEntity::Line {
                name: "base".to_owned(),
                x0_mm: 0.0,
                y0_mm: 0.0,
                x1_mm: 80.5,
                y1_mm: 0.0,
            },
            Draft2DEntity::Arc {
                name: "slot".to_owned(),
                cx_mm: 40.0,
                cy_mm: 20.0,
                r_mm: 15.0,
                start_deg: 0.0,
                end_deg: 180.0,
            },
            Draft2DEntity::DiaDim {
                label: "Ø12,5".to_owned(),
                cx_mm: 40.0,
                cy_mm: 20.0,
                r_mm: 6.25,
            },
        ],
        has_3d_solid: false,
    };
    let svg = render_2d_sheet_svg(&spec);
    assert!(svg.is_ok(), "render failed: {svg:?}");
    let Ok(svg) = svg else {
        return;
    };
    assert!(svg.contains("<path d=\"M "));
    assert!(svg.contains("data-kind=\"arc\""));
    assert!(svg.contains("Ø12,5"));
    assert!(svg.contains("stroke-dasharray=\"6 1.5 1 1.5\""));
}
