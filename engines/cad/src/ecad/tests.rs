use arc_compiler::provenance::parse_norm_ref;
use arc_sys::fs::{Fs, MemFs};
use arc_kernel::units::Dims;

use crate::ecad::{
    BomItem, Circuit, Component, IPC2581_DEFAULT_NORM_REF, Ipc2581Manifest, IpcLayer,
    KCL_CONSERVATION_TOL_A, LayerFunction, LayerPolarity, LayerSide, check_component_units,
    emit_ipc2581, emit_spice, format_eng_value, lift_spice, looks_ipc2581, looks_spice,
    ohms_law_current, parse_eng_value, resistor_power, solve_dc_op, write_ipc2581, write_spice,
};

fn check(cond: bool, msg: &str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

fn check_eq<T: PartialEq + std::fmt::Debug>(
    actual: T,
    expected: T,
    msg: &str,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{msg}: expected {expected:?}, got {actual:?}"))
    }
}

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn flight_power_sense_circuit() -> Result<Circuit, Box<dyn std::error::Error>> {
    let mut ckt = Circuit::new("FC-STM32H7 28V Bus Divider, Shunt & Anti-Alias Filter");
    ckt.add(Component::voltage_source("Vbus", "VIN_28V", "0", 28.0)?)?;
    ckt.add(Component::resistor("Rshunt", "VIN_28V", "VSENSE_BUS", 0.1, Some(2.0))?)?;
    ckt.add(Component::resistor("Rhi", "VSENSE_BUS", "VDIV", 75_000.0, Some(0.25))?)?;
    ckt.add(Component::resistor("Rlo", "VDIV", "0", 10_000.0, Some(0.25))?)?;
    ckt.add(Component::resistor("Rfilt", "VDIV", "ADC_IN", 1_000.0, Some(0.125))?)?;
    ckt.add(Component::capacitor("Cfilt", "ADC_IN", "0", 100e-9)?)?;
    ckt.add(Component::inductor("Lchoke", "VSENSE_BUS", "RAIL_28V_FLT", 4.7e-6)?)?;
    ckt.add(Component::resistor("Rload", "RAIL_28V_FLT", "0", 28.0, Some(40.0))?)?;
    Ok(ckt)
}

fn stm32h7_ipc2581_manifest() -> Ipc2581Manifest {
    Ipc2581Manifest {
        design_name: "FC_STM32H7_REV3".to_owned(),
        step_name: "MAIN_PANEL_6L".to_owned(),
        norm_ref: IPC2581_DEFAULT_NORM_REF.to_owned(),
        layers: vec![
            IpcLayer {
                name: "F.Cu".to_owned(),
                layer_function: LayerFunction::Conductor,
                side: LayerSide::Top,
                polarity: LayerPolarity::Positive,
            },
            IpcLayer {
                name: "In1.GND".to_owned(),
                layer_function: LayerFunction::Conductor,
                side: LayerSide::Internal,
                polarity: LayerPolarity::Positive,
            },
            IpcLayer {
                name: "In2.PWR".to_owned(),
                layer_function: LayerFunction::Conductor,
                side: LayerSide::Internal,
                polarity: LayerPolarity::Positive,
            },
            IpcLayer {
                name: "B.Cu".to_owned(),
                layer_function: LayerFunction::Conductor,
                side: LayerSide::Bottom,
                polarity: LayerPolarity::Positive,
            },
            IpcLayer {
                name: "NPTH.Drill".to_owned(),
                layer_function: LayerFunction::Drill,
                side: LayerSide::All,
                polarity: LayerPolarity::Positive,
            },
            IpcLayer {
                name: "F.Mask".to_owned(),
                layer_function: LayerFunction::SolderMask,
                side: LayerSide::Top,
                polarity: LayerPolarity::Positive,
            },
        ],
        bom_items: vec![
            BomItem {
                ref_des: "U1".to_owned(),
                part_number: "STM32H743VIT6".to_owned(),
                package: "LQFP-100".to_owned(),
                layer_ref: "F.Cu".to_owned(),
                quantity: 1,
                description: "Flight controller MCU 480MHz".to_owned(),
            },
            BomItem {
                ref_des: "U2".to_owned(),
                part_number: "TPS54302DDCR".to_owned(),
                package: "SOT-23-6".to_owned(),
                layer_ref: "F.Cu".to_owned(),
                quantity: 1,
                description: "28V to 5V synchronous buck regulator".to_owned(),
            },
            BomItem {
                ref_des: "R1".to_owned(),
                part_number: "CSRL1-0.10-1%".to_owned(),
                package: "2512".to_owned(),
                layer_ref: "F.Cu".to_owned(),
                quantity: 1,
                description: "100mOhm Kelvin current-sense shunt".to_owned(),
            },
            BomItem {
                ref_des: "C1".to_owned(),
                part_number: "GRM188R71E104KA01D".to_owned(),
                package: "0603".to_owned(),
                layer_ref: "B.Cu".to_owned(),
                quantity: 1,
                description: "100nF anti-aliasing X7R capacitor".to_owned(),
            },
        ],
    }
}

