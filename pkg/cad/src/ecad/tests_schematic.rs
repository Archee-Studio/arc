use arc_sys::fs::{Fs, MemFs};

use crate::ecad::schematic::kicad::{emit_kicad_sch, write_kicad_sch};
use crate::ecad::spice::mna::solve_dc_op;
use crate::ecad::schematic::{
    ErcKind, HierarchicalSheet, NetLabel, Pin, PinDirection, PowerRail, SchPoint, Schematic,
    SheetPin, Symbol, Wire, run_erc, to_pcb_netlist, to_spice_netlist,
};
use crate::ecad::spice::emit_spice;

fn check(cond: bool, msg: &str) -> Result<(), Box<dyn std::error::Error>> {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn check_eq<T: PartialEq + core::fmt::Debug>(
    actual: T,
    expected: T,
    msg: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{msg}: expected {expected:?}, got {actual:?}").into())
    }
}

fn pin(number: &str, name: &str, direction: PinDirection, x: f64, y: f64) -> Pin {
    Pin {
        number: number.to_owned(),
        name: name.to_owned(),
        direction,
        offset: SchPoint::new(x, y),
        rotation_deg: 0.0,
        no_connect: false,
    }
}

fn two_pin_sym(
    ref_des: &str,
    lib_id: &str,
    value: &str,
    footprint: &str,
    x: f64,
    y: f64,
    sheet_path: &str,
) -> Symbol {
    Symbol {
        ref_des: ref_des.to_owned(),
        lib_id: lib_id.to_owned(),
        value: value.to_owned(),
        footprint: footprint.to_owned(),
        position: SchPoint::new(x, y),
        rotation_deg: 0.0,
        pins: vec![
            pin("1", "1", PinDirection::Passive, 0.0, -5.0),
            pin("2", "2", PinDirection::Passive, 0.0, 5.0),
        ],
        sheet_path: sheet_path.to_owned(),
        power_rating_w: Some(0.25),
        diode_model: None,
        diode_vf_v: None,
    }
}

fn valid_power_sense_schematic() -> Schematic {
    let mut sch = Schematic::new("FC-STM32H7 Power Divider Schematic");
    sch.symbols.push(Symbol {
        ref_des: "U1".to_owned(),
        lib_id: "Regulator_Switching:TPS54302".to_owned(),
        value: "TPS54302".to_owned(),
        footprint: "Package_TO_SOT_SMD:SOT-23-6".to_owned(),
        position: SchPoint::new(20.0, 20.0),
        rotation_deg: 0.0,
        pins: vec![
            pin("1", "VIN", PinDirection::PowerIn, 0.0, -5.0),
            pin("2", "VOUT", PinDirection::PowerOut, 10.0, 0.0),
            pin("3", "GND", PinDirection::PowerIn, 0.0, 5.0),
            pin("4", "TX", PinDirection::Output, 10.0, 5.0),
        ],
        sheet_path: "/".to_owned(),
        power_rating_w: None,
        diode_model: None,
        diode_vf_v: None,
    });
    sch.symbols.push(Symbol {
        ref_des: "U2".to_owned(),
        lib_id: "MCU_ST_STM32H7:STM32H743".to_owned(),
        value: "STM32H743".to_owned(),
        footprint: "Package_QFP:LQFP-100".to_owned(),
        position: SchPoint::new(60.0, 20.0),
        rotation_deg: 0.0,
        pins: vec![
            pin("1", "VDD", PinDirection::PowerIn, 0.0, -5.0),
            pin("2", "GND", PinDirection::PowerIn, 0.0, 5.0),
            pin("3", "RX", PinDirection::Input, -10.0, 5.0),
        ],
        sheet_path: "/".to_owned(),
        power_rating_w: None,
        diode_model: None,
        diode_vf_v: None,
    });
    sch.power_rails.push(PowerRail {
        name: "+28V".to_owned(),
        voltage_v: 28.0,
        position: SchPoint::new(20.0, 15.0),
        sheet_path: "/".to_owned(),
        is_ground: false,
        is_driven: true,
    });
    sch.power_rails.push(PowerRail {
        name: "+3V3".to_owned(),
        voltage_v: 3.3,
        position: SchPoint::new(30.0, 20.0),
        sheet_path: "/".to_owned(),
        is_ground: false,
        is_driven: false,
    });
    sch.power_rails.push(PowerRail {
        name: "GND".to_owned(),
        voltage_v: 0.0,
        position: SchPoint::new(20.0, 25.0),
        sheet_path: "/".to_owned(),
        is_ground: true,
        is_driven: false,
    });
    sch.power_rails.push(PowerRail {
        name: "+3V3".to_owned(),
        voltage_v: 3.3,
        position: SchPoint::new(60.0, 15.0),
        sheet_path: "/".to_owned(),
        is_ground: false,
        is_driven: false,
    });
    sch.power_rails.push(PowerRail {
        name: "GND".to_owned(),
        voltage_v: 0.0,
        position: SchPoint::new(60.0, 25.0),
        sheet_path: "/".to_owned(),
        is_ground: true,
        is_driven: false,
    });
    sch.wires.push(Wire {
        start: SchPoint::new(30.0, 25.0),
        end: SchPoint::new(50.0, 25.0),
        sheet_path: "/".to_owned(),
    });
    sch.net_labels.push(NetLabel {
        name: "UART_TX".to_owned(),
        position: SchPoint::new(40.0, 25.0),
        is_global: false,
        sheet_path: "/".to_owned(),
    });
    sch.sheets.push(HierarchicalSheet {
        name: "sensors".to_owned(),
        filename: "sensors.kicad_sch".to_owned(),
        parent_path: "/".to_owned(),
        position: SchPoint::new(90.0, 10.0),
        width_mm: 20.0,
        height_mm: 15.0,
        sheet_pins: vec![SheetPin {
            name: "UART_TX".to_owned(),
            direction: PinDirection::Input,
            position: SchPoint::new(90.0, 15.0),
        }],
    });
    sch.symbols.push(Symbol {
        ref_des: "U3".to_owned(),
        lib_id: "Sensor:ICM42688P".to_owned(),
        value: "ICM42688P".to_owned(),
        footprint: "Package_LGA:LGA-14".to_owned(),
        position: SchPoint::new(100.0, 40.0),
        rotation_deg: 0.0,
        pins: vec![pin("1", "SDI", PinDirection::Bidirectional, 0.0, 0.0)],
        sheet_path: "/sensors/".to_owned(),
        power_rating_w: None,
        diode_model: None,
        diode_vf_v: None,
    });
    sch.net_labels.push(NetLabel {
        name: "UART_TX".to_owned(),
        position: SchPoint::new(100.0, 40.0),
        is_global: false,
        sheet_path: "/sensors/".to_owned(),
    });
    sch.wires.push(Wire {
        start: SchPoint::new(40.0, 25.0),
        end: SchPoint::new(40.0, 15.0),
        sheet_path: "/".to_owned(),
    });
    sch.wires.push(Wire {
        start: SchPoint::new(40.0, 15.0),
        end: SchPoint::new(90.0, 15.0),
        sheet_path: "/".to_owned(),
    });
    sch
}

