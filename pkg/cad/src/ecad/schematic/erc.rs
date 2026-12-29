use std::collections::{BTreeMap, BTreeSet};

use crate::ecad::error::EcadError;
use crate::ecad::schematic::{
    ErcKind, ErcReport, ErcViolation, PinDirection, PinRef, PowerRail, ResolvedNet, SchPoint,
    Schematic, Wire,
};

const COORD_SCALE_UM: f64 = 1000.0;
const POINT_ON_SEG_EPS_MM: f64 = 1e-4;

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(x) {
            if p == x {
                return x;
            }
            if let Some(&gp) = self.parent.get(p)
                && let Some(slot) = self.parent.get_mut(x)
            {
                *slot = gp;
            }
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            if let Some(slot) = self.parent.get_mut(hi) {
                *slot = lo;
            }
        }
    }
}

fn quantize_mm(val: f64) -> Result<i64, EcadError> {
    if !val.is_finite() {
        return Err(EcadError::NonFiniteValue {
            context: "schematic coordinate",
        });
    }
    let scaled = (val * COORD_SCALE_UM).round();
    if !scaled.is_finite() {
        return Err(EcadError::NonFiniteValue {
            context: "scaled schematic coordinate",
        });
    }
    let text = format!("{scaled:.0}");
    text.parse::<i64>()
        .map_err(|err| EcadError::SchematicValidation {
            reason: format!("coordinate overflow for {val}: {err}"),
        })
}

fn point_on_segment(p: SchPoint, a: SchPoint, b: SchPoint) -> bool {
    let abx = b.x_mm - a.x_mm;
    let aby = b.y_mm - a.y_mm;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-12 {
        let dx = p.x_mm - a.x_mm;
        let dy = p.y_mm - a.y_mm;
        return (dx * dx + dy * dy).sqrt() <= POINT_ON_SEG_EPS_MM;
    }
    let t = (((p.x_mm - a.x_mm) * abx + (p.y_mm - a.y_mm) * aby) / len_sq).clamp(0.0, 1.0);
    let cx = a.x_mm + t * abx;
    let cy = a.y_mm + t * aby;
    let dx = p.x_mm - cx;
    let dy = p.y_mm - cy;
    (dx * dx + dy * dy).sqrt() <= POINT_ON_SEG_EPS_MM
}

struct NodeInfo<'a> {
    sheet: String,
    pos: SchPoint,
    pin_ref: Option<(PinRef, PinDirection, bool)>,
    label_name: Option<(&'a str, bool)>,
    rail: Option<&'a PowerRail>,
    is_wire: bool,
}

pub(crate) type ConnResult = (
    Vec<ResolvedNet>,
    BTreeMap<PinRef, String>,
    BTreeSet<PinRef>,
    BTreeSet<String>,
);

fn register_pt(
    nodes: &mut Vec<NodeInfo<'_>>,
    point_map: &mut BTreeMap<(String, i64, i64), usize>,
    sheet: &str,
    pos: SchPoint,
) -> Result<usize, EcadError> {
    let key = (sheet.to_owned(), quantize_mm(pos.x_mm)?, quantize_mm(pos.y_mm)?);
    if let Some(&id) = point_map.get(&key) {
        return Ok(id);
    }
    let id = nodes.len();
    nodes.push(NodeInfo {
        sheet: sheet.to_owned(),
        pos,
        pin_ref: None,
        label_name: None,
        rail: None,
        is_wire: false,
    });
    let _prev = point_map.insert(key, id);
    Ok(id)
}