#[test]
fn spice_engineering_suffixes_and_si8_units() -> Result<(), Box<dyn std::error::Error>> {
    check(approx_eq(parse_eng_value("12f")?, 12e-15, 1e-26), "femto")?;
    check(approx_eq(parse_eng_value("47p")?, 47e-12, 1e-22), "pico")?;
    check(approx_eq(parse_eng_value("100nF")?, 100e-9, 1e-18), "nano farad")?;
    check(approx_eq(parse_eng_value("4.7uH")?, 4.7e-6, 1e-16), "micro henry")?;
    check(approx_eq(parse_eng_value("100m")?, 0.1, 1e-12), "milli lowercase m")?;
    check(approx_eq(parse_eng_value("100M")?, 0.1, 1e-12), "milli uppercase M")?;
    check(approx_eq(parse_eng_value("100mOhm")?, 0.1, 1e-12), "milli ohm")?;
    check(approx_eq(parse_eng_value("75k")?, 75_000.0, 1e-6), "kilo")?;
    check(approx_eq(parse_eng_value("10kOhm")?, 10_000.0, 1e-6), "kilo ohm")?;
    check(approx_eq(parse_eng_value("2.2meg")?, 2.2e6, 1e-3), "mega lowercase")?;
    check(approx_eq(parse_eng_value("2.2MEG")?, 2.2e6, 1e-3), "mega uppercase")?;
    check(approx_eq(parse_eng_value("4.7megOhm")?, 4.7e6, 1e-3), "mega ohm")?;
    check(approx_eq(parse_eng_value("1.5g")?, 1.5e9, 1.0), "giga")?;
    check(approx_eq(parse_eng_value("0.25t")?, 2.5e11, 1e2), "tera")?;
    check(approx_eq(parse_eng_value("2.5E-3")?, 0.0025, 1e-14), "scientific")?;

    let rt = format_eng_value(2.2e6);
    check_eq(rt.as_str(), "2.2meg", "canonical meg format")?;
    check(approx_eq(parse_eng_value(&rt)?, 2.2e6, 1e-3), "meg roundtrip")?;
    check_eq(format_eng_value(0.1).as_str(), "100m", "canonical milli format")?;
    check(parse_eng_value("").is_err(), "reject empty")?;
    check(parse_eng_value("10xyz").is_err(), "reject unknown suffix")?;
    check(parse_eng_value("abc").is_err(), "reject non-numeric")?;
    check(parse_eng_value("1e+").is_err(), "reject broken exponent")?;
    check_eq(format_eng_value(f64::INFINITY).as_str(), "inf", "inf not suffixed with t")?;
    check_eq(format_eng_value(f64::NEG_INFINITY).as_str(), "-inf", "neg inf not suffixed with t")?;
    check_eq(format_eng_value(-0.0).as_str(), "0", "neg zero canonical")?;

    let r_shunt = Component::resistor("Rshunt", "VIN", "VSENSE", 0.1, Some(2.0))?;
    let r_qty = check_component_units(&r_shunt)?;
    check_eq(r_qty.dims, Dims::RESISTANCE, "resistor dims")?;
    let i_qty = ohms_law_current(28.0, 28.0)?;
    check_eq(i_qty.dims, Dims::CURRENT, "ohms law dims")?;
    check(approx_eq(i_qty.base, 1.0, 1e-12), "1A current")?;
    let p_qty = resistor_power(28.0, 28.0)?;
    check_eq(p_qty.dims, Dims::POWER, "power dims")?;
    check(approx_eq(p_qty.base, 28.0, 1e-12), "28W power")?;
    Ok(())
}

