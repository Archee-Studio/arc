use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::Triangle;
use super::analyze::clean_mm;
use super::fillet::{TriInfo, detect_edge_fillets, extract_tris};
use super::fillet_math::{add3, canonical_axis, cross3, dot3, norm3, normalize3, scale3, sub3};

const MIN_THICKNESS_MM: f64 = 0.5;
const MAX_THICKNESS_MM: f64 = 8.0;
const PARALLEL_DOT_MIN: f64 = 0.985;
const PLANE_TOL_MM: f64 = 0.2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetBendScan {
    pub angle_deg: f64,
    pub inner_radius_mm: f64,
    pub k_factor: f64,
    pub bend_axis: [f64; 3],
    pub line_origin: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetMetalScan {
    pub thickness_mm: f64,
    pub legs: Vec<[f64; 2]>,
    pub bends: Vec<SheetBendScan>,
    pub flat_length_mm: f64,
    pub arcl: String,
}

#[derive(Clone, Debug)]
struct FaceCluster {
    normal: [f64; 3],
    origin: [f64; 3],
    area: f64,
    verts: Vec<[f64; 3]>,
}

#[derive(Clone, Debug)]
struct SheetWall {
    normal: [f64; 3],
    centroid: [f64; 3],
    area: f64,
    thickness_mm: f64,
    verts: Vec<[f64; 3]>,
    f_a_origin: [f64; 3],
    f_b_origin: [f64; 3],
}

fn sanitize_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_owned();
    if trimmed.is_empty() {
        "sheet_bracket".to_owned()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("sheet_{trimmed}")
    }
}

fn fmt_mm(v: f64) -> String {
    let clean = if v.abs() < 1e-6 { 0.0 } else { v };
    let text = format!("{clean:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0 mm".to_owned()
    } else {
        format!("{trimmed} mm")
    }
}

