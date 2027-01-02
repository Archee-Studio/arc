use arc_kernel::solid::{Body, Box3, Leaf, Shape, V3};

use crate::layout::marks::{Base, Size, Written};
use crate::project::part::fastener::regular_hex;

const LEAST: f64 = 2.0;
const LEVEL: f64 = 1e-6;
const NEAR: f64 = 1e-2;
const LOCAL_SPAN: f64 = 0.30;
const MIN_SPLIT_FRAC: f64 = 0.03;
const MAX_SPLIT_FRAC: f64 = 0.40;
const CAVITY_VOL_FRAC: f64 = 0.20;
const AXLE_CHILD_VOL: f64 = 0.25;
const AXES: [V3; 3] = [V3::X, V3::Y, V3::Z];

#[derive(Clone, Copy)]
enum SpanKind {
    Outer,
    Cavity,
}

#[derive(Clone, Copy)]
enum End {
    Low,
    High,
}

fn volume(bounds: Box3) -> f64 {
    let size = bounds.size();
    size.x * size.y * size.z
}

fn emit_span(
    (a, b): (V3, V3),
    around: Box3,
    kind: SpanKind,
    written: &Written,
    out: &mut Vec<Size>,
) {
    let value = ((b - a).size() * 1e4).round() / 1e4;
    if value <= LEAST {
        return;
    }
    out.push(Size::Span {
        a,
        b,
        around,
        label: written.length(value),
        value,
        cut: matches!(kind, SpanKind::Cavity),
        base: Base::default(),
    });
}

fn on_axle(body: &Body, bodies: &[Body], owners: &[usize]) -> bool {
    let Some(bounds) = body.bounds() else {
        return true;
    };
    let vol = volume(bounds);
    owners.iter().any(|&idx| {
        let Some(other) = bodies.get(idx).and_then(Body::bounds) else {
            return false;
        };
        other.meets(&bounds, NEAR) && vol < AXLE_CHILD_VOL * volume(other)
    })
}

fn fixed_indices(bodies: &[Body], groups: &[&[usize]], owners: &[usize]) -> Vec<usize> {
    (0..bodies.len())
        .filter(|&idx| {
            !groups.iter().any(|group| group.contains(&idx))
                && bodies
                    .get(idx)
                    .is_some_and(|body| !on_axle(body, bodies, owners))
        })
        .collect()
}

fn bounds_of(bodies: &[Body], indices: &[usize]) -> Option<Box3> {
    indices
        .iter()
        .filter_map(|&idx| bodies.get(idx)?.bounds())
        .reduce(|a, b| a.joined(&b))
}

fn fixed_spans(
    bodies: &[Body],
    indices: &[usize],
    fixed: Box3,
    reach: Box3,
    written: &Written,
    out: &mut Vec<Size>,
) {
    for way in AXES {
        let fixed_lo = fixed.low.dot(way);
        let fixed_hi = fixed.high.dot(way);
        let fixed_len = fixed_hi - fixed_lo;
        let reach_len = reach.high.dot(way) - reach.low.dot(way);
        if fixed_len > LEAST && reach_len - fixed_len > LEAST {
            let anchor = indices
                .iter()
                .filter_map(|&idx| bodies.get(idx))
                .flat_map(|body| body.leaves.iter().filter(|leaf| !leaf.cut))
                .find(|leaf| {
                    (leaf.bounds.low.dot(way) - fixed_lo).abs() < NEAR
                        || (leaf.bounds.high.dot(way) - fixed_hi).abs() < NEAR
                })
                .map_or(fixed, |leaf| leaf.bounds);
            let mid = anchor.middle();
            let perp = mid - way * mid.dot(way);
            emit_span(
                (perp + way * fixed_lo, perp + way * fixed_hi),
                fixed,
                SpanKind::Outer,
                written,
                out,
            );
        }
    }
}

fn perp_axes(way: V3) -> (V3, V3) {
    if way.x.abs() > 0.5 {
        (V3::Y, V3::Z)
    } else if way.y.abs() > 0.5 {
        (V3::X, V3::Z)
    } else {
        (V3::X, V3::Y)
    }
}