#[test]
fn valid_schematic_passes_erc_and_emits_kicad_sch() -> Result<(), Box<dyn std::error::Error>> {
    let sch = valid_power_sense_schematic();
    let report = run_erc(&sch)?;
    check(report.is_clean(), &format!("unexpected ERC: {:?}", report.violations))?;
    check(report.net_count >= 3, "expected at least 3 resolved nets")?;

    let kicad = emit_kicad_sch(&sch)?;
    check(kicad.starts_with("(kicad_sch (version 20231120)"), "kicad header")?;
    check(kicad.contains("(lib_symbols"), "lib_symbols block")?;
    check(kicad.contains("(pin power_in line"), "power_in pin direction")?;
    check(kicad.contains("(pin power_out line"), "power_out pin direction")?;
    check(kicad.contains("(pin bidirectional line"), "bidirectional pin direction")?;
    check(kicad.contains("(wire (pts "), "wire emitted")?;
    check(kicad.contains("(label \"UART_TX\""), "local label emitted")?;
    check(kicad.contains("(sheet "), "hierarchical sheet emitted")?;
    check(kicad.contains("STM32H743"), "MCU value emitted")?;

    let open_parens = kicad.chars().filter(|&c| c == '(').count();
    let close_parens = kicad.chars().filter(|&c| c == ')').count();
    check_eq(open_parens, close_parens, "balanced s-expression parens")?;

    let mut fs = MemFs::new();
    let digest = write_kicad_sch(&mut fs, "sch/fc.kicad_sch", &sch)?;
    let stored = fs.read("sch/fc.kicad_sch")?;
    check_eq(stored.as_slice(), kicad.as_bytes(), "atomic kicad_sch bytes")?;
    check_eq(digest, *blake3::hash(&stored).as_bytes(), "kicad_sch blake3 digest")?;

    let pcb_nl = to_pcb_netlist(&sch)?;
    let pcb_nets = pcb_nl.to_pcb_nets();
    let v28 = pcb_nets
        .iter()
        .find(|n| n.name == "+28V")
        .ok_or("missing +28V in PCB netlist")?;
    check((v28.peak_voltage_v - 28.0).abs() < 1e-9, "28V rail voltage carried to PCB")?;
    Ok(())
}

