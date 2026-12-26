use arc_design::{Design, Value};
use arc_solid::{Body, Box3, Leaf, Shape};

use crate::ask::note::{Note, note};
use crate::verify::dupe::sorted3;
use crate::verify::under;

const DIM_TOL: f64 = 1.5;

fn parse_triple(code: &str) -> Option<[f64; 3]> {
    let normalized = code.replace(['×', 'X'], "x");
    let mut parts = normalized.split('x');
    let a = parts.next()?.trim().parse::<f64>().ok()?;
    let b = parts.next()?.trim().parse::<f64>().ok()?;
    let c = parts.next()?.trim().parse::<f64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let vals = [a, b, c];
    vals.iter()
        .all(|v| v.is_finite() && *v > 0.0)
        .then_some(vals)
}

fn local_bounds(leaves: &[&Leaf]) -> Option<Box3> {
    let first = leaves.first()?;
    let inv = first.pose.inverse();
    let mut pts = Vec::with_capacity(leaves.len() * 8);
    for leaf in leaves {
        let rel = inv.then(&leaf.pose);
        let box3 = leaf.shape.bounds();
        for corner in box3.corners() {
            pts.push(rel.apply(corner));
        }
    }
    Box3::around(pts)
}

fn max_delta(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0])
        .abs()
        .max((a[1] - b[1]).abs())
        .max((a[2] - b[2]).abs())
}

fn annular_triple(leaves: &[&Leaf]) -> Option<[f64; 3]> {
    let first = leaves.first()?;
    let axis = first.pose.x.unit();
    let mut x_lo = f64::INFINITY;
    let mut x_hi = f64::NEG_INFINITY;
    let mut r_in = f64::INFINITY;
    let mut r_out = f64::NEG_INFINITY;
    for leaf in leaves {
        let Shape::Turn { outline, .. } = &leaf.shape else {
            return None;
        };
        if axis.cross(leaf.pose.x.unit()).size() > 1e-3 {
            return None;
        }
        let ((lo, inner), (hi, outer)) = outline.bounds();
        let shift = (leaf.pose.at - first.pose.at).dot(axis);
        x_lo = x_lo.min(shift + lo);
        x_hi = x_hi.max(shift + hi);
        r_in = r_in.min(inner);
        r_out = r_out.max(outer);
    }
    if r_in <= 0.1 || r_out <= r_in || x_hi <= x_lo {
        return None;
    }
    Some(sorted3([2.0 * r_in, 2.0 * r_out, x_hi - x_lo]))
}

pub(crate) fn check(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        for field in ["code", "item_code", "bom_code"] {
            let Some(code) = node.fact(field).and_then(Value::text) else {
                continue;
            };
            let Some(want_raw) = parse_triple(code) else {
                continue;
            };
            let leaves: Vec<&Leaf> = bodies
                .iter()
                .flat_map(|body| body.leaves.iter())
                .filter(|leaf| !leaf.cut && under(&leaf.path, &node.path))
                .collect();
            let Some(bounds) = local_bounds(&leaves) else {
                continue;
            };
            let size = bounds.size();
            let got = sorted3([size.x, size.y, size.z]);
            let want = sorted3(want_raw);
            let ring_diff = annular_triple(&leaves).map(|ring| max_delta(want, ring));
            let max_diff =
                ring_diff.map_or_else(|| max_delta(want, got), |rd| rd.min(max_delta(want, got)));
            if max_diff > DIM_TOL {
                out.push(note(
                    design,
                    &node.path,
                    format!(
                        "{field} \"{code}\" does not match 3D size {:.1}x{:.1}x{:.1} mm (max delta {max_diff:.1} mm)",
                        got[0], got[1], got[2]
                    ),
                    "update the part code or dimensions so the BOM entry matches the solid",
                ));
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "code.test.rs"]
mod tests;
