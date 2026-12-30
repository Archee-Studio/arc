use crate::project::view::lines::join::Seg;

const APART: f64 = 1.5;
const SHARED: f64 = 0.5;
const SKEW: f64 = 1e-3;

pub(super) fn single(mut segs: Vec<Seg>, scale: f64) -> Vec<Seg> {
    if !(scale.is_finite() && scale > 0.0) {
        return segs;
    }
    segs.sort_by(|a, b| b.a.to(b.b).total_cmp(&a.a.to(a.b)));
    let mut kept: Vec<Seg> = Vec::new();
    for seg in segs {
        let len = seg.a.to(seg.b);
        let way = seg.a.way(seg.b);
        let twin = kept.iter().any(|other| {
            let (p, q) = (other.a, other.b);
            let off = |v: crate::ink::flat::P2| {
                crate::ink::flat::P2::new(v.x - seg.a.x, v.y - seg.a.y)
            };
            let across = |v| off(v).dot(way.left());
            let along = |v| off(v).dot(way);
            let skew = p.way(q).dot(way.left()).abs();
            let apart = across(p).abs().max(across(q).abs()) * scale;
            let (lo, hi) = (along(p).min(along(q)), along(p).max(along(q)));
            let shared = hi.min(len) - lo.max(0.0);
            skew < SKEW && apart < APART && (across(p) - across(q)).abs() < SKEW && shared > SHARED * len
        });
        if !twin {
            kept.push(seg);
        }
    }
    kept
}
