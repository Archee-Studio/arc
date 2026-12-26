use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::analyze::analyze_mesh;
use super::emit::{emit_arcl, fmt_mm};
use super::{ScanAxis, ScanBounds, ScanKind, Triangle};

const WELD_SCALE: f64 = 10_000.0;
const QUANT_CLAMP: f64 = 9.0e15;
const PLANAR_DOT_LIMIT: f64 = -0.95;
const MIN_OVERLAP_MM: f64 = 1e-3;
const MAX_PLANE_CLUSTERS: usize = 16;

type VKey = [i64; 3];
type EdgeKey = (VKey, VKey);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatingRelation {
    PlanarContact,
    CoaxialBore,
    ClearanceFit,
    InterferenceFit,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatingPair {
    pub part_a: usize,
    pub part_b: usize,
    pub relation: MatingRelation,
    pub gap_mm: f64,
    pub contact_normal: [f64; 3],
    pub contact_point: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SegmentedPart {
    pub id: usize,
    pub name: String,
    pub tris: usize,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub centroid: [f64; 3],
    pub arcl_snippet: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssemblyScanResult {
    pub parts: Vec<SegmentedPart>,
    pub mates: Vec<MatingPair>,
    pub assembly_arcl: String,
}

#[derive(Clone, Copy, Debug)]
struct PlaneCluster {
    normal: [f64; 3],
    offset: f64,
    area: f64,
    min: [f64; 3],
    max: [f64; 3],
}

#[derive(Clone, Debug)]
struct TurnedSummary {
    axis: ScanAxis,
    center: [f64; 2],
    a_min: f64,
    a_max: f64,
    outer_r: f64,
    bore_r: Option<f64>,
}

#[derive(Clone, Debug)]
struct PartMeta {
    bounds: ScanBounds,
    centroid: [f64; 3],
    planes: Vec<PlaneCluster>,
    turned: Option<TurnedSummary>,
    anchor: String,
}

fn q_scaled(v: f64, scale: f64) -> i64 {
    let s = (v * scale).round().clamp(-QUANT_CLAMP, QUANT_CLAMP);
    format!("{s:.0}").parse::<i64>().unwrap_or(0)
}

fn v_key(p: [f64; 3]) -> VKey {
    [
        q_scaled(p[0], WELD_SCALE),
        q_scaled(p[1], WELD_SCALE),
        q_scaled(p[2], WELD_SCALE),
    ]
}

fn edge_key(a: VKey, b: VKey) -> EdgeKey {
    if a <= b { (a, b) } else { (b, a) }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn tri_normal_area(tri: &Triangle) -> ([f64; 3], f64) {
    let e1 = [
        tri.v[1][0] - tri.v[0][0],
        tri.v[1][1] - tri.v[0][1],
        tri.v[1][2] - tri.v[0][2],
    ];
    let e2 = [
        tri.v[2][0] - tri.v[0][0],
        tri.v[2][1] - tri.v[0][1],
        tri.v[2][2] - tri.v[0][2],
    ];
    let cx = e1[1] * e2[2] - e1[2] * e2[1];
    let cy = e1[2] * e2[0] - e1[0] * e2[2];
    let cz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (cx * cx + cy * cy + cz * cz).sqrt();
    if len <= 1e-18 {
        (tri.normal, 0.0)
    } else {
        ([cx / len, cy / len, cz / len], 0.5 * len)
    }
}

fn min3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]
}

fn max3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]
}

fn axis_vec(axis: ScanAxis) -> [f64; 3] {
    match axis {
        ScanAxis::X => [1.0, 0.0, 0.0],
        ScanAxis::Y => [0.0, 1.0, 0.0],
        ScanAxis::Z => [0.0, 0.0, 1.0],
    }
}

