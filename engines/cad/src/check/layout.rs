use super::Told;
use crate::clash::{Page, Plate};
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Item, Sheet, turned};

pub(super) const OVERLAP_INSET: f64 = 0.5;
pub(super) const SAME_ANCHOR: f64 = 0.5;
pub(super) const FRAME_TOL: f64 = 0.5;
const JOIN_TOL: f64 = 0.25;
pub(super) const PART: &str = "ARC_PART";

fn written(plate: &Plate) -> bool {
    plate.label().chars().any(char::is_alphanumeric)
}

pub(super) fn item_plates(items: &[Item]) -> Vec<(usize, Plate)> {
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let page = Page::of(std::slice::from_ref(item));
        for plate in page.plates {
            if written(&plate) {
                out.push((index, plate));
            }
        }
    }
    out
}

pub(super) fn same_label(one: &Plate, two: &Plate) -> bool {
    one.center().to(two.center()) < SAME_ANCHOR && one.label() == two.label()
}

pub(super) fn sorted_boxes(it: impl IntoIterator<Item = (usize, Box2)>) -> Vec<(usize, Box2)> {
    let mut v: Vec<_> = it.into_iter().collect();
    v.sort_by(|a, b| a.1.low.x.total_cmp(&b.1.low.x));
    v
}

pub(super) fn sweep_pairs(boxes: &[(usize, Box2)], mut hit: impl FnMut(usize, usize)) {
    for (p, &(i, a)) in boxes.iter().enumerate() {
        for &(j, _) in boxes
            .iter()
            .skip(p + 1)
            .take_while(|x| x.1.low.x < a.high.x)
        {
            hit(i, j);
        }
    }
}

pub(super) fn sweep_cross(
    left: &[(usize, Box2)],
    right: &[(usize, Box2)],
    mut hit: impl FnMut(usize, usize),
) {
    let (mut l, mut r) = (0, 0);
    while let (Some(&(i, a)), Some(&(j, b))) = (left.get(l), right.get(r)) {
        if a.low.x <= b.low.x {
            for &(rj, _) in right.iter().skip(r).take_while(|x| x.1.low.x < a.high.x) {
                hit(i, rj);
            }
            l += 1;
        } else {
            for &(lj, _) in left.iter().skip(l).take_while(|x| x.1.low.x < b.high.x) {
                hit(lj, j);
            }
            r += 1;
        }
    }
}

fn text_fault(a: &Plate, b: &Plate, kind: &str) -> Told {
    let at = a.center();
    Told::fault(
        a.label(),
        format!(
            "text \"{}\" overlaps {kind}\"{}\" near {:.0}, {:.0} mm on the sheet",
            a.label(),
            b.label(),
            at.x,
            at.y
        ),
    )
}

