use crate::project::view::lines::join::{End, Seg};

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
        let twin = kept.iter().position(|other| {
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
        match twin {
            None => kept.push(seg),
            Some(index) => {
                let wide = |own: &Seg| own.ends == (End::Extend, End::Extend);
                if let Some(other) = kept.get_mut(index).filter(|other| wide(other) && wide(&seg)) {
                    let along = |v: crate::ink::flat::P2| {
                        crate::ink::flat::P2::new(v.x - other.a.x, v.y - other.a.y)
                            .dot(other.a.way(other.b))
                    };
                    let (long, from) = (other.a.to(other.b), other.a);
                    let way = from.way(other.b);
                    let (low, high) = [seg.a, seg.b]
                        .into_iter()
                        .map(along)
                        .fold((0.0_f64, long), |(low, high), t| (low.min(t), high.max(t)));
                    other.a = from.along(way, low);
                    other.b = from.along(way, high);
                }
            }
        }
    }
    kept
}