fn is_major(leaf: &Leaf, (u, v): (V3, V3), (span_u, span_v): (f64, f64)) -> bool {
    let size = leaf.bounds.size();
    size.dot(u) >= LOCAL_SPAN * span_u || size.dot(v) >= LOCAL_SPAN * span_v
}

fn local_end<'a>(
    solids: &[&'a Leaf],
    way: V3,
    (u, v): (V3, V3),
    (span_u, span_v): (f64, f64),
    (major_lo, major_hi): (f64, f64),
    env_end: f64,
    end: End,
) -> Option<&'a Leaf> {
    let main_span = major_hi - major_lo;
    let gap = match end {
        End::High => env_end - major_hi,
        End::Low => major_lo - env_end,
    };
    if gap <= LEAST
        || main_span <= LEAST
        || gap < MIN_SPLIT_FRAC * main_span
        || gap > MAX_SPLIT_FRAC * main_span
    {
        return None;
    }
    solids
        .iter()
        .copied()
        .filter(|leaf| !is_major(leaf, (u, v), (span_u, span_v)))
        .filter(|leaf| match end {
            End::High => {
                leaf.bounds.low.dot(way) <= major_hi + NEAR
                    && leaf.bounds.high.dot(way) > major_hi + LEAST
            }
            End::Low => {
                leaf.bounds.high.dot(way) >= major_lo - NEAR
                    && leaf.bounds.low.dot(way) < major_lo - LEAST
            }
        })
        .max_by(|a, b| {
            let tip = |leaf: &Leaf| match end {
                End::High => leaf.bounds.high.dot(way),
                End::Low => -leaf.bounds.low.dot(way),
            };
            tip(a).total_cmp(&tip(b)).then_with(|| {
                a.bounds
                    .size()
                    .dot(way)
                    .total_cmp(&b.bounds.size().dot(way))
            })
        })
}

fn screw(body: &Body) -> bool {
    body.leaves.iter().any(|leaf| match &leaf.shape {
        Shape::Extrude { outline, .. } => !leaf.cut && regular_hex(outline).is_some(),
        Shape::Turn { .. } | Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => false,
    })
}

fn crest_splits(
    bodies: &[Body],
    indices: &[usize],
    env: Box3,
    written: &Written,
    out: &mut Vec<Size>,
) {
    let solids: Vec<&Leaf> = indices
        .iter()
        .filter_map(|&idx| bodies.get(idx))
        .filter(|body| !screw(body))
        .flat_map(|body| body.leaves.iter().filter(|leaf| !leaf.cut))
        .collect();
    if solids.is_empty() {
        return;
    }
    for way in [V3::Z, V3::X, V3::Y] {
        let (u, v) = perp_axes(way);
        let env_size = env.size();
        let (span_u, span_v) = (env_size.dot(u), env_size.dot(v));
        if span_u <= LEAST || span_v <= LEAST {
            continue;
        }
        let mut major_lo = f64::INFINITY;
        let mut major_hi = f64::NEG_INFINITY;
        for leaf in &solids {
            if is_major(leaf, (u, v), (span_u, span_v)) {
                major_lo = major_lo.min(leaf.bounds.low.dot(way));
                major_hi = major_hi.max(leaf.bounds.high.dot(way));
            }
        }
        if !major_lo.is_finite() || !major_hi.is_finite() {
            continue;
        }
        let (env_lo, env_hi) = (env.low.dot(way), env.high.dot(way));
        let low_leaf = local_end(
            &solids,
            way,
            (u, v),
            (span_u, span_v),
            (major_lo, major_hi),
            env_lo,
            End::Low,
        );
        let high_leaf = local_end(
            &solids,
            way,
            (u, v),
            (span_u, span_v),
            (major_lo, major_hi),
            env_hi,
            End::High,
        );
        if low_leaf.is_none() && high_leaf.is_none() {
            continue;
        }
        let core_lo = if low_leaf.is_some() { major_lo } else { env_lo };
        let core_hi = if high_leaf.is_some() {
            major_hi
        } else {
            env_hi
        };
        let anchor = high_leaf.or(low_leaf).map_or(env, |leaf| leaf.bounds);
        let mid = anchor.middle();
        let perp = mid - way * mid.dot(way);
        emit_span(
            (perp + way * core_lo, perp + way * core_hi),
            env,
            SpanKind::Outer,
            written,
            out,
        );
        if let Some(leaf) = low_leaf {
            let lmid = leaf.bounds.middle();
            let lperp = lmid - way * lmid.dot(way);
            emit_span(
                (lperp + way * env_lo, lperp + way * major_lo),
                leaf.bounds,
                SpanKind::Outer,
                written,
                out,
            );
        }
        if let Some(leaf) = high_leaf {
            let hmid = leaf.bounds.middle();
            let hperp = hmid - way * hmid.dot(way);
            emit_span(
                (hperp + way * major_hi, hperp + way * env_hi),
                leaf.bounds,
                SpanKind::Outer,
                written,
                out,
            );
        }
    }
}