pub(super) fn text_overlaps(items: &[(usize, Plate)], frame_plates: &[Plate], out: &mut Vec<Told>) {
    let ib = sorted_boxes(items.iter().enumerate().map(|(i, (_, p))| (i, p.bounds())));
    let fb = sorted_boxes(
        frame_plates
            .iter()
            .enumerate()
            .map(|(f, p)| (f, p.bounds())),
    );
    let mut hits = Vec::new();
    sweep_pairs(&ib, |i, j| {
        let (i, j) = (i.min(j), i.max(j));
        if let (Some((oi, a)), Some((oj, b))) = (items.get(i), items.get(j))
            && oi != oj
            && !same_label(a, b)
            && a.meets_with(b, OVERLAP_INSET)
        {
            hits.push(((i, 0_u8, j), text_fault(a, b, "")));
        }
    });
    sweep_cross(&ib, &fb, |i, f| {
        if let (Some((_, a)), Some(b)) = (items.get(i), frame_plates.get(f))
            && !same_label(a, b)
            && a.meets_with(b, OVERLAP_INSET)
        {
            hits.push(((i, 1_u8, f), text_fault(a, b, "frame text ")));
        }
    });
    hits.sort_by_key(|(k, _)| *k);
    out.extend(hits.into_iter().map(|(_, t)| t));
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Obb2 {
    pub(super) center: P2,
    pub(super) axes: [P2; 2],
    pub(super) half: [f64; 2],
    pub(super) aabb: Box2,
}

impl Obb2 {
    pub(super) fn from_box(area: Box2) -> Self {
        Self {
            center: P2::new(
                f64::midpoint(area.low.x, area.high.x),
                f64::midpoint(area.low.y, area.high.y),
            ),
            axes: [P2::new(1.0, 0.0), P2::new(0.0, 1.0)],
            half: [
                (area.high.x - area.low.x) * 0.5,
                (area.high.y - area.low.y) * 0.5,
            ],
            aabb: area,
        }
    }

    pub(super) fn from_plate(plate: &Plate) -> Self {
        let ([ax, ay, wx, wy, hx, hy], _) = plate.bits();
        let center = P2::new(f64::from_bits(ax), f64::from_bits(ay));
        let axis_u = P2::new(f64::from_bits(wx), f64::from_bits(wy));
        let axis_v = axis_u.left();
        let (hx, hy) = (f64::from_bits(hx), f64::from_bits(hy));
        let ex = hx.mul_add(axis_u.x.abs(), hy * axis_v.x.abs());
        let ey = hx.mul_add(axis_u.y.abs(), hy * axis_v.y.abs());
        Self {
            center,
            axes: [axis_u, axis_v],
            half: [hx, hy],
            aabb: Box2 {
                low: P2::new(center.x - ex, center.y - ey),
                high: P2::new(center.x + ex, center.y + ey),
            },
        }
    }

    pub(super) fn overlaps(self, other: Self, tol: f64) -> bool {
        if !boxes_overlap(self.aabb, other.aabb, tol) {
            return false;
        }
        let [u1, v1] = self.axes;
        let [u2, v2] = other.axes;
        if u1.y.abs() <= 0.0
            && u2.y.abs() <= 0.0
            && (u1.x.abs() - 1.0).abs() <= 0.0
            && (u2.x.abs() - 1.0).abs() <= 0.0
        {
            return true;
        }
        let [h1x, h1y] = self.half;
        let [h2x, h2y] = other.half;
        let dx = other.center.x - self.center.x;
        let dy = other.center.y - self.center.y;
        let ca = u1.x.mul_add(u2.x, u1.y * u2.y).abs();
        let sa = u1.x.mul_add(u2.y, -(u1.y * u2.x)).abs();
        if dx.mul_add(u1.x, dy * u1.y).abs() >= h1x + h2x.mul_add(ca, h2y * sa) - tol {
            return false;
        }
        if dx.mul_add(v1.x, dy * v1.y).abs() >= h1y + h2x.mul_add(sa, h2y * ca) - tol {
            return false;
        }
        if dx.mul_add(u2.x, dy * u2.y).abs() >= h2x + h1x.mul_add(ca, h1y * sa) - tol {
            return false;
        }
        dx.mul_add(v2.x, dy * v2.y).abs() < h2y + h1x.mul_add(sa, h1y * ca) - tol
    }

    pub(super) fn hits_circle(self, center: P2, radius: f64, tol: f64) -> bool {
        let [axis_u, axis_v] = self.axes;
        let [hx, hy] = self.half;
        let delta = P2::new(center.x - self.center.x, center.y - self.center.y);
        let lx = delta.dot(axis_u).clamp(-hx, hx);
        let ly = delta.dot(axis_v).clamp(-hy, hy);
        let closest = self.center.along(axis_u, lx).along(axis_v, ly);
        center.to(closest) < radius - tol
    }
}

pub(super) fn boxes_overlap(a: Box2, b: Box2, tol: f64) -> bool {
    let dx = a.high.x.min(b.high.x) - a.low.x.max(b.low.x);
    let dy = a.high.y.min(b.high.y) - a.low.y.max(b.low.y);
    dx > tol && dy > tol
}

pub(super) fn frame_boxes(sheet: &Sheet) -> (Box2, Vec<Box2>) {
    let flat = sheet.frame.iter().flat_map(|item| match item {
        Item::Sign(sign) => sign.placed(),
        other => vec![other.clone()],
    });
    let segments: Vec<(P2, P2)> = flat
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Frame,
                path: Path2::Line(a, b),
            }) => Some((a, b)),
            _ => None,
        })
        .collect();
    let fallback = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(sheet.width, sheet.height),
    };
    let Some(outer) = Box2::around(segments.iter().flat_map(|(a, b)| [*a, *b])) else {
        return (fallback, Vec::new());
    };
    let (wide, high) = (outer.high.x - outer.low.x, outer.high.y - outer.low.y);
    let is_border = |&(a, b): &(P2, P2)| {
        let on_x = |x: f64| (x - outer.low.x).abs() < 0.1 || (x - outer.high.x).abs() < 0.1;
        let on_y = |y: f64| (y - outer.low.y).abs() < 0.1 || (y - outer.high.y).abs() < 0.1;
        let vert = (a.x - b.x).abs() < 0.1 && on_x(a.x) && (a.y - b.y).abs() > 0.8 * high;
        let horiz = (a.y - b.y).abs() < 0.1 && on_y(a.y) && (a.x - b.x).abs() > 0.8 * wide;
        vert || horiz
    };
    let segments: Vec<(P2, P2)> = segments.into_iter().filter(|seg| !is_border(seg)).collect();
    let touch = |p: P2, q: P2| p.to(q) <= JOIN_TOL;
    let connected = |one: (P2, P2), two: (P2, P2)| {
        touch(one.0, two.0) || touch(one.0, two.1) || touch(one.1, two.0) || touch(one.1, two.1)
    };
    let mut visited = vec![false; segments.len()];
    let mut reserved = Vec::new();
    for start in 0..segments.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(start) {
            *slot = true;
        }
        let mut stack = vec![start];
        let mut pts = Vec::new();
        while let Some(idx) = stack.pop() {
            let Some(&seg) = segments.get(idx) else {
                continue;
            };
            pts.push(seg.0);
            pts.push(seg.1);
            for (next, &other) in segments.iter().enumerate() {
                if !visited.get(next).copied().unwrap_or(true) && connected(seg, other) {
                    if let Some(slot) = visited.get_mut(next) {
                        *slot = true;
                    }
                    stack.push(next);
                }
            }
        }
        if let Some(area) = Box2::around(pts)
            && area.high.x - area.low.x > 5.0
            && area.high.y - area.low.y > 5.0
        {
            reserved.push(area);
        }
    }
    (outer, reserved)
}

