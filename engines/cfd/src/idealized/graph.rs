use std::collections::{BTreeMap, BTreeSet};

use crate::error::CfdError;
use crate::heat::fmt_g;

use super::{DuctBranch, DuctNetwork, DuctRun, IdealizedDuct, Mark, Tee, same_angle};

const MM: f64 = 1000.0;
const TOL_MM: f64 = 1e-4;
const PARALLEL_SINE: f64 = 1.490_116_119_384_765_6e-8;

type Vec3 = [f64; 3];

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(v: Vec3, factor: f64) -> Vec3 {
    [v[0] * factor, v[1] * factor, v[2] * factor]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(v: Vec3) -> f64 {
    dot(v, v).sqrt()
}

fn round_places(value: f64, factor: f64) -> f64 {
    let rounded = (value * factor).round() / factor;
    if rounded.abs() <= 0.0 { 0.0 } else { rounded }
}

fn deviation_deg(a: Vec3, b: Vec3) -> f64 {
    let turned = norm(cross(a, b)).atan2(dot(a, b)).to_degrees();
    round_places(180.0 - turned, 1e6)
}

#[derive(Clone, Debug)]
struct Segment {
    id: String,
    start: Vec3,
    end: Vec3,
    reach: f64,
}

#[derive(Clone, Debug)]
struct Edge {
    id: String,
    part: String,
    start: usize,
    end: usize,
}

struct Graph {
    points: Vec<Vec3>,
    edges: Vec<Edge>,
    moved_mm: f64,
}

fn closest(a: &Segment, b: &Segment) -> Option<(f64, f64, f64)> {
    let u = sub(a.end, a.start);
    let v = sub(b.end, b.start);
    let w = sub(a.start, b.start);
    let across = cross(u, v);
    if norm(across) <= PARALLEL_SINE * norm(u) * norm(v) {
        return None;
    }
    let denom = dot(across, across);
    let s = dot(cross(v, w), across) / denom;
    let t = dot(cross(u, w), across) / denom;
    let gap = norm(sub(add(a.start, scale(u, s)), add(b.start, scale(v, t))));
    Some((s, t, gap))
}

fn within(seg: &Segment, s: f64) -> bool {
    let len = norm(sub(seg.end, seg.start));
    if !len.is_finite() || len <= TOL_MM {
        return false;
    }
    let slack = (seg.reach + TOL_MM) / len;
    s >= -slack && s <= 1.0 + slack
}

fn parallel_touch(a: &Segment, b: &Segment) -> Result<Option<Vec3>, CfdError> {
    for pa in [a.start, a.end] {
        for pb in [b.start, b.end] {
            if norm(sub(pa, pb)) <= TOL_MM {
                return Ok(Some(pa));
            }
        }
    }
    let axis = sub(a.end, a.start);
    let axis_len = norm(axis);
    if !axis_len.is_finite() || axis_len <= TOL_MM {
        return Ok(None);
    }
    let off = sub(b.start, a.start);
    let gap = norm(cross(axis, off)) / axis_len;
    if gap > a.reach + b.reach + TOL_MM {
        return Ok(None);
    }
    let denom = dot(axis, axis);
    let s0 = dot(sub(b.start, a.start), axis) / denom;
    let s1 = dot(sub(b.end, a.start), axis) / denom;
    if s0.max(s1) < 0.0 || s0.min(s1) > 1.0 {
        return Ok(None);
    }
    Err(CfdError::NotIdealizable(format!(
        "{} and {} run side by side; no joint is defined",
        a.id, b.id
    )))
}

fn join_segments(segments: &[Segment]) -> Result<Graph, CfdError> {
    if segments.is_empty() {
        return Err(CfdError::NotIdealizable(
            "no members to idealize".to_owned(),
        ));
    }
    for seg in segments {
        let len = norm(sub(seg.end, seg.start));
        if !seg.start.iter().all(|v| v.is_finite())
            || !seg.end.iter().all(|v| v.is_finite())
            || !len.is_finite()
            || len <= TOL_MM
        {
            return Err(CfdError::NotIdealizable(format!(
                "segment {} has zero or non-finite length",
                seg.id
            )));
        }
    }
    let mut cuts: BTreeMap<&str, Vec<(f64, Vec3)>> = segments
        .iter()
        .map(|seg| (seg.id.as_str(), Vec::new()))
        .collect();
    let mut touched: BTreeSet<&str> = BTreeSet::new();
    for (i, a) in segments.iter().enumerate() {
        if let Some(rest) = segments.get(i + 1..) {
            for b in rest {
                let (pa, pb, point) = match closest(a, b) {
                    None => {
                        let Some(point) = parallel_touch(a, b)? else {
                            continue;
                        };
                        let da = sub(a.end, a.start);
                        let db = sub(b.end, b.start);
                        let pa = dot(sub(point, a.start), da) / dot(da, da);
                        let pb = dot(sub(point, b.start), db) / dot(db, db);
                        (pa, pb, point)
                    }
                    Some((pa, pb, gap)) => {
                        if !within(a, pa) || !within(b, pb) {
                            continue;
                        }
                        if gap > a.reach + b.reach + TOL_MM {
                            continue;
                        }
                        if gap > TOL_MM {
                            return Err(CfdError::NotIdealizable(format!(
                                "{} and {} touch but their axes miss by {} mm",
                                a.id,
                                b.id,
                                fmt_g(gap)
                            )));
                        }
                        let point = add(a.start, scale(sub(a.end, a.start), pa));
                        (pa, pb, point)
                    }
                };
                if let Some(list) = cuts.get_mut(a.id.as_str()) {
                    list.push((pa, point));
                }
                if let Some(list) = cuts.get_mut(b.id.as_str()) {
                    list.push((pb, point));
                }
                touched.insert(a.id.as_str());
                touched.insert(b.id.as_str());
            }
        }
    }
    if segments.len() > 1 {
        let alone: Vec<&str> = segments
            .iter()
            .filter(|seg| !touched.contains(seg.id.as_str()))
            .map(|seg| seg.id.as_str())
            .collect();
        if !alone.is_empty() {
            return Err(CfdError::NotIdealizable(format!(
                "{} touch no other member",
                alone.join(", ")
            )));
        }
    }
    let mut points: Vec<Vec3> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut moved = 0.0_f64;
    for seg in segments {
        let length = norm(sub(seg.end, seg.start));
        let reach = (seg.reach + TOL_MM) / length;
        let mut start = seg.start;
        let mut end = seg.end;
        let mut seg_cuts = cuts.get(seg.id.as_str()).cloned().unwrap_or_default();
        seg_cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut inner = Vec::new();
        for (s, p) in seg_cuts {
            if s <= reach {
                moved = moved.max(norm(sub(p, start)));
                start = p;
            } else if s >= 1.0 - reach {
                moved = moved.max(norm(sub(p, end)));
                end = p;
            } else {
                inner.push(p);
            }
        }
        let mut stops = Vec::with_capacity(inner.len() + 2);
        stops.push(start);
        stops.extend(inner);
        stops.push(end);
        let mut ids = Vec::with_capacity(stops.len());
        for p in stops {
            let found = points.iter().position(|q| norm(sub(p, *q)) <= TOL_MM);
            let idx = match found {
                Some(idx) => idx,
                None => {
                    points.push(p);
                    points.len() - 1
                }
            };
            ids.push(idx);
        }
        let piece_count = ids.len().saturating_sub(1);
        for (k, pair) in ids.windows(2).enumerate() {
            let (Some(&n1), Some(&n2)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if n1 == n2 {
                continue;
            }
            let edge_id = if piece_count == 1 {
                seg.id.clone()
            } else {
                format!("{}_{}", seg.id, k + 1)
            };
            edges.push(Edge {
                id: edge_id,
                part: seg.id.clone(),
                start: n1,
                end: n2,
            });
        }
    }
    Ok(Graph {
        points,
        edges,
        moved_mm: moved,
    })
}

fn node_names(graph: &Graph, marks: &[Mark]) -> Result<Vec<String>, CfdError> {
    let mut names = vec![String::new(); graph.points.len()];
    for mark in marks {
        let at = scale(mark.at_m, MM);
        let hit = graph
            .points
            .iter()
            .position(|p| norm(sub(*p, at)) <= TOL_MM);
        let Some(idx) = hit else {
            return Err(CfdError::NotIdealizable(format!(
                "mark {} at {:?} m is on no model node",
                mark.name, mark.at_m
            )));
        };
        if let Some(slot) = names.get_mut(idx) {
            slot.clone_from(&mark.name);
        }
    }
    let mut count = 0usize;
    for edge in &graph.edges {
        for k in [edge.start, edge.end] {
            if let Some(slot) = names.get_mut(k)
                && slot.is_empty()
            {
                count += 1;
                *slot = format!("n{count}");
            }
        }
    }
    Ok(names)
}

type BranchFittings = (Vec<f64>, Option<Tee>);

fn detect_fittings(
    graph: &Graph,
    bores: &BTreeMap<String, f64>,
) -> Result<BTreeMap<String, BranchFittings>, CfdError> {
    let mut out: BTreeMap<String, BranchFittings> = graph
        .edges
        .iter()
        .map(|e| (e.id.clone(), (Vec::new(), None)))
        .collect();
    for (k, &at) in graph.points.iter().enumerate() {
        let here: Vec<&Edge> = graph
            .edges
            .iter()
            .filter(|e| e.start == k || e.end == k)
            .collect();
        if here.len() < 2 {
            continue;
        }
        let first_bore = here
            .first()
            .and_then(|e| bores.get(&e.part))
            .copied()
            .unwrap_or(0.0);
        let all_same_bore = here.iter().all(|e| {
            bores
                .get(&e.part)
                .copied()
                .is_some_and(|b| (b - first_bore).abs() <= TOL_MM)
        });
        if !all_same_bore {
            let names: Vec<&str> = here.iter().map(|e| e.id.as_str()).collect();
            return Err(CfdError::NotIdealizable(format!(
                "{} meet with different bores",
                names.join(", ")
            )));
        }
        let mut away: BTreeMap<&str, Vec3> = BTreeMap::new();
        for edge in &here {
            let other = if edge.start == k {
                edge.end
            } else {
                edge.start
            };
            let target = graph.points.get(other).copied().unwrap_or(at);
            away.insert(edge.id.as_str(), sub(target, at));
        }
        if let [e0, e1] = here.as_slice() {
            let a0 = away.get(e0.id.as_str()).copied().unwrap_or([0.0; 3]);
            let a1 = away.get(e1.id.as_str()).copied().unwrap_or([0.0; 3]);
            let turn = deviation_deg(a0, a1);
            if !same_angle(turn, 0.0)
                && let Some(entry) = out.get_mut(&e0.id)
            {
                entry.0.push(turn);
            }
            continue;
        }
        if let [e0, e1, e2] = here.as_slice() {
            let pairs = [(e0, e1, e2), (e0, e2, e1), (e1, e2, e0)];
            let mut straight_runs = Vec::new();
            for (a, b, side) in pairs {
                let va = away.get(a.id.as_str()).copied().unwrap_or([0.0; 3]);
                let vb = away.get(b.id.as_str()).copied().unwrap_or([0.0; 3]);
                if same_angle(deviation_deg(va, vb), 0.0) {
                    straight_runs.push((a, b, side));
                }
            }
            if let [(_, run_second, side)] = straight_runs.as_slice() {
                if let Some(entry) = out.get_mut(&run_second.id) {
                    entry.1 = Some(Tee::Run);
                }
                if let Some(entry) = out.get_mut(&side.id) {
                    entry.1 = Some(Tee::Branch);
                }
                continue;
            }
        }
        return Err(CfdError::NotIdealizable(format!(
            "{} branches meet at {:?} m; only bends and straight tees are known",
            here.len(),
            scale(at, 1.0 / MM)
        )));
    }
    Ok(out)
}

pub fn idealize_runs(runs: &[DuctRun], marks: &[Mark]) -> Result<IdealizedDuct, CfdError> {
    let mut segments = Vec::new();
    let mut bores = BTreeMap::new();
    for run in runs {
        if !run.diameter_m.is_finite() || run.diameter_m <= 0.0 {
            return Err(CfdError::NotIdealizable(format!(
                "duct run {} diameter_m must be finite and positive",
                run.id
            )));
        }
        let piece_count = run.points_m.len().saturating_sub(1);
        for (idx, pair) in run.points_m.windows(2).enumerate() {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let sid = if piece_count == 1 {
                run.id.clone()
            } else {
                format!("{}_{}", run.id, idx + 1)
            };
            bores.insert(sid.clone(), run.diameter_m * MM);
            segments.push(Segment {
                id: sid,
                start: scale(a, MM),
                end: scale(b, MM),
                reach: 0.0,
            });
        }
    }
    let graph = join_segments(&segments)?;
    let names = node_names(&graph, marks)?;
    let fittings = detect_fittings(&graph, &bores)?;
    let mut branches = Vec::with_capacity(graph.edges.len());
    for edge in &graph.edges {
        let p_start = graph.points.get(edge.start).copied().unwrap_or([0.0; 3]);
        let p_end = graph.points.get(edge.end).copied().unwrap_or([0.0; 3]);
        let from_node = names.get(edge.start).cloned().unwrap_or_default();
        let to_node = names.get(edge.end).cloned().unwrap_or_default();
        let bore = bores.get(&edge.part).copied().unwrap_or(0.0);
        let (bends_deg, tee) = fittings
            .get(&edge.id)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), None));
        branches.push(DuctBranch {
            id: edge.id.clone(),
            from_node,
            to_node,
            length_m: round_places(norm(sub(p_end, p_start)) / MM, 1e9),
            diameter_m: round_places(bore / MM, 1e9),
            bends_deg,
            tee,
        });
    }
    let mut assumptions = vec![
        "each straight piece is one branch on its centreline; the bore is the hydraulic diameter"
            .to_owned(),
        "a bend or tee loss is counted once, on the branch named first at that node".to_owned(),
    ];
    if graph.moved_mm > 0.0 {
        assumptions.push(format!(
            "pipe ends moved up to {} mm onto the joint point",
            fmt_g(graph.moved_mm)
        ));
    }
    Ok(IdealizedDuct {
        model: DuctNetwork {
            nodes: names,
            branches,
        },
        assumptions,
    })
}
