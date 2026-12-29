use std::collections::{BTreeMap, BTreeSet};

use crate::ecad::spice::eng_value::parse_eng_value;
use crate::ecad::error::EcadError;
use crate::ecad::schematic::{PcbComponentEntry, PcbNetEntry, PcbNetlist, PinRef, Schematic};
use crate::ecad::schematic::erc::extract_connectivity;
use crate::ecad::spice::ir::{Circuit, Component as SpiceComponent};

pub fn to_spice_netlist(sch: &Schematic) -> Result<Circuit, EcadError> {
    let (nets, pin_to_net, _unc, _shorts) = extract_connectivity(sch)?;
    let gnd_names: BTreeSet<String> = nets
        .iter()
        .filter(|n| n.is_ground)
        .map(|n| n.name.clone())
        .collect();

    let mut circuit = Circuit::new(sch.title.clone());
    for sym in &sch.symbols {
        let Some(first_ch) = sym.ref_des.chars().next() else {
            continue;
        };
        let prefix = first_ch.to_ascii_uppercase();
        if !matches!(prefix, 'R' | 'C' | 'L' | 'V' | 'I' | 'D') || sym.pins.len() != 2 {
            continue;
        }
        let (Some(p0), Some(p1)) = (sym.pins.first(), sym.pins.get(1)) else {
            continue;
        };
        let r0 = PinRef {
            ref_des: sym.ref_des.clone(),
            pin_number: p0.number.clone(),
        };
        let r1 = PinRef {
            ref_des: sym.ref_des.clone(),
            pin_number: p1.number.clone(),
        };
        let n0_unconn = format!("NC_{}_{}", sym.ref_des, p0.number);
        let n1_unconn = format!("NC_{}_{}", sym.ref_des, p1.number);
        let n0_raw = pin_to_net.get(&r0).map_or(n0_unconn.as_str(), String::as_str);
        let n1_raw = pin_to_net.get(&r1).map_or(n1_unconn.as_str(), String::as_str);
        let n0 = if gnd_names.contains(n0_raw) { "0" } else { n0_raw };
        let n1 = if gnd_names.contains(n1_raw) { "0" } else { n1_raw };
        let comp = match prefix {
            'R' => SpiceComponent::resistor(
                &sym.ref_des,
                n0,
                n1,
                parse_eng_value(&sym.value)?,
                sym.power_rating_w,
            )?,
            'C' => SpiceComponent::capacitor(&sym.ref_des, n0, n1, parse_eng_value(&sym.value)?)?,
            'L' => SpiceComponent::inductor(&sym.ref_des, n0, n1, parse_eng_value(&sym.value)?)?,
            'V' => {
                SpiceComponent::voltage_source(&sym.ref_des, n0, n1, parse_eng_value(&sym.value)?)?
            }
            'I' => {
                SpiceComponent::current_source(&sym.ref_des, n0, n1, parse_eng_value(&sym.value)?)?
            }
            _ => SpiceComponent::diode(
                &sym.ref_des,
                n0,
                n1,
                sym.diode_model.as_deref().unwrap_or(&sym.value),
                sym.diode_vf_v.unwrap_or(0.7),
            )?,
        };
        circuit.add(comp)?;
    }
    circuit.validate()?;
    Ok(circuit)
}

pub fn to_pcb_netlist(sch: &Schematic) -> Result<PcbNetlist, EcadError> {
    let (resolved, pin_to_net, _unc, _shorts) = extract_connectivity(sch)?;
    let mut nets: Vec<PcbNetEntry> = resolved
        .into_iter()
        .map(|n| PcbNetEntry {
            name: n.name,
            peak_voltage_v: n.voltage_v,
            connections: n.pins,
        })
        .collect();
    nets.sort_by(|a, b| a.name.cmp(&b.name));

    let mut components: Vec<PcbComponentEntry> = sch
        .symbols
        .iter()
        .map(|sym| {
            let mut pin_nets = BTreeMap::new();
            for pin in &sym.pins {
                let pref = PinRef {
                    ref_des: sym.ref_des.clone(),
                    pin_number: pin.number.clone(),
                };
                if let Some(net_name) = pin_to_net.get(&pref) {
                    let _prev = pin_nets.insert(pin.number.clone(), net_name.clone());
                }
            }
            PcbComponentEntry {
                ref_des: sym.ref_des.clone(),
                value: sym.value.clone(),
                footprint: sym.footprint.clone(),
                pin_nets,
            }
        })
        .collect();
    components.sort_by(|a, b| a.ref_des.cmp(&b.ref_des));

    Ok(PcbNetlist {
        title: sch.title.clone(),
        nets,
        components,
    })
}
