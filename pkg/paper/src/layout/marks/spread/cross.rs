pub(crate) use crate::layout::check::clash::Rule;
pub(crate) use crate::ink::flat::P2;

pub(crate) fn crossed(one: &Rule, two: &Rule) -> bool {
    let (p, q) = (
        P2::new(one.b.x - one.a.x, one.b.y - one.a.y),
        P2::new(two.b.x - two.a.x, two.b.y - two.a.y),
    );
    let det = p.x.mul_add(q.y, -(p.y * q.x));
    if det.abs() < 1e-9 {
        return false;
    }
    let by = P2::new(two.a.x - one.a.x, two.a.y - one.a.y);
    let s = by.x.mul_add(q.y, -(by.y * q.x)) / det;
    let t = by.x.mul_add(p.y, -(by.y * p.x)) / det;
    let edge = 0.3 / one.a.to(one.b).max(0.6);
    s > edge && s < 1.0 - edge && (0.0..=1.0).contains(&t)
}
