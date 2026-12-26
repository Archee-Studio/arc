use std::f64::consts::PI;

use super::{
    BendDirection, BendSpec, BendsJson, FlatHole, FlatPatternError, NestPart, SheetLeg,
    SheetMetalPart, SheetStock, bend_allowance_mm, bend_deduction_mm, nest_parts,
    outside_setback_mm, unfold_sheet_metal, verify_nest_plan,
};

fn assert_close(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected:.6}, got {actual:.6} (diff {:.6} > tol {tol:.6})",
        (actual - expected).abs()
    );
}

#[test]
fn multi_sheet_nesting_zero_overlap_and_kerf_spacing() {
    let stock = SheetStock::standard_1220x2440(15.0, 2.5);
    let parts = vec![
        NestPart {
            id: "side_panel".to_owned(),
            width_mm: 580.0,
            height_mm: 780.0,
            quantity: 6,
            allow_rotate_90: true,
        },
        NestPart {
            id: "cover_plate".to_owned(),
            width_mm: 400.0,
            height_mm: 600.0,
            quantity: 8,
            allow_rotate_90: true,
        },
        NestPart {
            id: "brace_tab".to_owned(),
            width_mm: 240.0,
            height_mm: 180.0,
            quantity: 12,
            allow_rotate_90: true,
        },
    ];

    let plan = nest_parts(&parts, stock);
    assert!(plan.unplaced.is_empty(), "unplaced: {:?}", plan.unplaced);
    assert_eq!(plan.placements.len(), 26);
    assert!(
        plan.sheet_count >= 2,
        "expected multiple sheets, got {}",
        plan.sheet_count
    );
    assert!(plan.utilization_pct > 40.0 && plan.utilization_pct < 100.0);
    assert_eq!(verify_nest_plan(&plan, stock), Ok(()));
    assert!(plan.svg.contains("<svg "));
    assert!(plan.svg.contains("Sheet 1"));
    assert!(plan.svg.contains("Sheet 2"));
    assert!(plan.svg.contains("side_panel"));
    assert!(plan.svg.contains("</svg>"));

    let plan_again = nest_parts(&parts, stock);
    assert_eq!(plan, plan_again);
}

