use arc_compiler::provenance::NormRef;

use crate::ecad::pcb::drc_net::{check_diff_pairs, check_unrouted_nets};
use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::geom2d::{cmp_f64_total, dist_point_to_segment, dist_points, dist_segment_to_segment};
use crate::ecad::pcb::ipc2221::{
    ipc2221_min_clearance_mm, ipc2221_min_trace_width_mm, norm_ref_annular_ring,
    norm_ref_clearance, norm_ref_layout, norm_ref_trace_width,
};
use crate::ecad::pcb::ir::{Board, CopperLayer, LayerClass, Pad, Point2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ViolationKind {
    Clearance,
    TraceWidth,
    CurrentCapacity,
    AnnularRing,
    EdgeKeepout,
    DiffPairSkew,
    UnroutedNet,
    BendRadius,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrcViolation {
    pub kind: ViolationKind,
    pub layer: String,
    pub net_a: String,
    pub net_b: Option<String>,
    pub position: Point2D,
    pub measured_mm: f64,
    pub required_mm: f64,
    pub norm_ref: NormRef,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrcReport {
    pub board_name: String,
    pub violations: Vec<DrcViolation>,
}

impl DrcReport {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    #[must_use]
    pub fn count_by_kind(&self, kind: ViolationKind) -> usize {
        self.violations.iter().filter(|v| v.kind == kind).count()
    }
}

fn net_voltage(board: &Board, name: &str) -> f64 {
    board.net_by_name(name).map_or(0.0, |n| n.peak_voltage_v)
}

fn effective_layer_class(layer: &CopperLayer, coated_external: bool) -> LayerClass {
    if layer.is_internal {
        LayerClass::Internal
    } else if coated_external {
        LayerClass::ExternalConformal
    } else {
        layer.layer_class
    }
}

fn required_clearance_mm(
    board: &Board,
    layer: &CopperLayer,
    net_a: &str,
    net_b: &str,
) -> Result<f64, PcbError> {
    let v_peak = net_voltage(board, net_a).max(net_voltage(board, net_b));
    let cls = effective_layer_class(layer, board.rules.coated_external);
    let ipc_gap = ipc2221_min_clearance_mm(v_peak, cls)?;
    Ok(board.rules.min_clearance_mm.max(ipc_gap))
}

fn check_copper_clearance(board: &Board, violations: &mut Vec<DrcViolation>) -> Result<(), PcbError> {
    let clearance_ref = norm_ref_clearance()?;
    let tol = board.rules.tolerance_mm;
    let pads: Vec<&Pad> = board
        .components
        .iter()
        .flat_map(|comp| comp.pads.iter())
        .collect();

    for (i, ta) in board.traces.iter().enumerate() {
        let layer = board
            .stackup
            .layer_by_name(&ta.layer)
            .ok_or_else(|| PcbError::UnknownLayer {
                layer: ta.layer.clone(),
            })?;
        for tb in board.traces.iter().skip(i.saturating_add(1)) {
            if ta.layer != tb.layer || ta.net == tb.net {
                continue;
            }
            let req = required_clearance_mm(board, layer, &ta.net, &tb.net)?;
            let gap = dist_segment_to_segment(ta.start, ta.end, tb.start, tb.end)
                - (ta.width_mm + tb.width_mm) * 0.5;
            if gap + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::Clearance,
                    layer: ta.layer.clone(),
                    net_a: ta.net.clone(),
                    net_b: Some(tb.net.clone()),
                    position: ta.start,
                    measured_mm: gap,
                    required_mm: req,
                    norm_ref: clearance_ref.clone(),
                    message: format!(
                        "trace '{}' to trace '{}' clearance {:.4} mm < {:.4} mm",
                        ta.net, tb.net, gap, req
                    ),
                });
            }
        }

        for pad in &pads {
            let Some(pad_net) = pad.net.as_deref() else {
                continue;
            };
            if pad_net == ta.net || !pad.layers.iter().any(|l| l == &ta.layer) {
                continue;
            }
            let req = required_clearance_mm(board, layer, &ta.net, pad_net)?;
            let gap = dist_point_to_segment(pad.position, ta.start, ta.end)
                - (ta.width_mm * 0.5 + pad.shape.clearance_radius_mm());
            if gap + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::Clearance,
                    layer: ta.layer.clone(),
                    net_a: ta.net.clone(),
                    net_b: Some(pad_net.to_owned()),
                    position: pad.position,
                    measured_mm: gap,
                    required_mm: req,
                    norm_ref: clearance_ref.clone(),
                    message: format!(
                        "trace '{}' to pad '{}' clearance {:.4} mm < {:.4} mm",
                        ta.net, pad_net, gap, req
                    ),
                });
            }
        }

        for via in &board.vias {
            if via.net == ta.net
                || !board
                    .stackup
                    .layer_in_span(&ta.layer, &via.start_layer, &via.end_layer)
            {
                continue;
            }
            let req = required_clearance_mm(board, layer, &ta.net, &via.net)?;
            let gap = dist_point_to_segment(via.position, ta.start, ta.end)
                - (ta.width_mm * 0.5 + via.pad_diameter_mm * 0.5);
            if gap + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::Clearance,
                    layer: ta.layer.clone(),
                    net_a: ta.net.clone(),
                    net_b: Some(via.net.clone()),
                    position: via.position,
                    measured_mm: gap,
                    required_mm: req,
                    norm_ref: clearance_ref.clone(),
                    message: format!(
                        "trace '{}' to via '{}' clearance {:.4} mm < {:.4} mm",
                        ta.net, via.net, gap, req
                    ),
                });
            }
        }
    }

    for (i, pa) in pads.iter().enumerate() {
        let Some(net_a) = pa.net.as_deref() else {
            continue;
        };
        for pb in pads.iter().skip(i.saturating_add(1)) {
            let Some(net_b) = pb.net.as_deref() else {
                continue;
            };
            if net_a == net_b {
                continue;
            }
            let mut strictest: Option<(&CopperLayer, f64)> = None;
            for shared in &pa.layers {
                if !pb.layers.iter().any(|o| o == shared) {
                    continue;
                }
                let Some(layer) = board.stackup.layer_by_name(shared) else {
                    continue;
                };
                let req = required_clearance_mm(board, layer, net_a, net_b)?;
                if strictest.is_none_or(|(_, best)| req > best) {
                    strictest = Some((layer, req));
                }
            }
            let Some((layer, req)) = strictest else {
                continue;
            };
            let gap = dist_points(pa.position, pb.position)
                - (pa.shape.clearance_radius_mm() + pb.shape.clearance_radius_mm());
            if gap + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::Clearance,
                    layer: layer.name.clone(),
                    net_a: net_a.to_owned(),
                    net_b: Some(net_b.to_owned()),
                    position: pa.position,
                    measured_mm: gap,
                    required_mm: req,
                    norm_ref: clearance_ref.clone(),
                    message: format!(
                        "pad '{}' to pad '{}' clearance {:.4} mm < {:.4} mm",
                        net_a, net_b, gap, req
                    ),
                });
            }
        }
    }

    for (i, va) in board.vias.iter().enumerate() {
        for vb in board.vias.iter().skip(i.saturating_add(1)) {
            if va.net == vb.net
                || !board.stackup.span_overlaps(
                    &va.start_layer,
                    &va.end_layer,
                    &vb.start_layer,
                    &vb.end_layer,
                )
            {
                continue;
            }
            let (Some(sa), Some(ea), Some(sb), Some(eb)) = (
                board.stackup.layer_index(&va.start_layer),
                board.stackup.layer_index(&va.end_layer),
                board.stackup.layer_index(&vb.start_layer),
                board.stackup.layer_index(&vb.end_layer),
            ) else {
                continue;
            };
            let lo = sa.min(ea).max(sb.min(eb));
            let hi = sa.max(ea).min(sb.max(eb));
            let mut strictest: Option<(&CopperLayer, f64)> = None;
            for layer in &board.stackup.copper_layers {
                if layer.index < lo || layer.index > hi {
                    continue;
                }
                let req = required_clearance_mm(board, layer, &va.net, &vb.net)?;
                if strictest.is_none_or(|(_, best)| req > best) {
                    strictest = Some((layer, req));
                }
            }
            let Some((layer, req)) = strictest else {
                continue;
            };
            let gap = dist_points(va.position, vb.position)
                - (va.pad_diameter_mm + vb.pad_diameter_mm) * 0.5;
            if gap + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::Clearance,
                    layer: layer.name.clone(),
                    net_a: va.net.clone(),
                    net_b: Some(vb.net.clone()),
                    position: va.position,
                    measured_mm: gap,
                    required_mm: req,
                    norm_ref: clearance_ref.clone(),
                    message: format!(
                        "via '{}' to via '{}' clearance {:.4} mm < {:.4} mm",
                        va.net, vb.net, gap, req
                    ),
                });
            }
        }
    }
    Ok(())
}