fn aligned_axis(way: V3) -> Option<V3> {
    AXES.into_iter()
        .find(|axis| way.dot(*axis).abs() > 1.0 - LEVEL)
}

fn cavity_spans(bodies: &[Body], indices: &[usize], written: &Written, out: &mut Vec<Size>) {
    let mut best: [Option<(f64, Box3, f64, f64)>; 3] = [None, None, None];
    for &idx in indices {
        let Some(body) = bodies.get(idx) else {
            continue;
        };
        let Some(main_solid) = body
            .leaves
            .iter()
            .filter(|leaf| !leaf.cut)
            .max_by(|a, b| volume(a.bounds).total_cmp(&volume(b.bounds)))
        else {
            continue;
        };
        let main_vol = volume(main_solid.bounds);
        if main_vol <= 0.0 {
            continue;
        }
        for leaf in body.leaves.iter().filter(|leaf| leaf.cut) {
            let Shape::Extrude { length, .. } = &leaf.shape else {
                continue;
            };
            if *length <= LEAST {
                continue;
            }
            let Some(axis) = aligned_axis(leaf.pose.x) else {
                continue;
            };
            let Some(slot_idx) = AXES.iter().position(|known| known.dot(axis).abs() > 0.5) else {
                continue;
            };
            let vol = volume(leaf.bounds);
            if vol < CAVITY_VOL_FRAC * main_vol {
                continue;
            }
            let (cut_lo, cut_hi) = (leaf.bounds.low.dot(axis), leaf.bounds.high.dot(axis));
            let (sol_lo, sol_hi) = (
                main_solid.bounds.low.dot(axis),
                main_solid.bounds.high.dot(axis),
            );
            if cut_lo <= sol_lo + LEAST || cut_hi >= sol_hi - LEAST {
                continue;
            }
            let Some(slot) = best.get_mut(slot_idx) else {
                continue;
            };
            if slot.is_none_or(|(prev_vol, ..)| vol > prev_vol) {
                *slot = Some((vol, leaf.bounds, cut_lo, cut_hi));
            }
        }
    }
    for (axis, found) in AXES.into_iter().zip(best) {
        let Some((_, bounds, lo, hi)) = found else {
            continue;
        };
        let mid = bounds.middle();
        let perp = mid - axis * mid.dot(axis);
        emit_span(
            (perp + axis * lo, perp + axis * hi),
            bounds,
            SpanKind::Cavity,
            written,
            out,
        );
    }
}

pub(crate) fn sizes(
    bodies: &[Body],
    groups: &[&[usize]],
    owners: &[usize],
    reach: Box3,
    written: &Written,
    out: &mut Vec<Size>,
) {
    let indices = fixed_indices(bodies, groups, owners);
    let Some(fixed) = bounds_of(bodies, &indices) else {
        return;
    };
    fixed_spans(bodies, &indices, fixed, reach, written, out);
    crest_splits(bodies, &indices, fixed, written, out);
    cavity_spans(bodies, &indices, written, out);
}
