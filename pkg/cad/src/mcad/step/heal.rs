use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::mesh::{Brep, Edge, Face, Line, Shell};
use arc_kernel::solid::V3;

const STRAIGHT_RADIUS_LIMIT: f64 = 1e5;
const STRAIGHT_SAG_LIMIT: f64 = 5e-4;
const STRAIGHT_RATIO_LIMIT: f64 = 1e-3;
const STRAIGHT_FIT_TOL: f64 = 5e-3;
const DUP_QUANT: f64 = 1e3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CircleKey {
    cx: i64,
    cy: i64,
    cz: i64,
    r: i64,
}

fn quant(v: f64) -> i64 {
    let scaled = (v * DUP_QUANT).round();
    if !scaled.is_finite() {
        return 0;
    }
    let clamped = scaled.clamp(-9.0e15, 9.0e15);
    format!("{clamped:.0}").parse::<i64>().unwrap_or(0)
}

fn circle_key(at: V3, radius: f64) -> CircleKey {
    CircleKey {
        cx: quant(at.x),
        cy: quant(at.y),
        cz: quant(at.z),
        r: quant(radius),
    }
}

fn point_to_segment_dist(p: V3, a: V3, b: V3) -> f64 {
    let ab = b - a;
    let ab_len2 = ab.dot(ab);
    if ab_len2 <= 1e-24 {
        return (p - a).size();
    }
    let t = ((p - a).dot(ab) / ab_len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).size()
}

fn is_degenerate_circle(edge: &Edge, at: V3, radius: f64) -> bool {
    if edge.ends.0 == edge.ends.1 || !radius.is_finite() || radius <= 50.0 {
        return false;
    }
    let (Some(&first), Some(&last)) = (edge.points.first(), edge.points.last()) else {
        return false;
    };
    let chord = (last - first).size();
    if !chord.is_finite() || chord <= 1e-9 || chord >= 2.0 * radius {
        return false;
    }
    let half = chord * 0.5;
    let sag = radius - (radius * radius - half * half).max(0.0).sqrt();
    let extreme = radius >= STRAIGHT_RADIUS_LIMIT && chord / radius <= STRAIGHT_RATIO_LIMIT;
    let flat = sag <= STRAIGHT_SAG_LIMIT;
    if !extreme && !flat {
        return false;
    }
    if edge.points.len() > 2 && !extreme {
        return edge
            .points
            .iter()
            .all(|&p| point_to_segment_dist(p, first, last) <= STRAIGHT_FIT_TOL);
    }
    let _ = at;
    true
}

fn single_circle_edge(face: &Face, edges: &[Edge]) -> Option<(usize, CircleKey)> {
    if face.loops.len() != 1 {
        return None;
    }
    let ring = face.loops.first()?;
    if ring.len() != 1 {
        return None;
    }
    let (edge_idx, _) = *ring.first()?;
    let edge = edges.get(edge_idx)?;
    if edge.ends.0 != edge.ends.1 {
        return None;
    }
    match edge.line {
        Line::Circle { at, radius, .. } => Some((edge_idx, circle_key(at, radius))),
        Line::Straight | Line::Free => None,
    }
}