fn check_trace_widths(board: &Board, violations: &mut Vec<DrcViolation>) -> Result<(), PcbError> {
    let width_ref = norm_ref_trace_width()?;
    let tol = board.rules.tolerance_mm;

    for trace in &board.traces {
        let layer = board
            .stackup
            .layer_by_name(&trace.layer)
            .ok_or_else(|| PcbError::UnknownLayer {
                layer: trace.layer.clone(),
            })?;
        if trace.width_mm + tol < board.rules.min_trace_width_mm {
            violations.push(DrcViolation {
                kind: ViolationKind::TraceWidth,
                layer: trace.layer.clone(),
                net_a: trace.net.clone(),
                net_b: None,
                position: trace.start,
                measured_mm: trace.width_mm,
                required_mm: board.rules.min_trace_width_mm,
                norm_ref: width_ref.clone(),
                message: format!(
                    "trace '{}' width {:.4} mm < min {:.4} mm",
                    trace.net, trace.width_mm, board.rules.min_trace_width_mm
                ),
            });
        }
        if let Some(net) = board.net_by_name(&trace.net)
            && net.max_current_a > 0.0
        {
            let req_i = ipc2221_min_trace_width_mm(
                net.max_current_a,
                layer.copper_oz,
                net.temp_rise_c,
                layer.is_internal,
            )?;
            let req = net.min_width_override_mm.map_or(req_i, |ov| ov.max(req_i));
            if trace.width_mm + tol < req {
                violations.push(DrcViolation {
                    kind: ViolationKind::CurrentCapacity,
                    layer: trace.layer.clone(),
                    net_a: trace.net.clone(),
                    net_b: None,
                    position: trace.start,
                    measured_mm: trace.width_mm,
                    required_mm: req,
                    norm_ref: width_ref.clone(),
                    message: format!(
                        "trace '{}' width {:.4} mm < IPC-2221B {:.4} mm for {:.2} A",
                        trace.net, trace.width_mm, req, net.max_current_a
                    ),
                });
            }
        }
    }
    Ok(())
}

