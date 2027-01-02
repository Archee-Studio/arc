use std::borrow::Cow;
use std::collections::HashMap;

use arc_kernel::mesh::{Brep, Line, Surface};

fn resolve_vertex(remap: &[usize], mut v: usize) -> usize {
    for _ in 0..16 {
        let Some(&next) = remap.get(v) else { break };
        if next == v {
            break;
        }
        v = next;
    }
    v
}

pub(super) fn collapse_cap_hairpins(brep: &Brep) -> Cow<'_, Brep> {
    let n_corners = brep.corners.len();
    let mut remap: Vec<usize> = (0..n_corners).collect();
    let mut found = 0_usize;
    let directed = |ei: usize, along: bool| -> Option<(usize, usize)> {
        let e = brep.edges.get(ei)?;
        Some(if along { e.ends } else { (e.ends.1, e.ends.0) })
    };
    for shell in &brep.shells {
        for face in &shell.faces {
            if !matches!(face.surface, Surface::Plane { .. }) {
                continue;
            }
            for ring in &face.loops {
                let m = ring.len();
                if m <= 16 {
                    continue;
                }
                for i in 0..m {
                    let (Some(&(ea, sa)), Some(&(eb, sb))) = (ring.get(i), ring.get((i + 1) % m))
                    else {
                        continue;
                    };
                    let (Some((u0, vm1)), Some((vm2, w0))) =
                        (directed(ea, sa), directed(eb, sb))
                    else {
                        continue;
                    };
                    if vm1 != vm2 {
                        continue;
                    }
                    let u = resolve_vertex(&remap, u0);
                    let vm = resolve_vertex(&remap, vm1);
                    let w = resolve_vertex(&remap, w0);
                    if u == vm || vm == w || u == w {
                        continue;
                    }
                    let (Some(&pu), Some(&pm), Some(&pw)) =
                        (brep.corners.get(u), brep.corners.get(vm), brep.corners.get(w))
                    else {
                        continue;
                    };
                    let d1 = pm - pu;
                    let d2 = pw - pm;
                    let l1 = d1.size();
                    let l2 = d2.size();
                    let gap = (pw - pu).size();
                    if l1 > 0.0
                        && l1 < 0.02
                        && l2 > 0.0
                        && l2 < 0.02
                        && gap < 0.01
                        && (d1 * (1.0 / l1)).dot(d2 * (1.0 / l2)) < -0.5
                    {
                        if let Some(slot) = remap.get_mut(vm) {
                            *slot = u;
                        }
                        if let Some(slot) = remap.get_mut(w) {
                            *slot = u;
                        }
                        found += 1;
                    }
                }
            }
        }
    }
    if found == 0 {
        return Cow::Borrowed(brep);
    }
    let mut out = brep.clone();
    let mut drop_edge = vec![false; out.edges.len()];
    for (ei, edge) in out.edges.iter_mut().enumerate() {
        let a = resolve_vertex(&remap, edge.ends.0);
        let b = resolve_vertex(&remap, edge.ends.1);
        let changed = a != edge.ends.0 || b != edge.ends.1;
        if !changed {
            continue;
        }
        edge.ends = (a, b);
        if let (Some(&pa), Some(&pb)) = (out.corners.get(a), out.corners.get(b)) {
            if let Some(first) = edge.points.first_mut() {
                *first = pa;
            }
            if let Some(last) = edge.points.last_mut() {
                *last = pb;
            }
        }
        if a == b
            && matches!(edge.line, Line::Straight | Line::Free)
            && let Some(slot) = drop_edge.get_mut(ei)
        {
            *slot = true;
        }
    }
    for shell in &mut out.shells {
        shell.faces.retain_mut(|face| {
            face.loops.retain_mut(|ring| {
                ring.retain(|&(ei, _)| !drop_edge.get(ei).copied().unwrap_or(false));
                !ring.is_empty()
            });
            !face.loops.is_empty()
        });
        let mut edge_remap: HashMap<usize, (usize, bool)> = HashMap::new();
        let resolve_e = |map: &HashMap<usize, (usize, bool)>, mut ei: usize| -> (usize, bool) {
            let mut flip = false;
            for _ in 0..32 {
                let Some(&(ne, f)) = map.get(&ei) else { break };
                if ne == ei {
                    break;
                }
                ei = ne;
                flip ^= f;
            }
            (ei, flip)
        };
        let mut changed = true;
        while changed {
            changed = false;
            let mut drop_face = vec![false; shell.faces.len()];
            for (fi, face) in shell.faces.iter().enumerate() {
                if face.loops.len() != 1 {
                    continue;
                }
                let Some(ring) = face.loops.first() else { continue };
                if ring.len() != 2 {
                    continue;
                }
                let (Some(&(e0_raw, s0_raw)), Some(&(e1_raw, s1_raw))) =
                    (ring.first(), ring.get(1))
                else {
                    continue;
                };
                let (e0, f0) = resolve_e(&edge_remap, e0_raw);
                let (e1, f1) = resolve_e(&edge_remap, e1_raw);
                let s0 = s0_raw ^ f0;
                let s1 = s1_raw ^ f1;
                if e0 == e1 {
                    if let Some(slot) = drop_face.get_mut(fi) {
                        *slot = true;
                    }
                    changed = true;
                    continue;
                }
                let (Some(ed0), Some(ed1)) = (out.edges.get(e0), out.edges.get(e1)) else {
                    continue;
                };
                let same_dir = ed0.ends == ed1.ends;
                let opp_dir = ed0.ends == (ed1.ends.1, ed1.ends.0);
                if same_dir || opp_dir {
                    let flip = s0 == s1;
                    edge_remap.insert(e1, (e0, flip));
                    if let Some(slot) = drop_face.get_mut(fi) {
                        *slot = true;
                    }
                    changed = true;
                }
            }
            if changed {
                let mut idx = 0_usize;
                shell.faces.retain_mut(|face| {
                    let keep = !drop_face.get(idx).copied().unwrap_or(false);
                    idx += 1;
                    if keep {
                        for ring in &mut face.loops {
                            for item in ring {
                                let (ne, flip) = resolve_e(&edge_remap, item.0);
                                *item = (ne, item.1 ^ flip);
                            }
                        }
                    }
                    keep
                });
            }
        }
        shell.faces.retain_mut(|face| {
            face.loops.retain(|ring| !ring.is_empty());
            if face.loops.is_empty() {
                return false;
            }
            if matches!(face.surface, Surface::Plane { .. }) {
                let total_edges: usize = face.loops.iter().map(Vec::len).sum();
                let single_circle = face.loops.iter().any(|r| {
                    r.len() == 1
                        && r.first().is_some_and(|&(ei, _)| {
                            out.edges.get(ei).is_some_and(|e| matches!(e.line, Line::Circle { .. }))
                        })
                });
                if total_edges < 3 && !single_circle {
                    return false;
                }
            }
            true
        });
    }
    Cow::Owned(out)
}