fn check_overflow(
    kind: &str,
    label: &str,
    obb: Obb2,
    outer: Box2,
    reserved: &[Obb2],
    out: &mut Vec<Told>,
) {
    let b = obb.aabb;
    let at = obb.center;
    if b.low.x < outer.low.x - FRAME_TOL
        || b.low.y < outer.low.y - FRAME_TOL
        || b.high.x > outer.high.x + FRAME_TOL
        || b.high.y > outer.high.y + FRAME_TOL
    {
        out.push(Told::fault(
            label,
            format!(
                "{kind} \"{label}\" overflows the printable frame near {:.0}, {:.0} mm on the sheet",
                at.x, at.y
            ),
        ));
        return;
    }
    if reserved
        .iter()
        .any(|box_obb| obb.overlaps(*box_obb, FRAME_TOL))
    {
        out.push(Told::fault(
            label,
            format!(
                "{kind} \"{label}\" intrudes into a title block or table near {:.0}, {:.0} mm on the sheet",
                at.x, at.y
            ),
        ));
    }
}

pub(super) fn frame_overflow(sheet: &Sheet, items: &[(usize, Plate)], out: &mut Vec<Told>) {
    let (outer, reserved) = frame_boxes(sheet);
    let reserved_obbs: Vec<Obb2> = reserved.into_iter().map(Obb2::from_box).collect();
    for (_, plate) in items {
        check_overflow(
            "text",
            plate.label(),
            Obb2::from_plate(plate),
            outer,
            &reserved_obbs,
            out,
        );
    }
    for balloon in balloons_of(sheet) {
        let Some(area) = balloon.area else {
            continue;
        };
        check_overflow(
            "balloon",
            &balloon.label,
            Obb2::from_box(area),
            outer,
            &reserved_obbs,
            out,
        );
    }
}

pub(super) struct Balloon {
    pub(super) item_idx: usize,
    pub(super) label: String,
    pub(super) circles: Vec<(P2, f64)>,
    pub(super) area: Option<Box2>,
}

fn balloon_hits_obb(a: &Balloon, obb: Obb2) -> bool {
    if !a.circles.is_empty() {
        a.circles
            .iter()
            .any(|(c, r)| obb.hits_circle(*c, *r, OVERLAP_INSET))
    } else {
        a.area
            .is_some_and(|area| Obb2::from_box(area).overlaps(obb, OVERLAP_INSET))
    }
}

