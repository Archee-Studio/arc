use crate::ecad::pcb::drc::{DrcViolation, ViolationKind};
use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::geom2d::{dist_point_to_segment, dist_points, dist_segment_to_segment};
use crate::ecad::pcb::ipc2221::norm_ref_layout;
use crate::ecad::pcb::ir::{Board, Point2D, TraceSegment};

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

struct CopperNode<'a> {
    position: Point2D,
    radius_mm: f64,
    layers: NodeLayers<'a>,
    is_pad: bool,
}

enum NodeLayers<'a> {
    List(&'a [String]),
    Span(&'a str, &'a str),
}

impl<'a> NodeLayers<'a> {
    fn contains(&self, board: &Board, layer: &str) -> bool {
        match self {
            Self::List(list) => list.iter().any(|item| item == layer),
            Self::Span(start, end) => board.stackup.layer_in_span(layer, start, end),
        }
    }

    fn overlaps(&self, board: &Board, other: &Self) -> bool {
        match (self, other) {
            (Self::List(a), Self::List(b)) => a.iter().any(|la| b.iter().any(|lb| la == lb)),
            (Self::List(a), Self::Span(s, e)) | (Self::Span(s, e), Self::List(a)) => {
                a.iter().any(|la| board.stackup.layer_in_span(la, s, e))
            }
            (Self::Span(sa, ea), Self::Span(sb, eb)) => {
                board.stackup.span_overlaps(sa, ea, sb, eb)
            }
        }
    }
}

pub(crate) fn check_diff_pairs(board: &Board, violations: &mut Vec<DrcViolation>) -> Result<(), PcbError> {
    let layout_ref = norm_ref_layout()?;
    for pair in &board.diff_pairs {
        let len_pos: f64 = board
            .traces
            .iter()
            .filter(|t| t.net == pair.net_pos)
            .map(TraceSegment::length_mm)
            .sum();
        let len_neg: f64 = board
            .traces
            .iter()
            .filter(|t| t.net == pair.net_neg)
            .map(TraceSegment::length_mm)
            .sum();
        let skew = (len_pos - len_neg).abs();
        if skew > pair.max_skew_mm + board.rules.tolerance_mm {
            let anchor = board
                .traces
                .iter()
                .find(|t| t.net == pair.net_pos)
                .map_or(Point2D::new(0.0, 0.0), |t| t.start);
            violations.push(DrcViolation {
                kind: ViolationKind::DiffPairSkew,
                layer: "DIFF".to_owned(),
                net_a: pair.net_pos.clone(),
                net_b: Some(pair.net_neg.clone()),
                position: anchor,
                measured_mm: skew,
                required_mm: pair.max_skew_mm,
                norm_ref: layout_ref.clone(),
                message: format!(
                    "diff pair '{}' skew {:.4} mm exceeds {:.4} mm",
                    pair.name, skew, pair.max_skew_mm
                ),
            });
        }
    }
    Ok(())
}

pub(crate) fn check_unrouted_nets(board: &Board, violations: &mut Vec<DrcViolation>) -> Result<(), PcbError> {
    let layout_ref = norm_ref_layout()?;
    let tol = board.rules.tolerance_mm;

    for net in &board.nets {
        let mut nodes: Vec<CopperNode<'_>> = Vec::new();
        for comp in &board.components {
            for pad in &comp.pads {
                if pad.net.as_deref() == Some(net.name.as_str()) {
                    nodes.push(CopperNode {
                        position: pad.position,
                        radius_mm: pad.shape.edge_radius_mm(),
                        layers: NodeLayers::List(&pad.layers),
                        is_pad: true,
                    });
                }
            }
        }
        let pad_count = nodes.len();
        if pad_count < 2 {
            continue;
        }
        for via in &board.vias {
            if via.net == net.name {
                nodes.push(CopperNode {
                    position: via.position,
                    radius_mm: via.pad_diameter_mm * 0.5,
                    layers: NodeLayers::Span(&via.start_layer, &via.end_layer),
                    is_pad: false,
                });
            }
        }
        let trace_indices: Vec<usize> = board
            .traces
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| (t.net == net.name).then_some(idx))
            .collect();

        let total = nodes.len().saturating_add(trace_indices.len());
        let mut uf = UnionFind::new(total);

        for i in 0..nodes.len() {
            let Some(na) = nodes.get(i) else {
                continue;
            };
            for j in i.saturating_add(1)..nodes.len() {
                let Some(nb) = nodes.get(j) else {
                    continue;
                };
                if na.layers.overlaps(board, &nb.layers)
                    && dist_points(na.position, nb.position) <= na.radius_mm + nb.radius_mm + tol
                {
                    uf.union(i, j);
                }
            }
        }

        let trace_base = nodes.len();
        for (ti, &board_idx) in trace_indices.iter().enumerate() {
            let Some(trace) = board.traces.get(board_idx) else {
                continue;
            };
            let t_node = trace_base.saturating_add(ti);
            for (ni, node) in nodes.iter().enumerate() {
                if node.layers.contains(board, &trace.layer) {
                    let d = dist_point_to_segment(node.position, trace.start, trace.end);
                    if d <= node.radius_mm + trace.width_mm * 0.5 + tol {
                        uf.union(ni, t_node);
                    }
                }
            }
            for (tj, &other_idx) in trace_indices.iter().enumerate().skip(ti.saturating_add(1)) {
                let Some(other) = board.traces.get(other_idx) else {
                    continue;
                };
                if trace.layer == other.layer {
                    let d = dist_segment_to_segment(trace.start, trace.end, other.start, other.end);
                    if d <= (trace.width_mm + other.width_mm) * 0.5 + tol {
                        uf.union(t_node, trace_base.saturating_add(tj));
                    }
                }
            }
        }

        let root0 = uf.find(0);
        let mut disconnected_pad: Option<Point2D> = None;
        for (idx, node) in nodes.iter().enumerate().take(pad_count).skip(1) {
            if node.is_pad && uf.find(idx) != root0 {
                disconnected_pad = Some(node.position);
                break;
            }
        }
        if let Some(pos) = disconnected_pad {
            let first_pos = nodes.first().map_or(pos, |n| n.position);
            let gap = dist_points(first_pos, pos);
            violations.push(DrcViolation {
                kind: ViolationKind::UnroutedNet,
                layer: "MULTI".to_owned(),
                net_a: net.name.clone(),
                net_b: None,
                position: pos,
                measured_mm: gap,
                required_mm: 0.0,
                norm_ref: layout_ref.clone(),
                message: format!("net '{}' has disconnected copper pads", net.name),
            });
        }
    }
    Ok(())
}
