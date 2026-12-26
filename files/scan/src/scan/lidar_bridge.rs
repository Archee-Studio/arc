use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::analyze::clean_mm;
use super::emit::{fmt_mm, sanitize_part_name};
use super::{ScanAxis, ScanBounds, ScanError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LidarPlaneRole {
    Floor,
    Ceiling,
    WallXMin,
    WallXMax,
    WallYMin,
    WallYMax,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LidarPlane {
    pub role: LidarPlaneRole,
    pub axis: ScanAxis,
    pub coord_mm: f64,
    pub support_count: usize,
    pub min_uv_mm: [f64; 2],
    pub max_uv_mm: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LidarBox {
    pub min_mm: [f64; 3],
    pub max_mm: [f64; 3],
    pub point_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LidarEnvelopeResult {
    pub name: String,
    pub input_points: usize,
    pub downsampled_points: usize,
    pub voxel_mm: f64,
    pub bounds: ScanBounds,
    pub planes: Vec<LidarPlane>,
    pub members: Vec<LidarBox>,
    pub arcl: String,
}

fn floor_bin(val: f64, step: f64) -> Result<i64, ScanError> {
    let q = (val / step).floor();
    if !q.is_finite() || q.abs() > 1e12 {
        return Err(ScanError::NonFiniteCoordinate);
    }
    let text = format!("{q:.0}");
    text.parse::<i64>()
        .map_err(|_err| ScanError::NonFiniteCoordinate)
}

fn count_to_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

pub fn voxel_downsample(points: &[[f64; 3]], voxel_mm: f64) -> Result<Vec<[f64; 3]>, ScanError> {
    if points.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    if !(voxel_mm.is_finite() && voxel_mm > 0.0) {
        return Err(ScanError::InvalidFormat(
            "voxel_mm must be positive and finite".to_owned(),
        ));
    }
    let mut cells: BTreeMap<(i64, i64, i64), ([f64; 3], usize)> = BTreeMap::new();
    for &p in points {
        if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
            return Err(ScanError::NonFiniteCoordinate);
        }
        let key = (
            floor_bin(p[0], voxel_mm)?,
            floor_bin(p[1], voxel_mm)?,
            floor_bin(p[2], voxel_mm)?,
        );
        let entry = cells.entry(key).or_insert(([0.0, 0.0, 0.0], 0));
        entry.0[0] += p[0];
        entry.0[1] += p[1];
        entry.0[2] += p[2];
        entry.1 += 1;
    }
    let mut out = Vec::with_capacity(cells.len());
    for (sum, count) in cells.into_values() {
        let denom = count_to_f64(count).max(1.0);
        out.push([sum[0] / denom, sum[1] / denom, sum[2] / denom]);
    }
    Ok(out)
}

fn point_bounds(points: &[[f64; 3]]) -> Result<ScanBounds, ScanError> {
    let Some(&first) = points.first() else {
        return Err(ScanError::EmptyMesh);
    };
    let mut min = first;
    let mut max = first;
    for &p in points.iter().skip(1) {
        for k in 0..3 {
            if let (Some(lo), Some(hi), Some(&val)) = (min.get_mut(k), max.get_mut(k), p.get(k)) {
                *lo = lo.min(val);
                *hi = hi.max(val);
            }
        }
    }
    Ok(ScanBounds { min, max })
}

fn axis_components(p: [f64; 3], axis: ScanAxis) -> (f64, [f64; 2]) {
    match axis {
        ScanAxis::X => (p[0], [p[1], p[2]]),
        ScanAxis::Y => (p[1], [p[0], p[2]]),
        ScanAxis::Z => (p[2], [p[0], p[1]]),
    }
}

#[derive(Clone, Copy)]
enum PlaneSide {
    Lower,
    Upper,
}

#[derive(Clone, Copy)]
struct PlaneSpec {
    axis: ScanAxis,
    lo_bound: f64,
    hi_bound: f64,
    side: PlaneSide,
    role: LidarPlaneRole,
}

fn detect_side_plane(
    points: &[[f64; 3]],
    spec: PlaneSpec,
    bin_size: f64,
    min_support: usize,
) -> Result<Option<LidarPlane>, ScanError> {
    let span = spec.hi_bound - spec.lo_bound;
    if span <= bin_size {
        return Ok(None);
    }
    let cutoff = match spec.side {
        PlaneSide::Upper => spec.hi_bound - 0.35 * span,
        PlaneSide::Lower => spec.lo_bound + 0.35 * span,
    };
    let mut bins: BTreeMap<i64, Vec<[f64; 3]>> = BTreeMap::new();
    for &p in points {
        let (a, _) = axis_components(p, spec.axis);
        let in_band = match spec.side {
            PlaneSide::Upper => a >= cutoff,
            PlaneSide::Lower => a <= cutoff,
        };
        if in_band {
            let key = floor_bin(a, bin_size)?;
            bins.entry(key).or_default().push(p);
        }
    }
    let best = bins.into_iter().max_by(|(ka, va), (kb, vb)| {
        va.len().cmp(&vb.len()).then_with(|| match spec.side {
            PlaneSide::Upper => ka.cmp(kb),
            PlaneSide::Lower => kb.cmp(ka),
        })
    });
    let Some((_, inliers)) = best else {
        return Ok(None);
    };
    if inliers.len() < min_support {
        return Ok(None);
    }
    let mut coord_sum = 0.0_f64;
    let mut min_uv = [f64::INFINITY; 2];
    let mut max_uv = [f64::NEG_INFINITY; 2];
    for &p in &inliers {
        let (a, uv) = axis_components(p, spec.axis);
        coord_sum += a;
        min_uv[0] = min_uv[0].min(uv[0]);
        min_uv[1] = min_uv[1].min(uv[1]);
        max_uv[0] = max_uv[0].max(uv[0]);
        max_uv[1] = max_uv[1].max(uv[1]);
    }
    let coord = coord_sum / count_to_f64(inliers.len()).max(1.0);
    Ok(Some(LidarPlane {
        role: spec.role,
        axis: spec.axis,
        coord_mm: clean_mm(coord),
        support_count: inliers.len(),
        min_uv_mm: [clean_mm(min_uv[0]), clean_mm(min_uv[1])],
        max_uv_mm: [clean_mm(max_uv[0]), clean_mm(max_uv[1])],
    }))
}

fn near_any_plane(p: [f64; 3], planes: &[LidarPlane], margin: f64) -> bool {
    planes.iter().any(|pl| {
        let (a, _) = axis_components(p, pl.axis);
        (a - pl.coord_mm).abs() <= margin
    })
}

fn cluster_interior_members(
    points: &[[f64; 3]],
    planes: &[LidarPlane],
    cell_mm: f64,
    plane_margin: f64,
) -> Result<Vec<LidarBox>, ScanError> {
    let mut grid: BTreeMap<(i64, i64, i64), Vec<[f64; 3]>> = BTreeMap::new();
    for &p in points {
        if near_any_plane(p, planes, plane_margin) {
            continue;
        }
        let key = (
            floor_bin(p[0], cell_mm)?,
            floor_bin(p[1], cell_mm)?,
            floor_bin(p[2], cell_mm)?,
        );
        grid.entry(key).or_default().push(p);
    }
    let mut visited: BTreeSet<(i64, i64, i64)> = BTreeSet::new();
    let mut boxes = Vec::new();
    let keys: Vec<(i64, i64, i64)> = grid.keys().copied().collect();
    for seed in keys {
        if visited.contains(&seed) {
            continue;
        }
        let mut queue = VecDeque::new();
        queue.push_back(seed);
        visited.insert(seed);
        let mut pts = Vec::new();
        while let Some((ix, iy, iz)) = queue.pop_front() {
            if let Some(cell_pts) = grid.get(&(ix, iy, iz)) {
                pts.extend_from_slice(cell_pts);
            }
            for dx in -1_i64..=1 {
                for dy in -1_i64..=1 {
                    for dz in -1_i64..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let nb = (ix + dx, iy + dy, iz + dz);
                        if grid.contains_key(&nb) && visited.insert(nb) {
                            queue.push_back(nb);
                        }
                    }
                }
            }
        }
        if pts.len() < 4 {
            continue;
        }
        let bnd = point_bounds(&pts)?;
        boxes.push(LidarBox {
            min_mm: [
                clean_mm(bnd.min[0]),
                clean_mm(bnd.min[1]),
                clean_mm(bnd.min[2]),
            ],
            max_mm: [
                clean_mm(bnd.max[0]),
                clean_mm(bnd.max[1]),
                clean_mm(bnd.max[2]),
            ],
            point_count: pts.len(),
        });
    }
    boxes.sort_by(|a, b| {
        b.point_count
            .cmp(&a.point_count)
            .then_with(|| a.min_mm[0].total_cmp(&b.min_mm[0]))
            .then_with(|| a.min_mm[1].total_cmp(&b.min_mm[1]))
            .then_with(|| a.min_mm[2].total_cmp(&b.min_mm[2]))
    });
    Ok(boxes)
}

fn emit_envelope_arcl(
    name: &str,
    bounds: &ScanBounds,
    planes: &[LidarPlane],
    members: &[LidarBox],
    voxel_mm: f64,
) -> String {
    let size = bounds.size();
    let span_x = clean_mm(size[0].max(1.0));
    let span_y = clean_mm(size[1].max(1.0));
    let span_z = clean_mm(size[2].max(1.0));
    let wall_t = clean_mm((voxel_mm * 0.5).clamp(1.0, span_x.min(span_y) * 0.1));
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part {name} {{");
    let _w = writeln!(out, "  in span_x = {}", fmt_mm(span_x));
    let _w = writeln!(out, "  in span_y = {}", fmt_mm(span_y));
    let _w = writeln!(out, "  in span_z = {}", fmt_mm(span_z));
    let _w = writeln!(out, "  in wall_t = {}", fmt_mm(wall_t));
    for (idx, member) in members.iter().enumerate() {
        let n = idx + 1;
        let mw = clean_mm((member.max_mm[0] - member.min_mm[0]).max(1.0));
        let md = clean_mm((member.max_mm[1] - member.min_mm[1]).max(1.0));
        let mh = clean_mm((member.max_mm[2] - member.min_mm[2]).max(1.0));
        let _w = writeln!(out, "  in member{n}_w = {}", fmt_mm(mw));
        let _w = writeln!(out, "  in member{n}_d = {}", fmt_mm(md));
        let _w = writeln!(out, "  in member{n}_h = {}", fmt_mm(mh));
    }
    let _w = writeln!(out);
    let _w = writeln!(out, "  body = extrude {{");
    let _w = writeln!(out, "    length = span_z");
    let _w = writeln!(out, "    outline = [");
    let _w = writeln!(out, "      [-span_x / 2, -span_y / 2],");
    let _w = writeln!(out, "      [span_x / 2, -span_y / 2],");
    let _w = writeln!(out, "      [span_x / 2, span_y / 2],");
    let _w = writeln!(out, "      [-span_x / 2, span_y / 2]");
    let _w = writeln!(out, "    ]");
    let _w = writeln!(out, "  }}");
    if planes.len() >= 4 {
        let _w = writeln!(out);
        let _w = writeln!(out, "  cavity = extrude {{");
        let _w = writeln!(out, "    cut = true");
        let _w = writeln!(out, "    length = span_z - 2 * wall_t");
        let _w = writeln!(out, "    outline = [");
        let _w = writeln!(
            out,
            "      [-(span_x / 2 - wall_t), -(span_y / 2 - wall_t)],"
        );
        let _w = writeln!(out, "      [span_x / 2 - wall_t, -(span_y / 2 - wall_t)],");
        let _w = writeln!(out, "      [span_x / 2 - wall_t, span_y / 2 - wall_t],");
        let _w = writeln!(out, "      [-(span_x / 2 - wall_t), span_y / 2 - wall_t]");
        let _w = writeln!(out, "    ]");
        let _w = writeln!(out, "  }}");
        let _w = writeln!(out, "  join cavity on body");
    }
    for (idx, member) in members.iter().enumerate() {
        let n = idx + 1;
        let cx =
            0.5 * (member.min_mm[0] + member.max_mm[0]) - 0.5 * (bounds.min[0] + bounds.max[0]);
        let cy =
            0.5 * (member.min_mm[1] + member.max_mm[1]) - 0.5 * (bounds.min[1] + bounds.max[1]);
        let _w = writeln!(out);
        let _w = writeln!(out, "  member{n} = extrude {{");
        let _w = writeln!(out, "    length = member{n}_h");
        let _w = writeln!(out, "    outline = [");
        let _w = writeln!(
            out,
            "      [{} - member{n}_w / 2, {} - member{n}_d / 2],",
            fmt_mm(cx),
            fmt_mm(cy)
        );
        let _w = writeln!(
            out,
            "      [{} + member{n}_w / 2, {} - member{n}_d / 2],",
            fmt_mm(cx),
            fmt_mm(cy)
        );
        let _w = writeln!(
            out,
            "      [{} + member{n}_w / 2, {} + member{n}_d / 2],",
            fmt_mm(cx),
            fmt_mm(cy)
        );
        let _w = writeln!(
            out,
            "      [{} - member{n}_w / 2, {} + member{n}_d / 2]",
            fmt_mm(cx),
            fmt_mm(cy)
        );
        let _w = writeln!(out, "    ]");
        let _w = writeln!(out, "  }}");
        let _w = writeln!(out, "  join member{n} on body");
    }
    let _w = writeln!(out, "}}");
    out
}

pub fn lift_point_cloud_envelope(
    points: &[[f64; 3]],
    voxel_mm: f64,
    name: &str,
) -> Result<LidarEnvelopeResult, ScanError> {
    let downsampled = voxel_downsample(points, voxel_mm)?;
    let bounds = point_bounds(&downsampled)?;
    let size = bounds.size();
    let max_span = size[0].max(size[1]).max(size[2]);
    let bin_size = voxel_mm.max(0.02 * max_span);
    let min_support = (downsampled.len() / 20).max(4);
    let mut planes = Vec::new();
    let specs = [
        PlaneSpec {
            axis: ScanAxis::Z,
            lo_bound: bounds.min[2],
            hi_bound: bounds.max[2],
            side: PlaneSide::Lower,
            role: LidarPlaneRole::Floor,
        },
        PlaneSpec {
            axis: ScanAxis::Z,
            lo_bound: bounds.min[2],
            hi_bound: bounds.max[2],
            side: PlaneSide::Upper,
            role: LidarPlaneRole::Ceiling,
        },
        PlaneSpec {
            axis: ScanAxis::X,
            lo_bound: bounds.min[0],
            hi_bound: bounds.max[0],
            side: PlaneSide::Lower,
            role: LidarPlaneRole::WallXMin,
        },
        PlaneSpec {
            axis: ScanAxis::X,
            lo_bound: bounds.min[0],
            hi_bound: bounds.max[0],
            side: PlaneSide::Upper,
            role: LidarPlaneRole::WallXMax,
        },
        PlaneSpec {
            axis: ScanAxis::Y,
            lo_bound: bounds.min[1],
            hi_bound: bounds.max[1],
            side: PlaneSide::Lower,
            role: LidarPlaneRole::WallYMin,
        },
        PlaneSpec {
            axis: ScanAxis::Y,
            lo_bound: bounds.min[1],
            hi_bound: bounds.max[1],
            side: PlaneSide::Upper,
            role: LidarPlaneRole::WallYMax,
        },
    ];
    for spec in specs {
        if let Some(plane) = detect_side_plane(&downsampled, spec, bin_size, min_support)? {
            planes.push(plane);
        }
    }
    let plane_margin = 1.5 * bin_size;
    let cluster_cell = (2.5 * voxel_mm).max(0.04 * max_span);
    let members = cluster_interior_members(&downsampled, &planes, cluster_cell, plane_margin)?;
    let clean_name = sanitize_part_name(name);
    let arcl = emit_envelope_arcl(&clean_name, &bounds, &planes, &members, voxel_mm);
    Ok(LidarEnvelopeResult {
        name: clean_name,
        input_points: points.len(),
        downsampled_points: downsampled.len(),
        voxel_mm: clean_mm(voxel_mm),
        bounds,
        planes,
        members,
        arcl,
    })
}