fn fmt_num(v: f64) -> String {
    let text = format!("{v:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn cluster_faces(tris: &[TriInfo]) -> Vec<FaceCluster> {
    let mut faces: Vec<FaceCluster> = Vec::new();
    for tri in tris {
        let mut matched: Option<usize> = None;
        for (idx, face) in faces.iter().enumerate() {
            if dot3(face.normal, tri.normal) < PARALLEL_DOT_MIN {
                continue;
            }
            let dist = dot3(face.normal, sub3(tri.centroid, face.origin)).abs();
            if dist <= PLANE_TOL_MM {
                matched = Some(idx);
                break;
            }
        }
        if let Some(idx) = matched {
            if let Some(face) = faces.get_mut(idx) {
                let total = face.area + tri.area;
                let w0 = face.area / total;
                let w1 = tri.area / total;
                if let Some(n) = normalize3(add3(scale3(face.normal, w0), scale3(tri.normal, w1))) {
                    face.normal = n;
                }
                face.origin = add3(scale3(face.origin, w0), scale3(tri.centroid, w1));
                face.area = total;
                face.verts.extend(tri.verts);
            }
        } else {
            faces.push(FaceCluster {
                normal: tri.normal,
                origin: tri.centroid,
                area: tri.area,
                verts: tri.verts.to_vec(),
            });
        }
    }
    faces
}

fn plane_overlap_ratio(a: &FaceCluster, b: &FaceCluster) -> f64 {
    let n = a.normal;
    let ref_v = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let Some(u) = normalize3(cross3(n, ref_v)) else {
        return 0.0;
    };
    let v = cross3(n, u);
    let extents = |pts: &[[f64; 3]]| -> (f64, f64, f64, f64) {
        let mut u_lo = f64::INFINITY;
        let mut u_hi = f64::NEG_INFINITY;
        let mut v_lo = f64::INFINITY;
        let mut v_hi = f64::NEG_INFINITY;
        for &p in pts {
            let pu = dot3(p, u);
            let pv = dot3(p, v);
            u_lo = u_lo.min(pu);
            u_hi = u_hi.max(pu);
            v_lo = v_lo.min(pv);
            v_hi = v_hi.max(pv);
        }
        (u_lo, u_hi, v_lo, v_hi)
    };
    let (au0, au1, av0, av1) = extents(&a.verts);
    let (bu0, bu1, bv0, bv1) = extents(&b.verts);
    let ou = (au1.min(bu1) - au0.max(bu0)).max(0.0);
    let ov = (av1.min(bv1) - av0.max(bv0)).max(0.0);
    let min_area = ((au1 - au0) * (av1 - av0)).min((bu1 - bu0) * (bv1 - bv0));
    if min_area < 1e-6 {
        0.0
    } else {
        (ou * ov) / min_area
    }
}

fn find_wall_pairs(faces: &[FaceCluster]) -> Vec<SheetWall> {
    let mut used = vec![false; faces.len()];
    let mut candidates: Vec<(usize, usize, f64, f64)> = Vec::new();
    for i in 0..faces.len() {
        let Some(fa) = faces.get(i) else {
            continue;
        };
        for j in (i + 1)..faces.len() {
            let Some(fb) = faces.get(j) else {
                continue;
            };
            if dot3(fa.normal, fb.normal) > -PARALLEL_DOT_MIN {
                continue;
            }
            let sep = dot3(fa.normal, sub3(fa.origin, fb.origin)).abs();
            if !(MIN_THICKNESS_MM..=MAX_THICKNESS_MM).contains(&sep) {
                continue;
            }
            let area_ratio = fa.area.min(fb.area) / fa.area.max(fb.area).max(1e-9);
            if area_ratio < 0.35 {
                continue;
            }
            let overlap = plane_overlap_ratio(fa, fb);
            if overlap < 0.45 {
                continue;
            }
            candidates.push((i, j, sep, 0.5 * (fa.area + fb.area) * overlap));
        }
    }
    candidates.sort_by(|a, b| b.3.total_cmp(&a.3));
    let mut walls = Vec::new();
    for (i, j, sep, _) in candidates {
        if used.get(i).copied().unwrap_or(true) || used.get(j).copied().unwrap_or(true) {
            continue;
        }
        if let (Some(fa), Some(fb)) = (faces.get(i), faces.get(j)) {
            if let Some(u) = used.get_mut(i) {
                *u = true;
            }
            if let Some(u) = used.get_mut(j) {
                *u = true;
            }
            let mut verts = fa.verts.clone();
            verts.extend_from_slice(&fb.verts);
            walls.push(SheetWall {
                normal: fa.normal,
                centroid: scale3(add3(fa.origin, fb.origin), 0.5),
                area: 0.5 * (fa.area + fb.area),
                thickness_mm: sep,
                verts,
                f_a_origin: fa.origin,
                f_b_origin: fb.origin,
            });
        }
    }
    walls
}

fn estimate_k_factor(inner_radius_mm: f64, thickness_mm: f64) -> f64 {
    let ratio = if thickness_mm > 1e-6 {
        inner_radius_mm / thickness_mm
    } else {
        1.0
    };
    let k = if ratio <= 1.0 {
        0.33
    } else if ratio <= 2.0 {
        0.33 + (ratio - 1.0) * 0.07
    } else {
        0.40 + (ratio - 2.0) * 0.025
    };
    clean_mm(k.clamp(0.33, 0.45))
}

fn line_intersection_midplanes(wa: &SheetWall, wb: &SheetWall, axis: [f64; 3]) -> [f64; 3] {
    let na = wa.normal;
    let nb = wb.normal;
    let da = dot3(na, wa.centroid);
    let db = dot3(nb, wb.centroid);
    let n_dot = dot3(na, nb);
    let det = 1.0 - n_dot * n_dot;
    if det.abs() < 1e-9 {
        return scale3(add3(wa.centroid, wb.centroid), 0.5);
    }
    let ca = (da - db * n_dot) / det;
    let cb = (db - da * n_dot) / det;
    let p0 = add3(scale3(na, ca), scale3(nb, cb));
    let z_mid = 0.5 * (dot3(wa.centroid, axis) + dot3(wb.centroid, axis));
    let z0 = dot3(p0, axis);
    add3(p0, scale3(axis, z_mid - z0))
}

fn inner_radius_for_bend(
    wa: &SheetWall,
    wb: &SheetWall,
    axis: [f64; 3],
    thickness: f64,
    fillets: &[super::fillet::DetectedFillet],
) -> f64 {
    let line_pt = line_intersection_midplanes(wa, wb, axis);
    let mut matching: Vec<f64> = fillets
        .iter()
        .filter(|f| {
            !f.is_chamfer
                && dot3(f.axis, axis).abs() > 0.85
                && f.radius_mm > 0.05
                && norm3(sub3(f.center, line_pt)) < (12.0 * thickness).max(20.0)
        })
        .map(|f| f.radius_mm)
        .collect();
    if let Some(first) = matching.first().copied() {
        matching.sort_by(f64::total_cmp);
        let r_min = matching.first().copied().unwrap_or(first);
        if matching.len() >= 2 {
            return r_min;
        }
        return if r_min > thickness * 1.25 {
            (r_min - thickness).max(0.0)
        } else {
            r_min
        };
    }
    let na = if dot3(wa.normal, sub3(wb.centroid, wa.centroid)) > 0.0 {
        wa.normal
    } else {
        scale3(wa.normal, -1.0)
    };
    let nb = if dot3(wb.normal, sub3(wa.centroid, wb.centroid)) > 0.0 {
        wb.normal
    } else {
        scale3(wb.normal, -1.0)
    };
    let inner_a = if dot3(sub3(wa.f_a_origin, wa.centroid), na) > 0.0 {
        wa.f_a_origin
    } else {
        wa.f_b_origin
    };
    let inner_b = if dot3(sub3(wb.f_a_origin, wb.centroid), nb) > 0.0 {
        wb.f_a_origin
    } else {
        wb.f_b_origin
    };
    let da = dot3(na, inner_a);
    let db = dot3(nb, inner_b);
    let n_dot = dot3(na, nb);
    let det = 1.0 - n_dot * n_dot;
    if det.abs() < 1e-9 {
        return thickness;
    }
    let corner = add3(
        scale3(na, (da - db * n_dot) / det),
        scale3(nb, (db - da * n_dot) / det),
    );
    let dir_a = normalize3(cross3(axis, na)).unwrap_or([1.0, 0.0, 0.0]);
    let sign_a = if dot3(dir_a, sub3(wa.centroid, corner)) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let d_a = wa
        .verts
        .iter()
        .map(|&p| sign_a * dot3(sub3(p, corner), dir_a))
        .fold(f64::INFINITY, f64::min);
    let dir_b = normalize3(cross3(axis, nb)).unwrap_or([1.0, 0.0, 0.0]);
    let sign_b = if dot3(dir_b, sub3(wb.centroid, corner)) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let d_b = wb
        .verts
        .iter()
        .map(|&p| sign_b * dot3(sub3(p, corner), dir_b))
        .fold(f64::INFINITY, f64::min);
    let est = 0.5 * (d_a.max(0.0) + d_b.max(0.0));
    if est > 0.1 && est < 8.0 * thickness {
        est
    } else {
        thickness
    }
}

fn wall_leg_dims(wall: &SheetWall, axis: [f64; 3]) -> [f64; 2] {
    let dir = normalize3(cross3(axis, wall.normal)).unwrap_or([1.0, 0.0, 0.0]);
    let mut l_lo = f64::INFINITY;
    let mut l_hi = f64::NEG_INFINITY;
    let mut w_lo = f64::INFINITY;
    let mut w_hi = f64::NEG_INFINITY;
    for &p in &wall.verts {
        let lp = dot3(p, dir);
        let wp = dot3(p, axis);
        l_lo = l_lo.min(lp);
        l_hi = l_hi.max(lp);
        w_lo = w_lo.min(wp);
        w_hi = w_hi.max(wp);
    }
    [
        clean_mm((l_hi - l_lo).max(0.0)),
        clean_mm((w_hi - w_lo).max(0.0)),
    ]
}

fn emit_sheet_arcl(
    name: &str,
    thickness_mm: f64,
    legs: &[[f64; 2]],
    bends: &[SheetBendScan],
    flat_length_mm: f64,
) -> String {
    let mut out = String::new();
    let width_mm = legs.first().map_or(20.0, |l| l[1]).max(1.0);
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part {name} {{");
    let _w = writeln!(out, "  in thickness = {}", fmt_mm(thickness_mm));
    for (idx, leg) in legs.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(out, "  in leg{n} = {}", fmt_mm(leg[0]));
    }
    let _w = writeln!(out, "  in width = {}", fmt_mm(width_mm));
    if let Some(first) = bends.first() {
        let _w = writeln!(out, "  in bend_r = {}", fmt_mm(first.inner_radius_mm));
        let _w = writeln!(out, "  in bend_angle = {} deg", fmt_num(first.angle_deg));
        let _w = writeln!(out, "  in k_factor = {}", fmt_num(first.k_factor));
    }
    let _w = writeln!(out, "  in flat_length = {}", fmt_mm(flat_length_mm));
    let _w = writeln!(out);
    if legs.len() == 2 && bends.len() == 1 {
        let _w = writeln!(out, "  body = extrude {{");
        let _w = writeln!(out, "    length = width");
        let _w = writeln!(out, "    outline = [");
        let _w = writeln!(out, "      [0 mm, 0 mm],");
        let _w = writeln!(out, "      [leg1 + bend_r + thickness, 0 mm],");
        let _w = writeln!(out, "      [leg1 + bend_r + thickness, thickness],");
        let _w = writeln!(out, "      [thickness, thickness],");
        let _w = writeln!(out, "      [thickness, leg2 + bend_r + thickness],");
        let _w = writeln!(out, "      [0 mm, leg2 + bend_r + thickness]");
        let _w = writeln!(out, "    ]");
        let _w = writeln!(out, "  }}");
    } else {
        let _w = writeln!(out, "  body = extrude {{");
        let _w = writeln!(out, "    length = thickness");
        let _w = writeln!(out, "    outline = [");
        let _w = writeln!(out, "      [0 mm, 0 mm],");
        let _w = writeln!(out, "      [flat_length, 0 mm],");
        let _w = writeln!(out, "      [flat_length, width],");
        let _w = writeln!(out, "      [0 mm, width]");
        let _w = writeln!(out, "    ]");
        let _w = writeln!(out, "  }}");
    }
    let _w = writeln!(out, "}}");
    out
}

#[must_use]
pub fn lift_sheet_metal_scan(
    triangles: &[Triangle],
    part_name: Option<&str>,
) -> Option<SheetMetalScan> {
    let tris = extract_tris(triangles);
    if tris.len() < 4 {
        return None;
    }
    let faces = cluster_faces(&tris);
    let mut walls = find_wall_pairs(&faces);
    if walls.is_empty() {
        return None;
    }
    let max_wall_area = walls.iter().map(|w| w.area).fold(0.0_f64, f64::max);
    walls.retain(|w| w.area >= 0.08 * max_wall_area);
    let mut t_num = 0.0_f64;
    let mut t_den = 0.0_f64;
    for w in &walls {
        t_num += w.thickness_mm * w.area;
        t_den += w.area;
    }
    if t_den <= 1e-9 {
        return None;
    }
    let dominant_t = t_num / t_den;
    walls.retain(|w| (w.thickness_mm - dominant_t).abs() <= 0.3 * dominant_t);
    if walls.is_empty() {
        return None;
    }
    let thickness_mm = clean_mm(dominant_t);
    let fillets = detect_edge_fillets(triangles);
    let mut bends = Vec::new();
    let mut bend_axis_for_legs = [0.0, 0.0, 1.0];
    let mut has_axis = false;
    for i in 0..walls.len() {
        let Some(wa) = walls.get(i) else {
            continue;
        };
        for j in (i + 1)..walls.len() {
            let Some(wb) = walls.get(j) else {
                continue;
            };
            if dot3(wa.normal, wb.normal).abs() > 0.96 {
                continue;
            }
            let Some(axis) = normalize3(cross3(wa.normal, wb.normal)).map(canonical_axis) else {
                continue;
            };
            if !has_axis {
                bend_axis_for_legs = axis;
                has_axis = true;
            }
            let side_a = if dot3(wa.normal, sub3(wb.centroid, wa.centroid)) > 0.0 {
                wa.normal
            } else {
                scale3(wa.normal, -1.0)
            };
            let side_b = if dot3(wb.normal, sub3(wa.centroid, wb.centroid)) > 0.0 {
                wb.normal
            } else {
                scale3(wb.normal, -1.0)
            };
            let angle_deg = dot3(side_a, side_b).clamp(-1.0, 1.0).acos().to_degrees();
            if !(15.0..=165.0).contains(&angle_deg) {
                continue;
            }
            let inner_r = inner_radius_for_bend(wa, wb, axis, dominant_t, &fillets);
            let k_factor = estimate_k_factor(inner_r, dominant_t);
            let origin = line_intersection_midplanes(wa, wb, axis);
            bends.push(SheetBendScan {
                angle_deg: clean_mm(angle_deg),
                inner_radius_mm: clean_mm(inner_r),
                k_factor,
                bend_axis: [clean_mm(axis[0]), clean_mm(axis[1]), clean_mm(axis[2])],
                line_origin: [
                    clean_mm(origin[0]),
                    clean_mm(origin[1]),
                    clean_mm(origin[2]),
                ],
            });
        }
    }
    if bends.is_empty() {
        return None;
    }
    let legs: Vec<[f64; 2]> = walls
        .iter()
        .map(|w| wall_leg_dims(w, bend_axis_for_legs))
        .collect();
    let legs_sum: f64 = legs.iter().map(|l| l[0]).sum();
    let ba_sum: f64 = bends
        .iter()
        .map(|b| b.angle_deg.to_radians() * (b.inner_radius_mm + b.k_factor * thickness_mm))
        .sum();
    let flat_length_mm = clean_mm(legs_sum + ba_sum);
    let name = sanitize_name(part_name.unwrap_or("sheet_bracket"));
    let arcl = emit_sheet_arcl(&name, thickness_mm, &legs, &bends, flat_length_mm);
    Some(SheetMetalScan {
        thickness_mm,
        legs,
        bends,
        flat_length_mm,
        arcl,
    })
}
