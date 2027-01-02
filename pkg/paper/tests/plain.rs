use std::collections::BTreeSet;

use arc_compiler::air::Digest;
use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{TessOptions, TriMesh, tessellate_solid};
use arc_paper::plain::{
    IsoScale, ProjectionKind, Rect2D, SheetSize, ViewDir, compose_sheet, encode_dxf, encode_svg,
    pick_iso_scale, project_mesh, try_project_mesh,
};

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn build_turbopump_rotor_hub() -> TriMesh {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_tube(
            "turbopump.rotor_hub",
            0.018,
            0.046,
            0.085,
            Transform3::IDENTITY,
        )
        .ok();
    match solid {
        Some(sid) => tessellate_solid(&arena, sid, TessOptions::default()).unwrap_or_default(),
        None => TriMesh::default(),
    }
}

fn build_injector_pintle() -> TriMesh {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_cylinder("injector.pintle", 0.025, 0.140, Transform3::IDENTITY)
        .ok();
    match solid {
        Some(sid) => tessellate_solid(&arena, sid, TessOptions::default()).unwrap_or_default(),
        None => TriMesh::default(),
    }
}

fn build_actuator_housing() -> TriMesh {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_box(
            "actuator.housing",
            Vec3::new(0.120, 0.080, 0.060),
            Transform3::IDENTITY,
        )
        .ok();
    match solid {
        Some(sid) => tessellate_solid(&arena, sid, TessOptions::default()).unwrap_or_default(),
        None => TriMesh::default(),
    }
}

fn assert_views_non_overlapping(boxes: &[Rect2D], title: Rect2D, border: Rect2D) {
    assert!(border.contains_rect(title));
    for (i, &bi) in boxes.iter().enumerate() {
        assert!(border.contains_rect(bi));
        assert!(!bi.overlaps(title));
        for &bj in boxes.iter().skip(i + 1) {
            assert!(!bi.overlaps(bj));
        }
    }
}

fn assert_svg_well_formed(svg: &str) {
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(svg.contains("id=\"sheet-border\""));
    assert!(svg.contains("id=\"title-block\""));
    assert!(svg.contains("data-topo=\""));
    let open_g = svg.matches("<g ").count();
    let close_g = svg.matches("</g>").count();
    assert_eq!(open_g, close_g);
    let open_lines = svg.matches("<line ").count();
    let closed_lines = svg.matches("/>").count();
    assert!(open_lines > 0);
    assert!(closed_lines >= open_lines);
}

fn assert_dxf_sections_valid(dxf: &str) {
    let lines: Vec<&str> = dxf.lines().collect();
    assert!(lines.len().is_multiple_of(2));
    assert_eq!(lines.last().copied(), Some("EOF"));
    assert!(dxf.contains("\nHEADER\n"));
    assert!(dxf.contains("\nTABLES\n"));
    assert!(dxf.contains("\nLAYER\n"));
    assert!(dxf.contains("\nOBJECT\n"));
    assert!(dxf.contains("\nHIDDEN\n"));
    assert!(dxf.contains("\nBORDER\n"));
    assert!(dxf.contains("\nTEXT\n"));
    assert!(dxf.contains("\nENTITIES\n"));
    assert!(dxf.contains("\nLINE\n"));
    let sections = dxf.matches("\nSECTION\n").count();
    let endsecs = dxf.matches("\nENDSEC\n").count();
    assert_eq!(sections, 3);
    assert_eq!(endsecs, 3);
    let tables = dxf.matches("\nTABLE\n").count();
    let endtabs = dxf.matches("\nENDTAB\n").count();
    assert_eq!(tables, endtabs);
    assert_eq!(tables, 2);
}

#[test]
fn iso_216_sheet_dimensions_and_iso_5455_scale_picker() {
    assert_eq!(SheetSize::A4.dimensions_mm(), (297.0, 210.0));
    assert_eq!(SheetSize::A3.dimensions_mm(), (420.0, 297.0));
    assert_eq!(SheetSize::A2.dimensions_mm(), (594.0, 420.0));
    assert_eq!(SheetSize::A1.dimensions_mm(), (841.0, 594.0));
    assert_eq!(SheetSize::A0.dimensions_mm(), (1189.0, 841.0));

    let hub_scale = pick_iso_scale(0.184, 0.177, 352.0, 203.0);
    assert_eq!(hub_scale.ok(), Some(IsoScale { numer: 1, denom: 1 }));
    let small_scale = pick_iso_scale(0.012, 0.008, 352.0, 203.0);
    assert_eq!(
        small_scale.ok(),
        Some(IsoScale {
            numer: 20,
            denom: 1
        })
    );
    let large_scale = pick_iso_scale(1.400, 0.900, 352.0, 203.0);
    assert_eq!(large_scale.ok(), Some(IsoScale { numer: 1, denom: 5 }));
    assert!(pick_iso_scale(0.0, 0.1, 352.0, 203.0).is_err());
    assert!(pick_iso_scale(f64::MAX, 0.1, 352.0, 203.0).is_err());
}

