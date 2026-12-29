use arc_sys::fs::{Fs, MemFs};
use arc_kernel::units::Dims;

use crate::ecad::pcb::tests_fixture::{approx_eq, check, check_eq, flight_controller_board, trace};
use crate::ecad::pcb::{
    BendMode, BoardConstruction, FlexLayer, FlexLayerKind, FlexZone,
    IPC2223_MIN_STATIC_BEND_RATIO, LayerClass, Point2D, RigidFlexStackup, Via, ViolationKind,
    amps_quantity, check_bend_radius, check_dims, check_drc, copper_oz_to_mm, copper_oz_to_um,
    emit_copper_gerber, emit_excellon, emit_fab_bundle, emit_kicad_pcb, emit_outline_gerber,
    ipc2221_max_current_a, ipc2221_min_clearance_mm, ipc2221_min_trace_width_mm,
    ipc2223_min_bend_radius_mm, microstrip_z0_ohm, microstrip_zdiff_ohm, mm_quantity,
    quantity_to_mm, round_scaled_i64, stripline_z0_ohm, stripline_zdiff_ohm, temp_rise_quantity,
    um_quantity, volts_quantity,
};

#[test]
fn ipc2221_physics_and_impedance_calculations() -> Result<(), Box<dyn std::error::Error>> {
    check(approx_eq(copper_oz_to_um(1.0)?, 34.798, 1e-3), "1oz copper um")?;
    check(approx_eq(copper_oz_to_mm(2.0)?, 0.069596, 1e-5), "2oz copper mm")?;

    let w_ext_2oz = ipc2221_min_trace_width_mm(6.0, 2.0, 20.0, false)?;
    check(approx_eq(w_ext_2oz, 1.1743, 1e-3), "6A 2oz 20C ext width")?;
    let i_back = ipc2221_max_current_a(w_ext_2oz, 2.0, 20.0, false)?;
    check(approx_eq(i_back, 6.0, 1e-6), "IPC-2221 current roundtrip")?;

    let w_int = ipc2221_min_trace_width_mm(3.2, 1.0, 20.0, true)?;
    let w_ext = ipc2221_min_trace_width_mm(3.2, 1.0, 20.0, false)?;
    check(w_int > w_ext, "internal trace wider than external")?;

    check(
        approx_eq(ipc2221_min_clearance_mm(28.0, LayerClass::ExternalUncoated)?, 0.10, 1e-9),
        "28V ext uncoated",
    )?;
    check(
        approx_eq(ipc2221_min_clearance_mm(28.0, LayerClass::Internal)?, 0.05, 1e-9),
        "28V internal",
    )?;
    check(
        approx_eq(ipc2221_min_clearance_mm(48.0, LayerClass::ExternalUncoated)?, 0.60, 1e-9),
        "48V ext uncoated",
    )?;
    check(
        approx_eq(ipc2221_min_clearance_mm(48.0, LayerClass::ExternalConformal)?, 0.13, 1e-9),
        "48V ext conformal",
    )?;

    let z0_ms = microstrip_z0_ohm(0.28, 0.035, 0.18, 4.2)?;
    check(z0_ms > 45.0 && z0_ms < 62.0, "microstrip Z0 range")?;
    let zd_ms = microstrip_zdiff_ohm(0.20, 0.035, 0.18, 0.15, 4.2)?;
    check(zd_ms > 70.0 && zd_ms < 120.0, "microstrip Zdiff range")?;

    let z0_sl = stripline_z0_ohm(0.18, 0.035, 0.45, 4.2)?;
    check(z0_sl > 40.0 && z0_sl < 70.0, "stripline Z0 range")?;
    let zd_sl = stripline_zdiff_ohm(0.18, 0.035, 0.45, 0.18, 4.2)?;
    check(zd_sl > 60.0 && zd_sl < 120.0, "stripline Zdiff range")?;

    let q_mm = mm_quantity(1.5)?;
    check(approx_eq(quantity_to_mm(q_mm)?, 1.5, 1e-12), "mm quantity roundtrip")?;
    check_eq(check_dims(um_quantity(34.798)?, Dims::LENGTH)?.dims, Dims::LENGTH, "um dims")?;
    check_eq(check_dims(amps_quantity(6.0)?, Dims::CURRENT)?.dims, Dims::CURRENT, "amps dims")?;
    check_eq(check_dims(volts_quantity(28.0)?, Dims::VOLTAGE)?.dims, Dims::VOLTAGE, "volts dims")?;
    check_eq(
        check_dims(temp_rise_quantity(20.0)?, Dims::TEMPERATURE)?.dims,
        Dims::TEMPERATURE,
        "temp rise dims",
    )?;
    check(ipc2221_min_trace_width_mm(-1.0, 1.0, 10.0, false).is_err(), "reject negative current")?;
    check(ipc2221_min_clearance_mm(-5.0, LayerClass::Internal).is_err(), "reject negative voltage")?;
    Ok(())
}