fn bounds_and_centroid(tris: &[Triangle]) -> (ScanBounds, [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut sum = [0.0_f64; 3];
    let mut total_w = 0.0_f64;
    for tri in tris {
        for p in tri.v {
            min = min3(min, p);
            max = max3(max, p);
        }
        let (_n, area) = tri_normal_area(tri);
        let w = if area > 1e-12 { area } else { 1.0 };
        sum[0] += ((tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0) * w;
        sum[1] += ((tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0) * w;
        sum[2] += ((tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0) * w;
        total_w += w;
    }
    if total_w <= 0.0 || !min[0].is_finite() {
        return (
            ScanBounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            [0.0; 3],
        );
    }
    (
        ScanBounds { min, max },
        [sum[0] / total_w, sum[1] / total_w, sum[2] / total_w],
    )
}

fn split_components_bfs(tris: &[Triangle]) -> Vec<Vec<Triangle>> {
    if tris.is_empty() {
        return Vec::new();
    }
    let mut edge_to_tris: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (idx, tri) in tris.iter().enumerate() {
        let [k0, k1, k2] = [v_key(tri.v[0]), v_key(tri.v[1]), v_key(tri.v[2])];
        for (a, b) in [(k0, k1), (k1, k2), (k2, k0)] {
            if a != b {
                edge_to_tris.entry(edge_key(a, b)).or_default().push(idx);
            }
        }
    }
    let mut visited = vec![false; tris.len()];
    let mut comps = Vec::new();
    let mut queue = VecDeque::new();
    for start in 0..tris.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(flag) = visited.get_mut(start) {
            *flag = true;
        }
        queue.push_back(start);
        let mut group = Vec::new();
        while let Some(cur) = queue.pop_front() {
            let Some(tri) = tris.get(cur) else { continue };
            group.push(*tri);
            let [k0, k1, k2] = [v_key(tri.v[0]), v_key(tri.v[1]), v_key(tri.v[2])];
            for (a, b) in [(k0, k1), (k1, k2), (k2, k0)] {
                if a == b {
                    continue;
                }
                let Some(nbs) = edge_to_tris.get(&edge_key(a, b)) else {
                    continue;
                };
                for &nb in nbs {
                    if !visited.get(nb).copied().unwrap_or(true) {
                        if let Some(flag) = visited.get_mut(nb) {
                            *flag = true;
                        }
                        queue.push_back(nb);
                    }
                }
            }
        }
        if !group.is_empty() {
            comps.push(group);
        }
    }
    comps.sort_by(|a, b| {
        b.len().cmp(&a.len()).then_with(|| {
            let ba = bounds_and_centroid(a).0.min;
            let bb = bounds_and_centroid(b).0.min;
            ba[2]
                .total_cmp(&bb[2])
                .then_with(|| ba[1].total_cmp(&bb[1]))
                .then_with(|| ba[0].total_cmp(&bb[0]))
        })
    });
    comps
}

fn fallback_block_arcl(name: &str, bounds: &ScanBounds) -> String {
    let sx = (bounds.max[0] - bounds.min[0]).max(0.1);
    let sy = (bounds.max[1] - bounds.min[1]).max(0.1);
    let sz = (bounds.max[2] - bounds.min[2]).max(0.1);
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part {name} {{");
    let _w = writeln!(out, "  in width = {}", fmt_mm(sx));
    let _w = writeln!(out, "  in height = {}", fmt_mm(sy));
    let _w = writeln!(out, "  in depth = {}\n", fmt_mm(sz));
    let _w = writeln!(out, "  body = extrude {{");
    let _w = writeln!(out, "    length = depth");
    let _w = writeln!(out, "    outline = [");
    let _w = writeln!(out, "      [-width / 2, -height / 2],");
    let _w = writeln!(out, "      [width / 2, -height / 2],");
    let _w = writeln!(out, "      [width / 2, height / 2],");
    let _w = writeln!(out, "      [-width / 2, height / 2]");
    let _w = writeln!(out, "    ]\n  }}\n}}");
    out
}

fn extract_planes(tris: &[Triangle]) -> Vec<PlaneCluster> {
    let mut buckets: HashMap<[i64; 4], PlaneCluster> = HashMap::new();
    for tri in tris {
        let (n, area) = tri_normal_area(tri);
        if area <= 1e-8 {
            continue;
        }
        let d = dot3(n, tri.v[0]);
        let key = [
            q_scaled(n[0], 50.0),
            q_scaled(n[1], 50.0),
            q_scaled(n[2], 50.0),
            q_scaled(d, 10.0),
        ];
        let t_min = min3(min3(tri.v[0], tri.v[1]), tri.v[2]);
        let t_max = max3(max3(tri.v[0], tri.v[1]), tri.v[2]);
        buckets
            .entry(key)
            .and_modify(|c| {
                let total = c.area + area;
                c.normal = [
                    (c.normal[0] * c.area + n[0] * area) / total,
                    (c.normal[1] * c.area + n[1] * area) / total,
                    (c.normal[2] * c.area + n[2] * area) / total,
                ];
                c.offset = (c.offset * c.area + d * area) / total;
                c.area = total;
                c.min = min3(c.min, t_min);
                c.max = max3(c.max, t_max);
            })
            .or_insert(PlaneCluster {
                normal: n,
                offset: d,
                area,
                min: t_min,
                max: t_max,
            });
    }
    let mut list: Vec<PlaneCluster> = buckets.into_values().collect();
    list.sort_by(|a, b| b.area.total_cmp(&a.area));
    let max_area = list.first().map_or(0.0, |c| c.area);
    list.retain(|c| c.area >= max_area * 0.01);
    for c in &mut list {
        let len = dot3(c.normal, c.normal).sqrt();
        if len > 1e-12 {
            c.normal = [c.normal[0] / len, c.normal[1] / len, c.normal[2] / len];
        }
    }
    list.truncate(MAX_PLANE_CLUSTERS);
    list
}

fn turned_summary(axis: ScanAxis, bounds: &ScanBounds, steps: &[super::ScanStep]) -> TurnedSummary {
    let (a_min, a_max, center) = match axis {
        ScanAxis::X => (
            bounds.min[0],
            bounds.max[0],
            [
                0.5 * (bounds.min[1] + bounds.max[1]),
                0.5 * (bounds.min[2] + bounds.max[2]),
            ],
        ),
        ScanAxis::Y => (
            bounds.min[1],
            bounds.max[1],
            [
                0.5 * (bounds.min[2] + bounds.max[2]),
                0.5 * (bounds.min[0] + bounds.max[0]),
            ],
        ),
        ScanAxis::Z => (
            bounds.min[2],
            bounds.max[2],
            [
                0.5 * (bounds.min[0] + bounds.max[0]),
                0.5 * (bounds.min[1] + bounds.max[1]),
            ],
        ),
    };
    let outer_r = steps
        .iter()
        .map(|s| 0.5 * s.diameter_mm)
        .fold(0.0_f64, f64::max);
    let bore_r = steps
        .iter()
        .filter_map(|s| s.bore_diameter_mm.map(|d| 0.5 * d))
        .fold(None, |acc: Option<f64>, r| {
            Some(acc.map_or(r, |v| v.min(r)))
        });
    TurnedSummary {
        axis,
        center,
        a_min,
        a_max,
        outer_r,
        bore_r,
    }
}

fn anchor_of_snippet(snippet: &str) -> String {
    if snippet.contains("  body = ") {
        "body".to_owned()
    } else if snippet.contains("  step1 = ") {
        "step1".to_owned()
    } else {
        "body".to_owned()
    }
}

fn classify_gap(gap: f64, tol: f64) -> MatingRelation {
    let pen_tol = (tol * 0.25).max(0.05);
    if gap < -pen_tol {
        MatingRelation::InterferenceFit
    } else if gap <= tol {
        MatingRelation::PlanarContact
    } else {
        MatingRelation::ClearanceFit
    }
}

fn span_mid(a_lo: f64, a_hi: f64, b_lo: f64, b_hi: f64) -> Option<f64> {
    let lo = a_lo.max(b_lo);
    let hi = a_hi.min(b_hi);
    (hi - lo >= MIN_OVERLAP_MM).then_some(0.5 * (lo + hi))
}

fn plane_overlap_midpoint(pa: &PlaneCluster, pb: &PlaneCluster) -> Option<[f64; 3]> {
    let [ax, ay, az] = [pa.normal[0].abs(), pa.normal[1].abs(), pa.normal[2].abs()];
    if ax >= ay && ax >= az {
        let x = 0.25 * (pa.min[0] + pa.max[0] + pb.min[0] + pb.max[0]);
        let y = span_mid(pa.min[1], pa.max[1], pb.min[1], pb.max[1])?;
        let z = span_mid(pa.min[2], pa.max[2], pb.min[2], pb.max[2])?;
        Some([x, y, z])
    } else if ay >= az {
        let x = span_mid(pa.min[0], pa.max[0], pb.min[0], pb.max[0])?;
        let y = 0.25 * (pa.min[1] + pa.max[1] + pb.min[1] + pb.max[1]);
        let z = span_mid(pa.min[2], pa.max[2], pb.min[2], pb.max[2])?;
        Some([x, y, z])
    } else {
        let x = span_mid(pa.min[0], pa.max[0], pb.min[0], pb.max[0])?;
        let y = span_mid(pa.min[1], pa.max[1], pb.min[1], pb.max[1])?;
        let z = 0.25 * (pa.min[2] + pa.max[2] + pb.min[2] + pb.max[2]);
        Some([x, y, z])
    }
}

fn detect_coaxial_bore(
    part_a: usize,
    part_b: usize,
    ma: &PartMeta,
    mb: &PartMeta,
    tol: f64,
) -> Option<MatingPair> {
    let (Some(ta), Some(tb)) = (ma.turned.as_ref(), mb.turned.as_ref()) else {
        return None;
    };
    if ta.axis != tb.axis {
        return None;
    }
    if (ta.center[0] - tb.center[0]).hypot(ta.center[1] - tb.center[1]) > tol.max(0.25) {
        return None;
    }
    if ta.a_max.min(tb.a_max) - ta.a_min.max(tb.a_min) <= MIN_OVERLAP_MM {
        return None;
    }
    let pair_gap = if let Some(br) = ta.bore_r
        && (tb.outer_r - br).abs() <= tol * 4.0
    {
        Some(br - tb.outer_r)
    } else if let Some(br) = tb.bore_r
        && (ta.outer_r - br).abs() <= tol * 4.0
    {
        Some(br - ta.outer_r)
    } else {
        None
    }?;
    let relation = if pair_gap < -(tol * 0.25).max(0.05) {
        MatingRelation::InterferenceFit
    } else {
        MatingRelation::CoaxialBore
    };
    let a_mid = 0.5 * (ta.a_min.max(tb.a_min) + ta.a_max.min(tb.a_max));
    let u = 0.5 * (ta.center[0] + tb.center[0]);
    let v = 0.5 * (ta.center[1] + tb.center[1]);
    let contact_point = match ta.axis {
        ScanAxis::X => [a_mid, u, v],
        ScanAxis::Y => [v, a_mid, u],
        ScanAxis::Z => [u, v, a_mid],
    };
    Some(MatingPair {
        part_a,
        part_b,
        relation,
        gap_mm: pair_gap,
        contact_normal: axis_vec(ta.axis),
        contact_point,
    })
}

fn detect_planar_or_fit(
    part_a: usize,
    part_b: usize,
    ma: &PartMeta,
    mb: &PartMeta,
    tol: f64,
) -> Option<MatingPair> {
    let mut best: Option<(f64, MatingPair)> = None;
    for pa in &ma.planes {
        for pb in &mb.planes {
            if dot3(pa.normal, pb.normal) > PLANAR_DOT_LIMIT {
                continue;
            }
            let Some(contact_point) = plane_overlap_midpoint(pa, pb) else {
                continue;
            };
            let pb_mid = [
                0.5 * (pb.min[0] + pb.max[0]),
                0.5 * (pb.min[1] + pb.max[1]),
                0.5 * (pb.min[2] + pb.max[2]),
            ];
            let gap = dot3(pa.normal, pb_mid) - pa.offset;
            if gap.abs() > tol * 2.0 {
                continue;
            }
            let score = gap.abs();
            if best.as_ref().is_none_or(|(s, _)| score < *s) {
                best = Some((
                    score,
                    MatingPair {
                        part_a,
                        part_b,
                        relation: classify_gap(gap, tol),
                        gap_mm: gap,
                        contact_normal: pa.normal,
                        contact_point,
                    },
                ));
            }
        }
    }
    best.map(|(_, pair)| pair)
}

fn detect_bbox_fallback_mate(
    part_a: usize,
    part_b: usize,
    ma: &PartMeta,
    mb: &PartMeta,
    tol: f64,
) -> Option<MatingPair> {
    let gx = (ma.bounds.min[0] - mb.bounds.max[0]).max(mb.bounds.min[0] - ma.bounds.max[0]);
    let gy = (ma.bounds.min[1] - mb.bounds.max[1]).max(mb.bounds.min[1] - ma.bounds.max[1]);
    let gz = (ma.bounds.min[2] - mb.bounds.max[2]).max(mb.bounds.min[2] - ma.bounds.max[2]);
    let max_gap = gx.max(gy).max(gz);
    if max_gap > tol * 2.0 {
        return None;
    }
    let normal = if gx >= gy && gx >= gz {
        [
            if mb.centroid[0] >= ma.centroid[0] {
                1.0
            } else {
                -1.0
            },
            0.0,
            0.0,
        ]
    } else if gy >= gz {
        [
            0.0,
            if mb.centroid[1] >= ma.centroid[1] {
                1.0
            } else {
                -1.0
            },
            0.0,
        ]
    } else {
        [
            0.0,
            0.0,
            if mb.centroid[2] >= ma.centroid[2] {
                1.0
            } else {
                -1.0
            },
        ]
    };
    Some(MatingPair {
        part_a,
        part_b,
        relation: classify_gap(max_gap, tol),
        gap_mm: max_gap,
        contact_normal: normal,
        contact_point: [
            0.5 * (ma.centroid[0] + mb.centroid[0]),
            0.5 * (ma.centroid[1] + mb.centroid[1]),
            0.5 * (ma.centroid[2] + mb.centroid[2]),
        ],
    })
}

fn assemble_arcl(parts: &[SegmentedPart], metas: &[PartMeta], mates: &[MatingPair]) -> String {
    let mut uses = Vec::new();
    let mut bodies = Vec::new();
    for part in parts {
        let mut kept = Vec::new();
        for line in part.arcl_snippet.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("arc ") {
                continue;
            }
            if trimmed.starts_with("use ") {
                let u = trimmed.to_owned();
                if !uses.contains(&u) {
                    uses.push(u);
                }
                continue;
            }
            kept.push(line);
        }
        bodies.push(kept.join("\n").trim().to_owned());
    }
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    for u in uses {
        let _w = writeln!(out, "{u}");
    }
    if !out.ends_with("\n\n") {
        let _w = writeln!(out);
    }
    for body in bodies {
        let _w = writeln!(out, "{body}\n");
    }
    let _w = writeln!(out, "part scanned_assembly {{");
    for part in parts {
        let _w = writeln!(out, "  p{} = {} {{}}", part.id + 1, part.name);
    }
    for mate in mates {
        let (Some(pa), Some(pb), Some(ma), Some(mb)) = (
            parts.get(mate.part_a),
            parts.get(mate.part_b),
            metas.get(mate.part_a),
            metas.get(mate.part_b),
        ) else {
            continue;
        };
        let (ia, ib, sa, sb) = (pa.id + 1, pb.id + 1, &ma.anchor, &mb.anchor);
        match mate.relation {
            MatingRelation::CoaxialBore => {
                let _w = writeln!(out, "  join p{ib}.{sb} on p{ia}.{sa}");
            }
            MatingRelation::PlanarContact
            | MatingRelation::ClearanceFit
            | MatingRelation::InterferenceFit => {
                let _w = writeln!(out, "  join p{ib}.{sb}.start on p{ia}.{sa}.end");
            }
        }
    }
    let _w = writeln!(out, "}}");
    out
}

#[must_use]
pub fn segment_assembly_scan(tris: &[Triangle], contact_tol_mm: f64) -> AssemblyScanResult {
    let tol = if contact_tol_mm.is_finite() && contact_tol_mm > 0.0 {
        contact_tol_mm
    } else {
        0.5
    };
    let comps = split_components_bfs(tris);
    let mut parts = Vec::with_capacity(comps.len());
    let mut metas = Vec::with_capacity(comps.len());
    for (id, comp) in comps.iter().enumerate() {
        let name = format!("part_{}", id + 1);
        let (bounds, centroid) = bounds_and_centroid(comp);
        let (arcl_snippet, turned) = match analyze_mesh(comp) {
            Ok(analysis) => {
                let t = (analysis.kind == ScanKind::Turned)
                    .then(|| turned_summary(analysis.axis, &analysis.bounds, &analysis.steps));
                (emit_arcl(&name, &analysis, &[], &[], &[]), t)
            }
            Err(_) => (fallback_block_arcl(&name, &bounds), None),
        };
        let anchor = anchor_of_snippet(&arcl_snippet);
        parts.push(SegmentedPart {
            id,
            name,
            tris: comp.len(),
            bbox_min: bounds.min,
            bbox_max: bounds.max,
            centroid,
            arcl_snippet,
        });
        metas.push(PartMeta {
            bounds,
            centroid,
            planes: extract_planes(comp),
            turned,
            anchor,
        });
    }
    let mut mates = Vec::new();
    for i in 0..parts.len() {
        for j in (i + 1)..parts.len() {
            let (Some(ma), Some(mb)) = (metas.get(i), metas.get(j)) else {
                continue;
            };
            if let Some(m) = detect_coaxial_bore(i, j, ma, mb, tol)
                .or_else(|| detect_planar_or_fit(i, j, ma, mb, tol))
                .or_else(|| detect_bbox_fallback_mate(i, j, ma, mb, tol))
            {
                mates.push(m);
            }
        }
    }
    let assembly_arcl = assemble_arcl(&parts, &metas, &mates);
    AssemblyScanResult {
        parts,
        mates,
        assembly_arcl,
    }
}