#[test]
fn turbopump_rotor_hub_tcvn_first_angle_a3_sheet_is_deterministic() {
    let mesh = build_turbopump_rotor_hub();
    assert!(mesh.triangle_count() > 0);
    let digest = Digest([0xab_u8; 32]);

    let front = project_mesh(&mesh, ViewDir::Front);
    assert!(!front.is_empty());
    assert!(approx_eq(front.width(), 0.092, 1e-4));
    assert!(approx_eq(front.height(), 0.085, 1e-4));
    assert!(front.segments.iter().any(|s| s.hidden));

    let topo_set: BTreeSet<_> = front.segments.iter().map(|s| s.topo_id).collect();
    assert!(topo_set.len() >= 2);

    let layout_a = compose_sheet(
        "Turbopump Rotor Hub",
        "TCVN 7583-1:2006",
        digest,
        &mesh,
        SheetSize::A3,
        ProjectionKind::FirstAngleIso,
    );
    let layout_b = compose_sheet(
        "Turbopump Rotor Hub",
        "TCVN 7583-1:2006",
        digest,
        &mesh,
        SheetSize::A3,
        ProjectionKind::FirstAngleIso,
    );
    assert!(layout_a.is_ok() && layout_b.is_ok());
    let (Some(la), Some(lb)) = (layout_a.ok(), layout_b.ok()) else {
        return;
    };

    assert_eq!(la.scale, IsoScale { numer: 1, denom: 1 });
    assert_eq!(la.views.len(), 3);
    let (Some(vf), Some(vt), Some(vl)) = (la.views.first(), la.views.get(1), la.views.get(2))
    else {
        return;
    };
    assert_views_non_overlapping(
        &[vf.viewbox, vt.viewbox, vl.viewbox],
        la.title_block.rect,
        la.border,
    );
    assert!(approx_eq(vf.viewbox.x0, vt.viewbox.x0, 1e-9));
    assert!(vt.viewbox.y1 < vf.viewbox.y0);
    assert!(approx_eq(vf.viewbox.y0, vl.viewbox.y0, 1e-9));
    assert!(vl.viewbox.x0 > vf.viewbox.x1);

    let svg_a = encode_svg(&la);
    let svg_b = encode_svg(&lb);
    assert_eq!(svg_a, svg_b);
    assert_svg_well_formed(&svg_a);
    assert!(svg_a.contains("TCVN 7583-1:2006"));
    assert!(svg_a.contains("data-hidden=\"true\""));

    let dxf_a = encode_dxf(&la);
    let dxf_b = encode_dxf(&lb);
    assert_eq!(dxf_a, dxf_b);
    assert_dxf_sections_valid(&dxf_a);
    assert!(dxf_a.contains("TCVN 7583-1:2006"));
}

#[test]
fn injector_pintle_and_actuator_housing_asme_third_angle_a3_sheets() {
    let pintle = build_injector_pintle();
    assert!(pintle.triangle_count() > 0);
    let pintle_digest = Digest([0x3c_u8; 32]);
    let pintle_sheet = compose_sheet(
        "Injector Pintle",
        "ASME Y14.5-2018",
        pintle_digest,
        &pintle,
        SheetSize::A3,
        ProjectionKind::ThirdAngleAsme,
    );
    let Some(ps) = pintle_sheet.ok() else {
        panic_free_fail("injector pintle sheet failed");
        return;
    };
    assert_eq!(ps.scale, IsoScale { numer: 1, denom: 1 });
    let (Some(pf), Some(pt), Some(pl)) = (ps.views.first(), ps.views.get(1), ps.views.get(2))
    else {
        return;
    };
    assert_views_non_overlapping(
        &[pf.viewbox, pt.viewbox, pl.viewbox],
        ps.title_block.rect,
        ps.border,
    );
    assert!(approx_eq(pf.viewbox.x0, pt.viewbox.x0, 1e-9));
    assert!(pt.viewbox.y0 > pf.viewbox.y1);
    assert!(approx_eq(pf.viewbox.y0, pl.viewbox.y0, 1e-9));
    assert!(pl.viewbox.x1 < pf.viewbox.x0);
    assert_svg_well_formed(&encode_svg(&ps));
    assert_dxf_sections_valid(&encode_dxf(&ps));

    let housing = build_actuator_housing();
    assert!(housing.triangle_count() > 0);
    let housing_front = try_project_mesh(&housing, ViewDir::Front);
    let Some(hf) = housing_front.ok() else {
        return;
    };
    assert!(approx_eq(hf.width(), 0.120, 1e-6));
    assert!(approx_eq(hf.height(), 0.060, 1e-6));
    assert_eq!(hf.segments.len(), 4);

    let housing_iso = try_project_mesh(&housing, ViewDir::Iso);
    assert!(housing_iso.ok().is_some_and(|v| v.segments.len() >= 9));

    let housing_sheet = compose_sheet(
        "Actuator Housing",
        "ASME Y14.5-2018",
        Digest([0x7f_u8; 32]),
        &housing,
        SheetSize::A3,
        ProjectionKind::ThirdAngleAsme,
    );
    let Some(hs) = housing_sheet.ok() else {
        return;
    };
    assert_eq!(hs.scale, IsoScale { numer: 1, denom: 1 });
    let svg = encode_svg(&hs);
    let dxf = encode_dxf(&hs);
    assert_svg_well_formed(&svg);
    assert_dxf_sections_valid(&dxf);
    assert!(svg.contains("Actuator Housing"));
    assert!(dxf.contains("ASME Y14.5-2018"));
}

#[test]
fn rejects_empty_metadata_and_empty_mesh() {
    let housing = build_actuator_housing();
    assert!(
        compose_sheet(
            "",
            "TCVN 7583-1:2006",
            Digest::ZERO,
            &housing,
            SheetSize::A3,
            ProjectionKind::FirstAngleIso,
        )
        .is_err()
    );
    assert!(
        compose_sheet(
            "Actuator Housing",
            "   ",
            Digest::ZERO,
            &housing,
            SheetSize::A3,
            ProjectionKind::FirstAngleIso,
        )
        .is_err()
    );
    assert!(
        compose_sheet(
            "Empty Assembly",
            "TCVN 7583-1:2006",
            Digest::ZERO,
            &TriMesh::default(),
            SheetSize::A3,
            ProjectionKind::FirstAngleIso,
        )
        .is_err()
    );
}

fn panic_free_fail(msg: &str) {
    assert!(msg.is_empty(), "{msg}");
}