#[test]
fn kerf_exact_fit_and_margin_bounds() {
    let stock = SheetStock {
        width_mm: 100.0,
        height_mm: 60.0,
        margin_mm: 5.0,
        kerf_mm: 2.0,
    };
    let parts = vec![NestPart {
        id: "tile".to_owned(),
        width_mm: 44.0,
        height_mm: 50.0,
        quantity: 2,
        allow_rotate_90: false,
    }];
    let plan = nest_parts(&parts, stock);
    assert_eq!(plan.sheet_count, 1);
    assert!(plan.unplaced.is_empty());
    assert_eq!(verify_nest_plan(&plan, stock), Ok(()));

    let xs: Vec<f64> = {
        let mut v: Vec<f64> = plan.placements.iter().map(|p| p.x_mm).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    assert_close(xs[0], 5.0, 1e-6);
    assert_close(xs[1], 51.0, 1e-6);
    let gap = xs[1] - (xs[0] + 44.0);
    assert_close(gap, 2.0, 1e-6);
}

#[test]
fn rotation_allows_fit_and_oversized_goes_unplaced() {
    let stock = SheetStock {
        width_mm: 120.0,
        height_mm: 220.0,
        margin_mm: 5.0,
        kerf_mm: 1.0,
    };
    let no_rot = nest_parts(
        &[NestPart {
            id: "strip".to_owned(),
            width_mm: 200.0,
            height_mm: 80.0,
            quantity: 1,
            allow_rotate_90: false,
        }],
        stock,
    );
    assert_eq!(no_rot.sheet_count, 0);
    assert_eq!(no_rot.unplaced, vec!["strip".to_owned()]);

    let with_rot = nest_parts(
        &[NestPart {
            id: "strip".to_owned(),
            width_mm: 200.0,
            height_mm: 80.0,
            quantity: 1,
            allow_rotate_90: true,
        }],
        stock,
    );
    assert_eq!(with_rot.sheet_count, 1);
    assert!(with_rot.unplaced.is_empty());
    assert!(with_rot.placements[0].rotated_90);
    assert_close(with_rot.placements[0].width_mm, 80.0, 1e-6);
    assert_close(with_rot.placements[0].height_mm, 200.0, 1e-6);
    assert!(with_rot.svg.contains("strip R"));
    assert_eq!(verify_nest_plan(&with_rot, stock), Ok(()));
}

#[test]
fn svg_escapes_special_xml_characters_in_ids() {
    let stock = SheetStock {
        width_mm: 200.0,
        height_mm: 200.0,
        margin_mm: 10.0,
        kerf_mm: 1.0,
    };
    let plan = nest_parts(
        &[NestPart {
            id: "A&B<1>".to_owned(),
            width_mm: 50.0,
            height_mm: 50.0,
            quantity: 1,
            allow_rotate_90: false,
        }],
        stock,
    );
    assert!(plan.svg.contains("A&amp;B&lt;1&gt;"));
    assert!(!plan.svg.contains("A&B<1>"));
}

#[test]
fn exact_bend_allowance_and_deduction_90_45_120() {
    let t = 2.0;
    let r = 2.0;
    let k = 0.44;

    for angle in [45.0_f64, 90.0_f64, 120.0_f64] {
        let expected_ba = (PI / 180.0) * angle * (r + k * t);
        let expected_ossb = (r + t) * ((PI / 180.0) * (angle * 0.5)).tan();
        let expected_bd = 2.0 * expected_ossb - expected_ba;

        assert_close(bend_allowance_mm(angle, r, k, t), expected_ba, 1e-9);
        assert_close(outside_setback_mm(angle, r, t), expected_ossb, 1e-9);
        assert_close(bend_deduction_mm(angle, r, k, t), expected_bd, 1e-9);
    }

    assert_close(bend_allowance_mm(90.0, 2.0, 0.44, 2.0), 4.523_893_4, 1e-6);
    assert_close(bend_deduction_mm(90.0, 2.0, 0.44, 2.0), 3.476_106_6, 1e-6);
}

#[test]
fn symmetric_l_bracket_unfold_and_z_channel_dxf_layers() {
    let l_part = SheetMetalPart {
        name: "l_bracket".to_owned(),
        thickness_mm: 2.0,
        material: "5052-H32".to_owned(),
        legs: vec![
            SheetLeg {
                name: "leg_a".to_owned(),
                length_mm: 50.0,
                width_mm: 80.0,
            },
            SheetLeg {
                name: "leg_b".to_owned(),
                length_mm: 50.0,
                width_mm: 80.0,
            },
        ],
        bends: vec![BendSpec {
            name: "b1".to_owned(),
            angle_deg: 90.0,
            inner_radius_mm: 2.0,
            direction: BendDirection::Up,
            k_factor: 0.44,
        }],
        holes: vec![FlatHole {
            x_mm: 20.0,
            y_mm: 40.0,
            diameter_mm: 6.0,
        }],
    };
    let l_flat = unfold_sheet_metal(&l_part).unwrap();
    let expected_bd = bend_deduction_mm(90.0, 2.0, 0.44, 2.0);
    assert_close(l_flat.bends_json.flat_length_mm, 100.0 - expected_bd, 1e-6);
    assert_close(l_flat.bends_json.flat_width_mm, 80.0, 1e-6);
    assert_close(
        l_flat.bends_json.bends[0].x_mm,
        l_flat.bends_json.flat_length_mm * 0.5,
        1e-6,
    );
    assert!(l_flat.bends_json.warnings.is_empty());

    let z_part = SheetMetalPart {
        name: "z_channel".to_owned(),
        thickness_mm: 2.0,
        material: "304-SS".to_owned(),
        legs: vec![
            SheetLeg {
                name: "tab_left".to_owned(),
                length_mm: 30.0,
                width_mm: 100.0,
            },
            SheetLeg {
                name: "web".to_owned(),
                length_mm: 60.0,
                width_mm: 100.0,
            },
            SheetLeg {
                name: "tab_right".to_owned(),
                length_mm: 30.0,
                width_mm: 100.0,
            },
        ],
        bends: vec![
            BendSpec {
                name: "crease_up".to_owned(),
                angle_deg: 90.0,
                inner_radius_mm: 2.0,
                direction: BendDirection::Up,
                k_factor: 0.44,
            },
            BendSpec {
                name: "crease_down".to_owned(),
                angle_deg: 90.0,
                inner_radius_mm: 2.0,
                direction: BendDirection::Down,
                k_factor: 0.44,
            },
        ],
        holes: vec![FlatHole {
            x_mm: 12.0,
            y_mm: 50.0,
            diameter_mm: 8.0,
        }],
    };
    let z_flat = unfold_sheet_metal(&z_part).unwrap();
    assert_close(
        z_flat.bends_json.flat_length_mm,
        120.0 - 2.0 * expected_bd,
        1e-6,
    );
    assert_eq!(z_flat.bends_json.bend_count, 2);
    assert!(z_flat.dxf.contains("OUTER_CONTOUR"));
    assert!(z_flat.dxf.contains("CUTOUTS"));
    assert!(z_flat.dxf.contains("BEND_UP"));
    assert!(z_flat.dxf.contains("DASHED"));
    assert!(z_flat.dxf.contains("BEND_DOWN"));
    assert!(z_flat.dxf.contains("DASHDOT"));
    assert!(z_flat.dxf.contains("CIRCLE"));
    assert!(z_flat.dxf.ends_with("EOF"));

    let roundtrip: BendsJson = serde_json::from_str(&z_flat.bends_json_text).unwrap();
    assert_eq!(roundtrip.part_name, z_flat.bends_json.part_name);
    assert_eq!(roundtrip.material, z_flat.bends_json.material);
    assert_close(
        roundtrip.thickness_mm,
        z_flat.bends_json.thickness_mm,
        1e-12,
    );
    assert_close(
        roundtrip.flat_length_mm,
        z_flat.bends_json.flat_length_mm,
        1e-12,
    );
    assert_close(
        roundtrip.flat_width_mm,
        z_flat.bends_json.flat_width_mm,
        1e-12,
    );
    assert_eq!(roundtrip.bend_count, z_flat.bends_json.bend_count);
    assert_eq!(roundtrip.bends[0].direction, BendDirection::Up);
    assert_eq!(roundtrip.bends[1].direction, BendDirection::Down);
    assert_close(
        roundtrip.bends[0].bend_allowance_mm,
        z_flat.bends_json.bends[0].bend_allowance_mm,
        1e-12,
    );
    assert_close(
        roundtrip.bends[0].outside_setback_mm,
        z_flat.bends_json.bends[0].outside_setback_mm,
        1e-12,
    );
}

#[test]
fn hole_clearance_and_relief_notch_warnings_and_validation() {
    let part = SheetMetalPart {
        name: "stepped_tab".to_owned(),
        thickness_mm: 3.0,
        material: "A36".to_owned(),
        legs: vec![
            SheetLeg {
                name: "wide_leg".to_owned(),
                length_mm: 40.0,
                width_mm: 120.0,
            },
            SheetLeg {
                name: "narrow_leg".to_owned(),
                length_mm: 40.0,
                width_mm: 70.0,
            },
        ],
        bends: vec![BendSpec {
            name: "step_bend".to_owned(),
            angle_deg: 90.0,
            inner_radius_mm: 2.0,
            direction: BendDirection::Up,
            k_factor: 0.42,
        }],
        holes: vec![FlatHole {
            x_mm: 36.0,
            y_mm: 60.0,
            diameter_mm: 10.0,
        }],
    };
    let flat = unfold_sheet_metal(&part).unwrap();
    let codes: Vec<&str> = flat
        .bends_json
        .warnings
        .iter()
        .map(|w| w.code.as_str())
        .collect();
    assert!(
        codes.contains(&"HOLE_NEAR_BEND"),
        "warnings: {:?}",
        flat.bends_json.warnings
    );
    assert!(
        codes.contains(&"BEND_RELIEF_NEEDED"),
        "warnings: {:?}",
        flat.bends_json.warnings
    );
    assert!(
        codes.contains(&"SMALL_BEND_RADIUS"),
        "warnings: {:?}",
        flat.bends_json.warnings
    );
    assert_eq!(flat.bends_json.bends[0].relief_notch_mm, Some(5.0));

    let bad = SheetMetalPart {
        bends: Vec::new(),
        ..part
    };
    assert_eq!(
        unfold_sheet_metal(&bad),
        Err(FlatPatternError::BendCountMismatch {
            legs: 2,
            expected: 1,
            got: 0
        })
    );
}