#[test]
fn flight_controller_divider_shunt_rc_spice_roundtrip_and_mna() -> Result<(), Box<dyn std::error::Error>> {
    let ckt = flight_power_sense_circuit()?;
    let deck = emit_spice(&ckt)?;
    check(deck.contains(".op\n"), "has .op")?;
    check(deck.contains(".end\n"), "has .end")?;
    check(deck.contains("Rshunt VIN_28V VSENSE_BUS 100m"), "shunt formatted as 100m")?;
    check(deck.contains("Cfilt ADC_IN 0 100n"), "cap formatted as 100n")?;

    let summary = looks_spice(&deck)?;
    check_eq(summary.component_count, 8, "8 components")?;
    check(summary.has_op && summary.has_end, "control cards present")?;
    check_eq(summary.unrecognized_count, 0, "zero skipped cards")?;

    let (lifted, report) = lift_spice(&deck)?;
    check_eq(report.lifted_count, 8, "lifted 8 components")?;
    check(report.skipped.is_empty(), "no skipped cards on clean emit")?;

    let sol = solve_dc_op(&lifted)?;
    check(sol.kcl_conserved, "KCL conserved")?;
    check(
        sol.max_kcl_residual < KCL_CONSERVATION_TOL_A,
        &format!("KCL residual {} >= 1e-12", sol.max_kcl_residual),
    )?;
    check(sol.overloads.is_empty(), "no overloads in nominal rail")?;

    let g_eq = (1.0 / 85_000.0) + (1.0 / 28.0);
    let r_total = 0.1 + (1.0 / g_eq);
    let i_total = 28.0 / r_total;
    let v_sense = 28.0 - i_total * 0.1;
    let v_div = v_sense * (10_000.0 / 85_000.0);
    let p_shunt = (i_total * i_total) * 0.1;

    let actual_vin = sol.node_voltages.get("VIN_28V").copied().ok_or("missing VIN_28V")?;
    let actual_sense = sol.node_voltages.get("VSENSE_BUS").copied().ok_or("missing VSENSE_BUS")?;
    let actual_vdiv = sol.node_voltages.get("VDIV").copied().ok_or("missing VDIV")?;
    let actual_adc = sol.node_voltages.get("ADC_IN").copied().ok_or("missing ADC_IN")?;
    let actual_rail = sol.node_voltages.get("RAIL_28V_FLT").copied().ok_or("missing RAIL_28V_FLT")?;
    let actual_iv = sol.source_currents.get("Vbus").copied().ok_or("missing Vbus current")?;
    let actual_psh = sol.resistor_powers.get("Rshunt").copied().ok_or("missing Rshunt power")?;

    check(approx_eq(actual_vin, 28.0, 1e-12), "VIN_28V exact")?;
    check(approx_eq(actual_sense, v_sense, 1e-9), "VSENSE_BUS exact")?;
    check(approx_eq(actual_rail, v_sense, 1e-9), "inductor shorted at DC")?;
    check(approx_eq(actual_vdiv, v_div, 1e-9), "VDIV exact ~3.28V")?;
    check(approx_eq(actual_adc, v_div, 1e-9), "RC filter DC zero drop")?;
    check(approx_eq(actual_iv, -i_total, 1e-9), "Vbus current sign convention")?;
    check(approx_eq(actual_psh, p_shunt, 1e-9), "shunt dissipation exact")?;

    let mut fs = MemFs::new();
    let digest = write_spice(&mut fs, "out/fc_power.cir", &ckt)?;
    let stored = fs.read("out/fc_power.cir")?;
    check_eq(stored.as_slice(), deck.as_bytes(), "atomic spice bytes")?;
    check_eq(digest, *blake3::hash(&stored).as_bytes(), "spice blake3 digest")?;
    Ok(())
}