fn dedup_shell_circle_loops(shell: &Shell, edges: &[Edge]) -> Shell {
    let mut edge_faces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (fi, face) in shell.faces.iter().enumerate() {
        for ring in &face.loops {
            for &(ei, _) in ring {
                edge_faces.entry(ei).or_default().push(fi);
            }
        }
    }

    let disk_key: Vec<Option<CircleKey>> = shell
        .faces
        .iter()
        .map(|f| single_circle_edge(f, edges).map(|(_, k)| k))
        .collect();

    let mut dropped_faces: BTreeSet<usize> = BTreeSet::new();
    let mut new_faces: Vec<Face> = Vec::with_capacity(shell.faces.len());
    let mut face_loop_updates: BTreeMap<usize, Vec<Vec<(usize, bool)>>> = BTreeMap::new();

    for (fi, face) in shell.faces.iter().enumerate() {
        if face.loops.len() <= 2 {
            continue;
        }
        let mut seen: BTreeSet<CircleKey> = BTreeSet::new();
        let mut kept: Vec<Vec<(usize, bool)>> = Vec::with_capacity(face.loops.len());
        let mut changed = false;
        for ring in &face.loops {
            let dup = if ring.len() == 1
                && let Some(&(ei, _)) = ring.first()
                && let Some(edge) = edges.get(ei)
                && edge.ends.0 == edge.ends.1
                && let Line::Circle { at, radius, .. } = edge.line
            {
                let key = circle_key(at, radius);
                let partner_is_disk = edge_faces.get(&ei).is_some_and(|fs| {
                    fs.iter()
                        .filter(|&&pf| pf != fi)
                        .all(|&pf| disk_key.get(pf).is_some_and(Option::is_some))
                });
                if partner_is_disk && !seen.insert(key) {
                    if let Some(fs) = edge_faces.get(&ei) {
                        for &pf in fs {
                            if pf != fi {
                                let _ = dropped_faces.insert(pf);
                            }
                        }
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if dup {
                changed = true;
            } else {
                kept.push(ring.clone());
            }
        }
        if changed {
            let _ = face_loop_updates.insert(fi, kept);
        }
    }

    for (fi, face) in shell.faces.iter().enumerate() {
        if dropped_faces.contains(&fi) {
            continue;
        }
        let loops = face_loop_updates
            .remove(&fi)
            .unwrap_or_else(|| face.loops.clone());
        new_faces.push(Face {
            surface: face.surface,
            outward: face.outward,
            loops,
        });
    }

    Shell {
        faces: new_faces,
        low: shell.low,
        high: shell.high,
        volume: shell.volume,
    }
}

pub(crate) fn heal_brep(brep: &Brep) -> Brep {
    let mut edges = brep.edges.clone();
    for edge in &mut edges {
        if let Line::Circle { at, radius, .. } = edge.line
            && is_degenerate_circle(edge, at, radius)
        {
            edge.line = Line::Straight;
        }
    }
    let shells = brep
        .shells
        .iter()
        .map(|shell| dedup_shell_circle_loops(shell, &edges))
        .collect();
    Brep {
        corners: brep.corners.clone(),
        edges,
        shells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_kernel::mesh::Surface;

    #[test]
    fn heal_brep_straightens_huge_circle_and_dedups_closed_circle_loops() {
        let cyl = Surface::Cylinder { at: V3::default(), axis: V3::Z, radius: 10.0 };
        let pln = Surface::Plane { at: V3::default(), normal: V3::Z };
        let huge = Edge {
            ends: (0, 1),
            points: vec![V3::new(0.0, 0.0, 0.0), V3::new(520.0, 0.0, 0.0)],
            line: Line::Circle { at: V3::new(260.0, -1_600_000.0, 0.0), normal: V3::Z, radius: 1_600_000.0 },
        };
        let mk_circ = |idx: usize| Edge {
            ends: (idx, idx),
            points: vec![V3::new(10.0, 0.0, 0.0)],
            line: Line::Circle { at: V3::default(), normal: V3::Z, radius: 10.0 },
        };
        let brep = Brep {
            corners: vec![V3::new(0.0, 0.0, 0.0), V3::new(520.0, 0.0, 0.0), V3::new(10.0, 0.0, 0.0), V3::new(10.0, 0.0, 0.0), V3::new(10.0, 0.0, 0.0)],
            edges: vec![huge, mk_circ(2), mk_circ(3), mk_circ(4)],
            shells: vec![Shell {
                faces: vec![
                    Face { surface: cyl, outward: true, loops: vec![vec![(1, true)], vec![(2, true)], vec![(3, true)]] },
                    Face { surface: pln, outward: false, loops: vec![vec![(1, false)]] },
                    Face { surface: pln, outward: false, loops: vec![vec![(2, false)]] },
                    Face { surface: pln, outward: false, loops: vec![vec![(3, false)]] },
                ],
                low: V3::new(-10.0, -10.0, 0.0),
                high: V3::new(10.0, 10.0, 10.0),
                volume: 100.0,
            }],
        };
        let healed = heal_brep(&brep);
        assert!(matches!(healed.edges.first().map(|e| &e.line), Some(Line::Straight)));
        let shell = healed.shells.first();
        assert_eq!(shell.map(|s| s.faces.len()), Some(2));
        assert_eq!(shell.and_then(|s| s.faces.first()).map(|f| f.loops.len()), Some(1));
    }
}