pub(crate) fn extract_connectivity(sch: &Schematic) -> Result<ConnResult, EcadError> {
    let mut nodes: Vec<NodeInfo<'_>> = Vec::new();
    let mut point_map: BTreeMap<(String, i64, i64), usize> = BTreeMap::new();
    let mut all_edges: Vec<(usize, usize)> = Vec::new();

    for sym in &sch.symbols {
        for pin in &sym.pins {
            let wpos = sym.pin_world_pos(pin);
            let pt_id = register_pt(&mut nodes, &mut point_map, &sym.sheet_path, wpos)?;
            let pref = PinRef {
                ref_des: sym.ref_des.clone(),
                pin_number: pin.number.clone(),
            };
            let idx = nodes.len();
            nodes.push(NodeInfo {
                sheet: sym.sheet_path.clone(),
                pos: wpos,
                pin_ref: Some((pref, pin.direction, pin.no_connect)),
                label_name: None,
                rail: None,
                is_wire: false,
            });
            all_edges.push((pt_id, idx));
        }
    }

    let mut wire_endpoints: Vec<(usize, &Wire)> = Vec::new();
    for wire in &sch.wires {
        let a_id = register_pt(&mut nodes, &mut point_map, &wire.sheet_path, wire.start)?;
        let b_id = register_pt(&mut nodes, &mut point_map, &wire.sheet_path, wire.end)?;
        if let Some(n) = nodes.get_mut(a_id) {
            n.is_wire = true;
        }
        if let Some(n) = nodes.get_mut(b_id) {
            n.is_wire = true;
        }
        all_edges.push((a_id, b_id));
        wire_endpoints.push((a_id, wire));
    }

    for label in &sch.net_labels {
        let pt_id = register_pt(&mut nodes, &mut point_map, &label.sheet_path, label.position)?;
        let idx = nodes.len();
        nodes.push(NodeInfo {
            sheet: label.sheet_path.clone(),
            pos: label.position,
            pin_ref: None,
            label_name: Some((label.name.as_str(), label.is_global)),
            rail: None,
            is_wire: false,
        });
        all_edges.push((pt_id, idx));
    }

    for rail in &sch.power_rails {
        let pt_id = register_pt(&mut nodes, &mut point_map, &rail.sheet_path, rail.position)?;
        let idx = nodes.len();
        nodes.push(NodeInfo {
            sheet: rail.sheet_path.clone(),
            pos: rail.position,
            pin_ref: None,
            label_name: None,
            rail: Some(rail),
            is_wire: false,
        });
        all_edges.push((pt_id, idx));
    }

    for sheet in &sch.sheets {
        let child_path = if sheet.parent_path.ends_with('/') {
            format!("{}{}/", sheet.parent_path, sheet.name)
        } else {
            format!("{}/{}/", sheet.parent_path, sheet.name)
        };
        for spin in &sheet.sheet_pins {
            let pt_id = register_pt(&mut nodes, &mut point_map, &sheet.parent_path, spin.position)?;
            let idx = nodes.len();
            nodes.push(NodeInfo {
                sheet: child_path.clone(),
                pos: spin.position,
                pin_ref: None,
                label_name: Some((spin.name.as_str(), false)),
                rail: None,
                is_wire: false,
            });
            all_edges.push((pt_id, idx));
        }
    }

    let mut uf = UnionFind::new(nodes.len());
    for (a, b) in all_edges {
        uf.union(a, b);
    }

    for idx in 0..nodes.len() {
        let (sheet, pos) = match nodes.get(idx) {
            Some(n) if !n.sheet.is_empty() => (n.sheet.as_str(), n.pos),
            _ => continue,
        };
        for &(wa, wire) in &wire_endpoints {
            if wire.sheet_path == sheet && point_on_segment(pos, wire.start, wire.end) {
                uf.union(idx, wa);
            }
        }
    }

    let mut by_label: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut by_global_label: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_rail: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, node) in nodes.iter().enumerate() {
        if let Some((name, is_global)) = node.label_name {
            if is_global {
                if let Some(&first) = by_global_label.get(name) {
                    uf.union(first, idx);
                } else {
                    let _prev = by_global_label.insert(name.to_owned(), idx);
                }
            } else {
                let key = (node.sheet.clone(), name.to_owned());
                if let Some(&first) = by_label.get(&key) {
                    uf.union(first, idx);
                } else {
                    let _prev = by_label.insert(key, idx);
                }
            }
        }
        if let Some(rail) = node.rail {
            if let Some(&first) = by_rail.get(&rail.name) {
                uf.union(first, idx);
            } else {
                let _prev = by_rail.insert(rail.name.clone(), idx);
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for idx in 0..nodes.len() {
        let root = uf.find(idx);
        groups.entry(root).or_default().push(idx);
    }

    let mut resolved = Vec::new();
    let mut pin_to_net = BTreeMap::new();
    let mut unconnected_pins = BTreeSet::new();
    let mut short_nets = BTreeSet::new();
    let mut auto_idx = 0usize;

    for member_indices in groups.values() {
        let mut pins: Vec<PinRef> = Vec::new();
        let mut labels: BTreeSet<String> = BTreeSet::new();
        let mut rails: Vec<&PowerRail> = Vec::new();
        let mut has_wire = false;
        let mut output_count = 0usize;
        let mut power_out_count = 0usize;
        let mut all_nc = true;

        for &idx in member_indices {
            let Some(node) = nodes.get(idx) else {
                continue;
            };
            if node.is_wire {
                has_wire = true;
            }
            if let Some((ref pref, dir, nc)) = node.pin_ref {
                pins.push(pref.clone());
                if !nc {
                    all_nc = false;
                }
                match dir {
                    PinDirection::Output => output_count = output_count.saturating_add(1),
                    PinDirection::PowerOut => power_out_count = power_out_count.saturating_add(1),
                    PinDirection::Input
                    | PinDirection::Bidirectional
                    | PinDirection::PowerIn
                    | PinDirection::Passive => {}
                }
            }
            if let Some((name, _is_global)) = node.label_name {
                let _ins = labels.insert(name.to_owned());
            }
            if let Some(rail) = node.rail {
                rails.push(rail);
            }
        }

        let has_label = !labels.is_empty();
        let has_rail = !rails.is_empty();
        if pins.is_empty() && !has_wire && !has_label && !has_rail {
            continue;
        }
        if pins.len() == 1 && !has_wire && !has_label && !has_rail {
            if !all_nc
                && let Some(p) = pins.first()
            {
                let _ins = unconnected_pins.insert(p.clone());
            }
            continue;
        }

        let is_ground = rails.iter().any(|r| r.is_ground);
        let rail_driven = rails.iter().any(|r| r.is_driven) || power_out_count > 0;
        let voltage_v = rails
            .iter()
            .map(|r| r.voltage_v.abs())
            .fold(0.0_f64, f64::max);

        let name = if let Some(rail) = rails.first() {
            rail.name.clone()
        } else if let Some(lbl) = labels.first() {
            lbl.clone()
        } else {
            auto_idx = auto_idx.saturating_add(1);
            format!("Net_{auto_idx:03}")
        };

        if output_count >= 2 || power_out_count >= 2 {
            let _ins = short_nets.insert(name.clone());
        }

        pins.sort();
        for p in &pins {
            let _prev = pin_to_net.insert(p.clone(), name.clone());
        }

        resolved.push(ResolvedNet {
            name,
            is_ground,
            voltage_v,
            pins,
            has_wire_or_label: has_wire || has_label,
            has_power_rail: has_rail,
            rail_driven,
        });
    }

    Ok((resolved, pin_to_net, unconnected_pins, short_nets))
}

pub fn extract_nets(sch: &Schematic) -> Result<Vec<ResolvedNet>, EcadError> {
    let (nets, _map, _unc, _shorts) = extract_connectivity(sch)?;
    Ok(nets)
}

pub fn run_erc(sch: &Schematic) -> Result<ErcReport, EcadError> {
    if sch.title.trim().is_empty() {
        return Err(EcadError::SchematicValidation {
            reason: "schematic title must not be empty".to_owned(),
        });
    }
    let mut violations = Vec::new();
    let mut seen_refs: BTreeSet<String> = BTreeSet::new();
    let mut pin_dirs: BTreeMap<PinRef, PinDirection> = BTreeMap::new();

    for sym in &sch.symbols {
        let key = sym.ref_des.trim().to_ascii_uppercase();
        if !seen_refs.insert(key) {
            violations.push(ErcViolation {
                kind: ErcKind::DuplicateRefDes,
                subject: sym.ref_des.clone(),
                net_name: None,
                message: format!("duplicate reference designator '{}'", sym.ref_des),
            });
        }
        for pin in &sym.pins {
            let pref = PinRef {
                ref_des: sym.ref_des.clone(),
                pin_number: pin.number.clone(),
            };
            let _prev = pin_dirs.insert(pref, pin.direction);
        }
    }

    let (nets, _pin_to_net, unconnected, short_nets) = extract_connectivity(sch)?;

    for pref in unconnected {
        violations.push(ErcViolation {
            kind: ErcKind::UnconnectedPin,
            subject: format!("{}.{}", pref.ref_des, pref.pin_number),
            net_name: None,
            message: format!("pin {}.{} is unconnected", pref.ref_des, pref.pin_number),
        });
    }

    for net in &nets {
        if short_nets.contains(&net.name) {
            violations.push(ErcViolation {
                kind: ErcKind::OutputToOutputShort,
                subject: net.name.clone(),
                net_name: Some(net.name.clone()),
                message: format!("net '{}' shorts multiple output drivers together", net.name),
            });
        }

        let has_power_in = net
            .pins
            .iter()
            .any(|p| pin_dirs.get(p) == Some(&PinDirection::PowerIn));
        if (net.has_power_rail || has_power_in) && !net.is_ground && !net.rail_driven {
            violations.push(ErcViolation {
                kind: ErcKind::MissingPowerRailDriver,
                subject: net.name.clone(),
                net_name: Some(net.name.clone()),
                message: format!("power rail '{}' has no PowerOut driver", net.name),
            });
        }

        if net.has_wire_or_label && !net.has_power_rail && net.pins.len() < 2 {
            violations.push(ErcViolation {
                kind: ErcKind::FloatingNet,
                subject: net.name.clone(),
                net_name: Some(net.name.clone()),
                message: format!(
                    "net '{}' has only {} connected pin(s)",
                    net.name,
                    net.pins.len()
                ),
            });
        }
    }

    violations.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.subject.cmp(&b.subject))
            .then_with(|| a.net_name.cmp(&b.net_name))
    });

    Ok(ErcReport {
        schematic_title: sch.title.clone(),
        net_count: nets.len(),
        violations,
    })
}