fn check_vias_and_keepout(board: &Board, violations: &mut Vec<DrcViolation>) -> Result<(), PcbError> {
    let ring_ref = norm_ref_annular_ring()?;
    let layout_ref = norm_ref_layout()?;
    let tol = board.rules.tolerance_mm;

    for via in &board.vias {
        if via.drill_mm <= 0.0 || via.pad_diameter_mm <= 0.0 {
            return Err(PcbError::InvalidDrill {
                reason: format!("via on net '{}' has non-positive diameter", via.net),
            });
        }
        let ring = (via.pad_diameter_mm - via.drill_mm) * 0.5;
        if ring + tol < board.rules.min_annular_ring_mm {
            violations.push(DrcViolation {
                kind: ViolationKind::AnnularRing,
                layer: via.start_layer.clone(),
                net_a: via.net.clone(),
                net_b: None,
                position: via.position,
                measured_mm: ring,
                required_mm: board.rules.min_annular_ring_mm,
                norm_ref: ring_ref.clone(),
                message: format!(
                    "via '{}' annular ring {:.4} mm < {:.4} mm",
                    via.net, ring, board.rules.min_annular_ring_mm
                ),
            });
        }
        check_edge_point(
            board,
            via.position,
            via.pad_diameter_mm * 0.5,
            &via.start_layer,
            &via.net,
            &layout_ref,
            violations,
        );
    }

    for trace in &board.traces {
        let radius = trace.width_mm * 0.5;
        check_edge_point(board, trace.start, radius, &trace.layer, &trace.net, &layout_ref, violations);
        check_edge_point(board, trace.end, radius, &trace.layer, &trace.net, &layout_ref, violations);
    }

    for comp in &board.components {
        for pad in &comp.pads {
            if let Some(net_name) = pad.net.as_deref() {
                let layer = pad.layers.first().map_or("F.Cu", String::as_str);
                check_edge_point(
                    board,
                    pad.position,
                    pad.shape.edge_radius_mm(),
                    layer,
                    net_name,
                    &layout_ref,
                    violations,
                );
            }
        }
    }
    Ok(())
}

fn check_edge_point(
    board: &Board,
    pos: Point2D,
    copper_radius_mm: f64,
    layer: &str,
    net: &str,
    norm_ref: &NormRef,
    violations: &mut Vec<DrcViolation>,
) {
    let inside = board.outline.contains(pos);
    let raw_dist = board.outline.distance_to_edge_mm(pos);
    let clearance = if inside {
        raw_dist - copper_radius_mm
    } else {
        -raw_dist - copper_radius_mm
    };
    if clearance + board.rules.tolerance_mm < board.rules.edge_keepout_mm {
        violations.push(DrcViolation {
            kind: ViolationKind::EdgeKeepout,
            layer: layer.to_owned(),
            net_a: net.to_owned(),
            net_b: None,
            position: pos,
            measured_mm: clearance,
            required_mm: board.rules.edge_keepout_mm,
            norm_ref: norm_ref.clone(),
            message: format!(
                "copper on '{}' edge clearance {:.4} mm < {:.4} mm",
                net, clearance, board.rules.edge_keepout_mm
            ),
        });
    }
}

pub fn check_drc(board: &Board) -> Result<DrcReport, PcbError> {
    if board.outline.vertices.len() < 3 {
        return Err(PcbError::InvalidOutline {
            reason: "board outline requires at least 3 vertices",
        });
    }
    let mut violations = Vec::new();
    check_copper_clearance(board, &mut violations)?;
    check_trace_widths(board, &mut violations)?;
    check_vias_and_keepout(board, &mut violations)?;
    check_diff_pairs(board, &mut violations)?;
    check_unrouted_nets(board, &mut violations)?;

    violations.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.layer.cmp(&b.layer))
            .then_with(|| a.net_a.cmp(&b.net_a))
            .then_with(|| a.net_b.cmp(&b.net_b))
            .then_with(|| cmp_f64_total(a.position.x_mm, b.position.x_mm))
            .then_with(|| cmp_f64_total(a.position.y_mm, b.position.y_mm))
    });

    Ok(DrcReport {
        board_name: board.name.clone(),
        violations,
    })
}