#[test]
fn flight_controller_valid_drc_is_clean() -> Result<(), Box<dyn std::error::Error>> {
    let board = flight_controller_board()?;
    let report = check_drc(&board)?;
    check(report.is_clean(), &format!("unexpected violations: {:?}", report.violations))?;
    Ok(())
}

#[test]
fn flight_controller_drc_catches_all_deliberate_faults() -> Result<(), Box<dyn std::error::Error>> {
    let mut board = flight_controller_board()?;
    board.traces.push(trace("SPI_SCK", "F.Cu", 12.0, 10.7, 20.0, 10.7, 0.20));
    let clearance_report = check_drc(&board)?;
    check(clearance_report.count_by_kind(ViolationKind::Clearance) >= 1, "clearance fault")?;
    let cl_hit = clearance_report
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::Clearance)
        .ok_or("missing clearance violation")?;
    check_eq(cl_hit.norm_ref.clause.as_deref(), Some("Table-6-1"), "clearance norm clause")?;

    let mut ring_board = flight_controller_board()?;
    ring_board.vias.push(Via {
        net: "GND".to_owned(),
        position: Point2D::new(50.0, 50.0),
        pad_diameter_mm: 0.36,
        drill_mm: 0.30,
        start_layer: "F.Cu".to_owned(),
        end_layer: "B.Cu".to_owned(),
    });
    let ring_report = check_drc(&ring_board)?;
    check_eq(ring_report.count_by_kind(ViolationKind::AnnularRing), 1, "annular ring fault")?;

    let mut width_board = flight_controller_board()?;
    if let Some(t) = width_board.traces.iter_mut().find(|t| t.net == "VIN_28V") {
        t.width_mm = 0.40;
    }
    let width_report = check_drc(&width_board)?;
    check_eq(width_report.count_by_kind(ViolationKind::CurrentCapacity), 1, "current width fault")?;

    let mut skew_board = flight_controller_board()?;
    if let Some(t) = skew_board.traces.iter_mut().find(|t| t.net == "CAN_N") {
        t.end = Point2D::new(66.0, 30.0);
    }
    let skew_report = check_drc(&skew_board)?;
    check_eq(skew_report.count_by_kind(ViolationKind::DiffPairSkew), 1, "diff pair skew fault")?;

    let mut unrouted_board = flight_controller_board()?;
    unrouted_board.traces.retain(|t| t.net != "SPI_MOSI");
    let unrouted_report = check_drc(&unrouted_board)?;
    check_eq(unrouted_report.count_by_kind(ViolationKind::UnroutedNet), 1, "unrouted net fault")?;

    let mut edge_board = flight_controller_board()?;
    edge_board.traces.push(trace("SPI_SCK", "F.Cu", 0.3, 20.0, 0.3, 30.0, 0.20));
    let edge_report = check_drc(&edge_board)?;
    check(edge_report.count_by_kind(ViolationKind::EdgeKeepout) >= 1, "edge keepout fault")?;
    Ok(())
}