#[test]
fn resistor_power_overload_and_continuations_and_skipped_cards() -> Result<(), Box<dyn std::error::Error>> {
    let mut overload_ckt = Circuit::new("Undersized 0603 Shunt Fault Test");
    overload_ckt.add(Component::voltage_source("V1", "VIN", "0", 28.0)?)?;
    overload_ckt.add(Component::resistor("Rbad", "VIN", "0", 100.0, Some(0.125))?)?;
    let sol = solve_dc_op(&overload_ckt)?;
    check(sol.kcl_conserved, "KCL conserved on overload circuit")?;
    check_eq(sol.overloads.len(), 1, "one overloaded resistor")?;
    let ov = sol.overloads.first().ok_or("missing overload entry")?;
    check_eq(ov.component.as_str(), "Rbad", "overload component")?;
    check(approx_eq(ov.dissipated_w, 7.84, 1e-9), "7.84W dissipation")?;
    check(approx_eq(ov.ratio, 62.72, 1e-6), "62.72x rating overload")?;

    let deck = "* Flight deck with continuation and unsupported cards\n\
Vbus VIN\n\
+ 0 DC 28\n\
R1 VIN\n\
+ 0 10k\n\
Dclamp 0 VIN SS14\n\
Xreg VIN 0 TPS54302\n\
.tran 1u 10m\n\
.op\n\
.end\n";
    let (ckt, report) = lift_spice(deck)?;
    check_eq(report.lifted_count, 3, "Vbus, R1, Dclamp lifted")?;
    check_eq(report.skipped.len(), 2, "Xreg and .tran reported in skipped")?;
    let sol_d = solve_dc_op(&ckt)?;
    check_eq(sol_d.open_diodes.len(), 1, "diode reported open at DC")?;
    check(sol_d.kcl_conserved, "KCL conserved with open diode")?;
    Ok(())
}

#[test]
fn rejects_malformed_spice_and_singular_floating_circuits() -> Result<(), Box<dyn std::error::Error>> {
    check(lift_spice("").is_err(), "empty deck rejected")?;
    check(lift_spice("* title\nR1 A B\n.end\n").is_err(), "missing value rejected")?;
    check(lift_spice("* title\nR1 A B -10k\n.end\n").is_err(), "negative resistor rejected")?;
    check(lift_spice("* title\nV1 A A DC 5\n.end\n").is_err(), "shorted vsource rejected")?;

    let mut no_gnd = Circuit::new("No Ground");
    no_gnd.add(Component::voltage_source("V1", "A", "B", 28.0)?)?;
    no_gnd.add(Component::resistor("R1", "A", "B", 10_000.0, None)?)?;
    check(solve_dc_op(&no_gnd).is_err(), "no ground rejected")?;

    let mut floating = Circuit::new("Floating Island");
    floating.add(Component::voltage_source("V1", "VIN", "0", 28.0)?)?;
    floating.add(Component::resistor("R1", "VIN", "0", 10_000.0, None)?)?;
    floating.add(Component::resistor("Rfloat", "ISO_A", "ISO_B", 10_000.0, None)?)?;
    check(solve_dc_op(&floating).is_err(), "floating island singular")?;

    let mut conflict = Circuit::new("Conflicting Voltage Sources");
    conflict.add(Component::voltage_source("V1", "VIN", "0", 28.0)?)?;
    conflict.add(Component::voltage_source("V2", "VIN", "0", 5.0)?)?;
    check(solve_dc_op(&conflict).is_err(), "parallel voltage sources singular")?;
    Ok(())
}