pub(super) fn balloon_hits_plate(a: &Balloon, plate: &Plate) -> bool {
    balloon_hits_obb(a, Obb2::from_plate(plate))
}

pub(super) fn balloons_of(sheet: &Sheet) -> Vec<Balloon> {
    let mut out = Vec::new();
    for (item_idx, item) in sheet.items.iter().enumerate() {
        let Item::Sign(sign) = item else { continue };
        if sign.name != PART {
            continue;
        }
        let mut circles = Vec::new();
        let mut pts = Vec::new();
        for part in &sign.parts {
            match turned(part, sign.turn, sign.at) {
                Item::Stroke(Stroke {
                    path:
                        Path2::Arc {
                            center,
                            radius,
                            sweep,
                            ..
                        },
                    ..
                }) if (sweep.abs() - std::f64::consts::TAU).abs() < 1e-3 => {
                    circles.push((center, radius));
                    pts.push(center.shift(-radius, -radius));
                    pts.push(center.shift(radius, radius));
                }
                Item::Stroke(Stroke {
                    path: Path2::Line(a, b),
                    ..
                }) => {
                    pts.push(a);
                    pts.push(b);
                }
                _ => {}
            }
        }
        let (sin, cos) = sign.turn.sin_cos();
        for tag in &sign.tags {
            let mut words = tag.words.clone();
            let (dx, dy) = (words.at.x, words.at.y);
            words.at = P2::new(
                dx.mul_add(cos, -(dy * sin)) + sign.at.x,
                dx.mul_add(sin, dy * cos) + sign.at.y,
            );
            words.turn += sign.turn;
            let b = Plate::new(&words).bounds();
            pts.push(b.low);
            pts.push(b.high);
        }
        let label = sign
            .tags
            .iter()
            .map(|tag| tag.words.text.as_str())
            .collect::<Vec<_>>()
            .join("|");
        out.push(Balloon {
            item_idx,
            label,
            circles,
            area: Box2::around(pts),
        });
    }
    out
}

pub(super) fn balloons_hit(a: &Balloon, b: &Balloon) -> bool {
    if !a.circles.is_empty() && !b.circles.is_empty() {
        a.circles.iter().any(|(ca, ra)| {
            b.circles
                .iter()
                .any(|(cb, rb)| ca.to(*cb) < ra + rb - OVERLAP_INSET)
        })
    } else {
        matches!((a.area, b.area), (Some(ba), Some(bb)) if boxes_overlap(ba, bb, OVERLAP_INSET))
    }
}

pub(super) fn balloon_overlaps(sheet: &Sheet, items: &[(usize, Plate)], out: &mut Vec<Told>) {
    let bal = balloons_of(sheet);
    let plate_obbs: Vec<Obb2> = items.iter().map(|(_, pl)| Obb2::from_plate(pl)).collect();
    let bb = sorted_boxes(
        bal.iter()
            .enumerate()
            .filter_map(|(i, b)| b.area.map(|a| (i, a))),
    );
    let ib = sorted_boxes(plate_obbs.iter().enumerate().map(|(p, obb)| (p, obb.aabb)));
    let mut hits = Vec::new();
    sweep_pairs(&bb, |i, j| {
        let (i, j) = (i.min(j), i.max(j));
        if let (Some(a), Some(b)) = (bal.get(i), bal.get(j))
            && balloons_hit(a, b)
        {
            let s = format!("balloon \"{}\" overlaps balloon \"{}\"", a.label, b.label);
            hits.push(((i, 0_u8, j), Told::fault(&a.label, s)));
        }
    });
    sweep_cross(&bb, &ib, |i, p| {
        if let (Some(a), Some((idx, pl)), Some(&obb)) =
            (bal.get(i), items.get(p), plate_obbs.get(p))
            && *idx != a.item_idx
            && balloon_hits_obb(a, obb)
        {
            let s = format!("balloon \"{}\" overlaps text \"{}\"", a.label, pl.label());
            hits.push(((i, 1_u8, p), Told::fault(&a.label, s)));
        }
    });
    hits.sort_by_key(|(k, _)| *k);
    out.extend(hits.into_iter().map(|(_, t)| t));
}

#[cfg(test)]
#[path = "layout.test.rs"]
mod tests;