#[test]
fn gerber_excellon_kicad_and_bundle_are_deterministic() -> Result<(), Box<dyn std::error::Error>> {
    let board = flight_controller_board()?;
    let fcu = emit_copper_gerber(&board, "F.Cu")?;
    check(fcu.contains("%FSLAX46Y46*%"), "gerber format spec")?;
    check(fcu.contains("%MOMM*%"), "gerber mm unit")?;
    check(fcu.contains("%ADD10C,"), "gerber aperture def")?;
    check(fcu.contains("D01*"), "gerber draw")?;
    check(fcu.contains("D02*"), "gerber move")?;
    check(fcu.contains("D03*"), "gerber flash")?;
    check(fcu.ends_with("M02*\n"), "gerber eof")?;

    let outline = emit_outline_gerber(&board)?;
    check(outline.contains("X80000000Y60000000D01*"), "outline corner")?;

    let drl = emit_excellon(&board)?;
    check(drl.starts_with("M48\nMETRIC,TZ\n"), "excellon header")?;
    check(drl.contains("T01C0.3000\n"), "excellon via tool")?;
    check(drl.contains("C3.2000\n"), "excellon m3 tool")?;
    check(drl.ends_with("M30\n"), "excellon eof")?;

    let kicad = emit_kicad_pcb(&board)?;
    check(kicad.contains("(generator \"arc-pcb\")"), "kicad generator")?;
    check(kicad.contains("(generator_version \"0.1.0\")"), "kicad version")?;
    check(kicad.contains("(footprint \"LQFP-100\""), "kicad mcu footprint")?;
    check(kicad.contains("(net "), "kicad net entry")?;

    let mut fs_a = MemFs::new();
    let manifest_a = emit_fab_bundle(&board, "fab/fc", &mut fs_a)?;
    check_eq(manifest_a.version.as_str(), "0.1.0", "manifest version")?;
    check_eq(manifest_a.files.len(), 7, "manifest file count")?;
    check(fs_a.exists("fab/fc/F.Cu.gbr")?, "F.Cu.gbr exists")?;
    check(fs_a.exists("fab/fc/drill.drl")?, "drill.drl exists")?;
    check(fs_a.exists("fab/fc/edge_cuts.gbr")?, "edge_cuts.gbr exists")?;
    check(fs_a.exists("fab/fc/stm32h7_flight_controller.kicad_pcb")?, "kicad exists")?;

    let mut reversed = board.clone();
    reversed.components.reverse();
    reversed.traces.reverse();
    reversed.vias.reverse();
    let mut fs_b = MemFs::new();
    let manifest_b = emit_fab_bundle(&reversed, "fab/fc", &mut fs_b)?;
    check_eq(
        manifest_a.bundle_digest_hex,
        manifest_b.bundle_digest_hex,
        "digest order independence",
    )?;

    check_eq(round_scaled_i64(0.25456, 10_000.0)?, 2546, "round half up")?;
    check_eq(round_scaled_i64(-4.0, 1_000_000.0)?, -4_000_000, "negative coord")?;
    check(round_scaled_i64(1e12, 1_000_000.0).is_err(), "overflow rejected")?;
    Ok(())
}

#[test]
fn humanoid_finger_flex_pcb_ipc2223_bend_radius() -> Result<(), Box<dyn std::error::Error>> {
    let flex_layers = vec![
        FlexLayer {
            name: "Coverlay_Top".to_owned(),
            kind: FlexLayerKind::PolyimideCoverlay,
            thickness_mm: 0.025,
        },
        FlexLayer {
            name: "Cu_Top".to_owned(),
            kind: FlexLayerKind::Copper,
            thickness_mm: 0.018,
        },
        FlexLayer {
            name: "PI_Core".to_owned(),
            kind: FlexLayerKind::PolyimideCore,
            thickness_mm: 0.050,
        },
        FlexLayer {
            name: "Cu_Bot".to_owned(),
            kind: FlexLayerKind::Copper,
            thickness_mm: 0.018,
        },
        FlexLayer {
            name: "Coverlay_Bot".to_owned(),
            kind: FlexLayerKind::PolyimideCoverlay,
            thickness_mm: 0.025,
        },
        FlexLayer {
            name: "Pad_Stiffener".to_owned(),
            kind: FlexLayerKind::Stiffener,
            thickness_mm: 0.200,
        },
    ];
    let t_flex = 0.136;
    let valid_zone = FlexZone {
        name: "PIP_Joint_Flex".to_owned(),
        construction: BoardConstruction::RigidFlex,
        bend_mode: BendMode::Static,
        bend_radius_mm: 1.50,
        flex_thickness_mm: t_flex,
        copper_layers_in_bend: 2,
        min_stiffener_keepout_mm: 1.0,
        position: Point2D::new(12.0, 4.0),
    };
    let tight_zone = FlexZone {
        name: "DIP_Joint_Flex".to_owned(),
        construction: BoardConstruction::Flex,
        bend_mode: BendMode::Static,
        bend_radius_mm: 0.80,
        flex_thickness_mm: t_flex,
        copper_layers_in_bend: 2,
        min_stiffener_keepout_mm: 1.0,
        position: Point2D::new(28.0, 4.0),
    };
    let stackup = RigidFlexStackup::new_flex(
        "humanoid_index_tactile_flex",
        flex_layers,
        vec![valid_zone.clone(), tight_zone.clone()],
    );
    check(approx_eq(stackup.total_flex_thickness_mm(), t_flex, 1e-9), "flex thickness excludes stiffener")?;
    check(approx_eq(stackup.total_stiffened_thickness_mm(), t_flex + 0.200, 1e-9), "stiffened thickness")?;

    let min_static = ipc2223_min_bend_radius_mm(t_flex, BendMode::Static, 2)?;
    check(approx_eq(min_static, IPC2223_MIN_STATIC_BEND_RATIO * t_flex, 1e-9), "10x static IPC-2223")?;
    let min_dyn = ipc2223_min_bend_radius_mm(t_flex, BendMode::Dynamic, 2)?;
    check(min_dyn > min_static, "dynamic stricter than static")?;
    let min_multi = ipc2223_min_bend_radius_mm(t_flex, BendMode::Static, 4)?;
    check(min_multi > min_static, "multilayer stricter than 2-layer")?;

    let ok_res = check_bend_radius(&valid_zone)?;
    check(ok_res.passed, "1.5mm bend passes 1.36mm min")?;
    check_eq(ok_res.norm_ref.clause.as_deref(), Some("5.2.3"), "IPC-2223 norm clause")?;

    let bad_res = check_bend_radius(&tight_zone)?;
    check(!bad_res.passed, "0.8mm bend fails 1.36mm min")?;

    let violations = stackup.check_flex_drc()?;
    check_eq(violations.len(), 1, "one flex DRC violation")?;
    let first = violations.first().ok_or("missing flex violation")?;
    check_eq(first.kind, ViolationKind::BendRadius, "BendRadius kind")?;
    check_eq(first.net_a.as_str(), "DIP_Joint_Flex", "tight zone flagged")?;
    check(ipc2223_min_bend_radius_mm(0.0, BendMode::Static, 1).is_err(), "reject zero thickness")?;
    check(ipc2223_min_bend_radius_mm(0.1, BendMode::Static, 0).is_err(), "reject zero copper layers")?;
    Ok(())
}