#[test]
fn stm32h7_ipc2581c_emit_validate_and_reject_faults() -> Result<(), Box<dyn std::error::Error>> {
    let parsed_norm = parse_norm_ref(IPC2581_DEFAULT_NORM_REF)?;
    check_eq(parsed_norm.canonical_id().as_str(), "IPC 2581C#4.2", "canonical IPC norm ref")?;

    let manifest = stm32h7_ipc2581_manifest();
    let xml = emit_ipc2581(&manifest)?;
    check(xml.contains("<IPC-2581 revision=\"C\""), "revision C root")?;
    check(xml.contains("<CadHeader units=\"MILLIMETER\"/>"), "millimeter units")?;
    check(xml.contains("standard=\"IPC 2581C#4.2\""), "provenance ref")?;

    let summary = looks_ipc2581(&xml)?;
    check_eq(summary.revision.as_str(), "C", "summary revision")?;
    check_eq(summary.units.as_str(), "MILLIMETER", "summary units")?;
    check_eq(summary.step_name.as_str(), "MAIN_PANEL_6L", "summary step")?;
    check_eq(summary.layer_count, 6, "6 layers")?;
    check_eq(summary.bom_count, 4, "4 bom items")?;
    check_eq(summary.total_part_qty, 4, "total part qty")?;
    check_eq(summary.source_digest_hex.len(), 64, "blake3 hex length")?;

    let mut fs = MemFs::new();
    let file_digest = write_ipc2581(&mut fs, "fab/fc_stm32h7.ipc2581", &manifest)?;
    let stored = fs.read("fab/fc_stm32h7.ipc2581")?;
    check_eq(stored.as_slice(), xml.as_bytes(), "atomic ipc2581 bytes")?;
    check_eq(file_digest, *blake3::hash(&stored).as_bytes(), "ipc2581 digest")?;

    let tampered = xml.replace("STM32H743VIT6", "STM32F405RGT6");
    check(looks_ipc2581(&tampered).is_err(), "tampered digest rejected")?;

    let bad_rev = xml.replace("revision=\"C\"", "revision=\"B\"");
    check(looks_ipc2581(&bad_rev).is_err(), "wrong revision rejected")?;

    let mut bad_bom = manifest.clone();
    if let Some(first) = bad_bom.bom_items.first_mut() {
        first.layer_ref = "NO_SUCH_LAYER".to_owned();
    }
    check(emit_ipc2581(&bad_bom).is_err(), "unknown bom layer ref rejected")?;

    let missing_close = xml.replace("</IPC-2581>", "");
    check(looks_ipc2581(&missing_close).is_err(), "missing closing tag rejected")?;

    let bad_layer_ref = xml.replace("<LayerRef name=\"F.Cu\"/>", "<LayerRef name=\"GHOST.Cu\"/>");
    check(looks_ipc2581(&bad_layer_ref).is_err(), "unknown LayerRef rejected")?;

    let prefixed_attr = xml.replace(
        "<Layer name=\"F.Cu\"",
        "<Layer myname=\"SPOOF\" name=\"F.Cu\"",
    );
    let spoof_res = looks_ipc2581(&prefixed_attr);
    let spoof_msg = format!("{spoof_res:?}");
    check(
        spoof_msg.contains("digest mismatch") && !spoof_msg.contains("SPOOF"),
        "extract_attr must parse F.Cu rather than myname=SPOOF",
    )?;
    Ok(())
}