#[test]
fn erc_catches_all_five_fault_classes() -> Result<(), Box<dyn std::error::Error>> {
    let mut sch = Schematic::new("ERC Fault Matrix");
    sch.symbols.push(Symbol {
        ref_des: "U1".to_owned(),
        lib_id: "Logic:DRV".to_owned(),
        value: "DRV_A".to_owned(),
        footprint: "SOIC-8".to_owned(),
        position: SchPoint::new(10.0, 10.0),
        rotation_deg: 0.0,
        pins: vec![
            pin("1", "OUT", PinDirection::Output, 5.0, 0.0),
            pin("2", "NC_PIN", PinDirection::Input, -5.0, 0.0),
            pin("3", "VDD", PinDirection::PowerIn, 0.0, -5.0),
            pin("4", "STUB", PinDirection::Input, 0.0, 5.0),
        ],
        sheet_path: "/".to_owned(),
        power_rating_w: None,
        diode_model: None,
        diode_vf_v: None,
    });
    sch.symbols.push(Symbol {
        ref_des: "U1".to_owned(),
        lib_id: "Logic:DRV".to_owned(),
        value: "DRV_B".to_owned(),
        footprint: "SOIC-8".to_owned(),
        position: SchPoint::new(30.0, 10.0),
        rotation_deg: 0.0,
        pins: vec![pin("1", "OUT", PinDirection::Output, -5.0, 0.0)],
        sheet_path: "/".to_owned(),
        power_rating_w: None,
        diode_model: None,
        diode_vf_v: None,
    });
    sch.wires.push(Wire {
        start: SchPoint::new(15.0, 10.0),
        end: SchPoint::new(25.0, 10.0),
        sheet_path: "/".to_owned(),
    });
    sch.power_rails.push(PowerRail {
        name: "+5V".to_owned(),
        voltage_v: 5.0,
        position: SchPoint::new(10.0, 5.0),
        sheet_path: "/".to_owned(),
        is_ground: false,
        is_driven: false,
    });
    sch.wires.push(Wire {
        start: SchPoint::new(10.0, 15.0),
        end: SchPoint::new(10.0, 25.0),
        sheet_path: "/".to_owned(),
    });

    let report = run_erc(&sch)?;
    check(!report.is_clean(), "faulty schematic must fail ERC")?;
    check_eq(report.count_by_kind(ErcKind::DuplicateRefDes), 1, "duplicate refdes")?;
    check_eq(report.count_by_kind(ErcKind::UnconnectedPin), 1, "unconnected pin")?;
    check_eq(report.count_by_kind(ErcKind::OutputToOutputShort), 1, "output short")?;
    check_eq(report.count_by_kind(ErcKind::MissingPowerRailDriver), 1, "missing power driver")?;
    check_eq(report.count_by_kind(ErcKind::FloatingNet), 1, "floating net")?;
    Ok(())
}

#[test]
fn schematic_bridges_cleanly_to_spice_and_mna() -> Result<(), Box<dyn std::error::Error>> {
    let mut sch = Schematic::new("Divider Bridge Test");
    sch.symbols.push(two_pin_sym("V1", "Device:V", "10V", "NONE", 0.0, 10.0, "/"));
    sch.symbols.push(two_pin_sym("R1", "Device:R", "1k", "R_0603", 20.0, 10.0, "/"));
    sch.symbols.push(two_pin_sym("R2", "Device:R", "1k", "R_0603", 40.0, 10.0, "/"));

    sch.net_labels.push(NetLabel {
        name: "VIN".to_owned(),
        position: SchPoint::new(0.0, 5.0),
        is_global: false,
        sheet_path: "/".to_owned(),
    });
    sch.net_labels.push(NetLabel {
        name: "VIN".to_owned(),
        position: SchPoint::new(20.0, 5.0),
        is_global: false,
        sheet_path: "/".to_owned(),
    });
    sch.net_labels.push(NetLabel {
        name: "VMID".to_owned(),
        position: SchPoint::new(20.0, 15.0),
        is_global: false,
        sheet_path: "/".to_owned(),
    });
    sch.net_labels.push(NetLabel {
        name: "VMID".to_owned(),
        position: SchPoint::new(40.0, 5.0),
        is_global: false,
        sheet_path: "/".to_owned(),
    });
    sch.power_rails.push(PowerRail {
        name: "GND".to_owned(),
        voltage_v: 0.0,
        position: SchPoint::new(0.0, 15.0),
        sheet_path: "/".to_owned(),
        is_ground: true,
        is_driven: false,
    });
    sch.power_rails.push(PowerRail {
        name: "GND".to_owned(),
        voltage_v: 0.0,
        position: SchPoint::new(40.0, 15.0),
        sheet_path: "/".to_owned(),
        is_ground: true,
        is_driven: false,
    });

    let ckt = to_spice_netlist(&sch)?;
    let deck = emit_spice(&ckt)?;
    check(deck.contains("R1 VIN VMID 1k"), "R1 netlist bridge")?;
    let sol = solve_dc_op(&ckt)?;
    check(sol.kcl_conserved, "KCL conserved after schematic bridge")?;
    let vmid = sol.node_voltages.get("VMID").copied().ok_or("missing VMID")?;
    check((vmid - 5.0).abs() < 1e-9, "divider midpoint exactly 5V")?;
    Ok(())
}