#[test]
fn pad_clearance_uses_strictest_shared_layer_regardless_of_order() -> Result<(), Box<dyn std::error::Error>> {
    let mut board = flight_controller_board()?;
    board.components.clear();
    board.traces.clear();
    board.vias.clear();
    board.diff_pairs.clear();
    board.nets.clear();
    board.nets.push(crate::ecad::pcb::Net {
        name: "HV_48V".to_owned(),
        peak_voltage_v: 48.0,
        max_current_a: 0.0,
        temp_rise_c: 10.0,
        min_width_override_mm: None,
    });
    board.nets.push(crate::ecad::pcb::Net {
        name: "GND_REF".to_owned(),
        peak_voltage_v: 0.0,
        max_current_a: 0.0,
        temp_rise_c: 10.0,
        min_width_override_mm: None,
    });
    board.components.push(crate::ecad::pcb::Component {
        reference: "J1".to_owned(),
        value: "HDR".to_owned(),
        footprint: "THT".to_owned(),
        position: Point2D::new(20.0, 20.0),
        rotation_deg: 0.0,
        layer: "F.Cu".to_owned(),
        pads: vec![
            crate::ecad::pcb::Pad {
                number: "1".to_owned(),
                net: Some("HV_48V".to_owned()),
                position: Point2D::new(20.0, 20.0),
                layers: vec!["In1.GND".to_owned(), "F.Cu".to_owned()],
                shape: crate::ecad::pcb::PadShape::Circle { diameter_mm: 1.0 },
                drill_mm: None,
            },
            crate::ecad::pcb::Pad {
                number: "2".to_owned(),
                net: Some("GND_REF".to_owned()),
                position: Point2D::new(21.3, 20.0),
                layers: vec!["In1.GND".to_owned(), "F.Cu".to_owned()],
                shape: crate::ecad::pcb::PadShape::Circle { diameter_mm: 1.0 },
                drill_mm: None,
            },
        ],
    });
    let report = check_drc(&board)?;
    check_eq(report.count_by_kind(ViolationKind::Clearance), 1, "external 48V clearance caught")?;
    let hit = report
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::Clearance)
        .ok_or("missing clearance violation")?;
    check_eq(hit.layer.as_str(), "F.Cu", "strictest shared layer selected")?;
    check(approx_eq(hit.required_mm, 0.60, 1e-9), "48V external uncoated clearance 0.60mm")?;
    Ok(())
}
