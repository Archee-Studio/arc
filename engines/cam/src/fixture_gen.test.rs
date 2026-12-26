use arc_design::{Library, design};

use super::{FixtureRequest, FixtureStyle, generate_fixture};
use crate::error::CamError;

fn verify_arcl(arcl: &str) {
    let text = arcl.to_owned();
    let lib = Library::load("fixture.arcl", &|_| Some(text.clone()))
        .unwrap_or_else(|err| panic!("fixture .arcl failed to parse: {err:?}\n{arcl}"));
    let (_d, bodies) = design(&lib, None)
        .unwrap_or_else(|err| panic!("fixture .arcl failed to build: {err:?}\n{arcl}"));
    assert!(
        !bodies.is_empty(),
        "fixture produced no solid bodies:\n{arcl}"
    );
}

#[test]
fn soft_jaw_pair_stepped_pocket_generates_valid_arcl() {
    let req = FixtureRequest {
        part_name: "Manifold Block #2".to_owned(),
        part_bbox_mm: [80.0, 50.0, 28.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::SoftJawPair,
        vise_width_mm: 152.4,
        clearance_mm: 0.25,
    };
    let fx = generate_fixture(&req).unwrap();
    assert_eq!(fx.style, FixtureStyle::SoftJawPair);
    assert_eq!(fx.name, "manifold_block_2_soft_jaw_pair");
    assert!(fx.jaw_size_mm[0] >= 152.4);
    assert!(fx.jaw_size_mm[1] >= 25.4);
    assert!(fx.jaw_size_mm[2] >= 44.45);
    assert!(fx.arcl.contains("6061-T6"));
    assert!(fx.arcl.contains("98.40 mm"));
    assert!(fx.arcl.contains("step_pocket"));
    assert!(fx.clamping_force_note.contains("stepped pocket"));
    verify_arcl(&fx.arcl);
}

#[test]
fn soft_jaw_pair_v_cradle_for_cylindrical_part() {
    let req = FixtureRequest {
        part_name: "Round Collar".to_owned(),
        part_bbox_mm: [50.0, 50.0, 40.0],
        cylindrical_od_mm: Some(48.0),
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::SoftJawPair,
        vise_width_mm: 150.0,
        clearance_mm: 0.15,
    };
    let fx = generate_fixture(&req).unwrap();
    assert_eq!(fx.style, FixtureStyle::SoftJawPair);
    assert!(fx.arcl.contains("v-cradle"));
    assert!(fx.arcl.contains("in cradle_d = 48.15 mm"));
    assert!(fx.arcl.contains("98.40 mm"));
    assert!(fx.clamping_force_note.contains("V-cradle"));
    verify_arcl(&fx.arcl);
}

#[test]
fn soft_jaw_expands_for_oversize_part_and_narrow_vise() {
    let req = FixtureRequest {
        part_name: "Wide Plate".to_owned(),
        part_bbox_mm: [180.0, 70.0, 30.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::SoftJawPair,
        vise_width_mm: 100.0,
        clearance_mm: 0.5,
    };
    let fx = generate_fixture(&req).unwrap();
    assert!(fx.jaw_size_mm[0] >= 213.0);
    verify_arcl(&fx.arcl);

    let narrow = FixtureRequest {
        part_name: "3in Vise Part".to_owned(),
        part_bbox_mm: [40.0, 30.0, 20.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::SoftJawPair,
        vise_width_mm: 76.2,
        clearance_mm: 0.2,
    };
    let nfx = generate_fixture(&narrow).unwrap();
    assert!(nfx.jaw_size_mm[0] >= 76.2);
    verify_arcl(&nfx.arcl);
}

#[test]
fn vise_stop_generates_slotted_bracket_arcl() {
    let req = FixtureRequest {
        part_name: "Datum Stop".to_owned(),
        part_bbox_mm: [90.0, 60.0, 25.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::ViseStop,
        vise_width_mm: 152.4,
        clearance_mm: 0.0,
    };
    let fx = generate_fixture(&req).unwrap();
    assert_eq!(fx.style, FixtureStyle::ViseStop);
    assert!(fx.arcl.contains("adjust_slot"));
    assert!(fx.arcl.contains("contact_pin"));
    assert!(fx.clamping_force_note.contains("24.6 Nm"));
    verify_arcl(&fx.arcl);
}

#[test]
fn drill_jig_places_bushing_sleeves_at_every_hole() {
    let req = FixtureRequest {
        part_name: "Cover Plate".to_owned(),
        part_bbox_mm: [100.0, 70.0, 12.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: vec![[18.0, 18.0, 6.5], [82.0, 18.0, 6.5], [50.0, 52.0, 8.5]],
        style: FixtureStyle::DrillJig,
        vise_width_mm: 152.4,
        clearance_mm: 0.3,
    };
    let fx = generate_fixture(&req).unwrap();
    assert_eq!(fx.style, FixtureStyle::DrillJig);
    assert!(fx.arcl.contains("PETG-CF"));
    assert!(fx.arcl.contains("hole_count = 3"));
    assert!(fx.arcl.contains("sleeve_1"));
    assert!(fx.arcl.contains("sleeve_2"));
    assert!(fx.arcl.contains("sleeve_3"));
    assert!(fx.arcl.contains("guide_bore_3"));
    assert!(fx.clamping_force_note.contains("3 drill-bushing"));
    verify_arcl(&fx.arcl);
}

#[test]
fn drill_jig_handles_empty_holes_and_sanitizes_leading_digit_name() {
    let req = FixtureRequest {
        part_name: "42-Blank!".to_owned(),
        part_bbox_mm: [60.0, 40.0, 10.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::DrillJig,
        vise_width_mm: 152.4,
        clearance_mm: 0.2,
    };
    let fx = generate_fixture(&req).unwrap();
    assert_eq!(fx.name, "p_42_blank_drill_jig");
    assert!(fx.arcl.contains("hole_count = 0"));
    verify_arcl(&fx.arcl);
}

#[test]
fn invalid_fixture_requests_return_typed_errors() {
    let base = FixtureRequest {
        part_name: "sample".to_owned(),
        part_bbox_mm: [50.0, 40.0, 20.0],
        cylindrical_od_mm: None,
        drill_holes_xy_d: Vec::new(),
        style: FixtureStyle::SoftJawPair,
        vise_width_mm: 152.4,
        clearance_mm: 0.2,
    };

    let mut zero_bbox = base.clone();
    zero_bbox.part_bbox_mm = [0.0, 40.0, 20.0];
    assert!(matches!(
        generate_fixture(&zero_bbox),
        Err(CamError::NotPositive { .. })
    ));

    let mut neg_clear = base.clone();
    neg_clear.clearance_mm = -0.1;
    assert!(matches!(
        generate_fixture(&neg_clear),
        Err(CamError::Negative { .. })
    ));

    let mut nan_od = base.clone();
    nan_od.cylindrical_od_mm = Some(f64::NAN);
    assert!(matches!(
        generate_fixture(&nan_od),
        Err(CamError::NotFinite { .. })
    ));

    let mut bad_hole = base;
    bad_hole.drill_holes_xy_d = vec![[10.0, 10.0, 0.0]];
    assert!(matches!(
        generate_fixture(&bad_hole),
        Err(CamError::NotPositive { .. })
    ));
}
