use serde::Serialize;

use super::layout::{
    Balloon, FRAME_TOL, OVERLAP_INSET, balloon_hits_plate, balloons_hit, balloons_of,
    boxes_overlap, frame_boxes, item_plates, sorted_boxes, sweep_cross, sweep_pairs,
};
use crate::clash::Plate;
use crate::clash::map::seg_hits_box;
use crate::flat::{Box2, P2, Path2};
use crate::paper::{Item, Sheet};

const DUP_POS_TOL: f64 = 0.05;
const DUP_TURN_TOL: f64 = 0.01;
const MIN_SEG_LEN: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct M6Hit {
    pub at: [f64; 2],
    pub a: String,
    pub b: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct M6Report {
    pub balloon_overlaps: Vec<M6Hit>,
    pub text_overlaps: Vec<M6Hit>,
    pub frame_touches: Vec<M6Hit>,
    pub duplicate_overprints: Vec<M6Hit>,
}

impl M6Report {
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.balloon_overlaps.is_empty()
            && self.text_overlaps.is_empty()
            && self.frame_touches.is_empty()
            && self.duplicate_overprints.is_empty()
    }

    #[must_use]
    pub const fn total(&self) -> usize {
        self.balloon_overlaps.len()
            + self.text_overlaps.len()
            + self.frame_touches.len()
            + self.duplicate_overprints.len()
    }

    #[must_use]
    pub const fn counts(&self) -> (usize, usize, usize, usize) {
        (
            self.balloon_overlaps.len(),
            self.text_overlaps.len(),
            self.frame_touches.len(),
            self.duplicate_overprints.len(),
        )
    }
}

fn balloon_center(balloon: &Balloon) -> P2 {
    if let Some(&(center, _)) = balloon.circles.first() {
        return center;
    }
    balloon.area.map_or_else(P2::default, |area| {
        P2::new(
            f64::midpoint(area.low.x, area.high.x),
            f64::midpoint(area.low.y, area.high.y),
        )
    })
}

fn balloon_hits(sheet: &Sheet, items: &[(usize, Plate)]) -> Vec<M6Hit> {
    let bal = balloons_of(sheet);
    let bb = sorted_boxes(
        bal.iter()
            .enumerate()
            .filter_map(|(i, b)| b.area.map(|a| (i, a))),
    );
    let ib = sorted_boxes(
        items
            .iter()
            .enumerate()
            .map(|(p, (_, pl))| (p, pl.bounds())),
    );
    let mut hits = Vec::new();
    sweep_pairs(&bb, |i, j| {
        let (i, j) = (i.min(j), i.max(j));
        if let (Some(a), Some(b)) = (bal.get(i), bal.get(j))
            && balloons_hit(a, b)
        {
            let mid = balloon_center(a).mix(balloon_center(b), 0.5);
            hits.push((
                (i, 0_u8, j),
                M6Hit {
                    at: [mid.x, mid.y],
                    a: a.label.clone(),
                    b: b.label.clone(),
                    detail: format!(
                        "balloon \"{}\" overlaps balloon \"{}\" near {:.1}, {:.1} mm",
                        a.label, b.label, mid.x, mid.y
                    ),
                },
            ));
        }
    });
    sweep_cross(&bb, &ib, |i, p| {
        if let (Some(a), Some((idx, pl))) = (bal.get(i), items.get(p))
            && *idx != a.item_idx
            && balloon_hits_plate(a, pl)
        {
            let mid = balloon_center(a).mix(pl.center(), 0.5);
            hits.push((
                (i, 1_u8, p),
                M6Hit {
                    at: [mid.x, mid.y],
                    a: a.label.clone(),
                    b: pl.label().to_owned(),
                    detail: format!(
                        "balloon \"{}\" overlaps text \"{}\" near {:.1}, {:.1} mm",
                        a.label,
                        pl.label(),
                        mid.x,
                        mid.y
                    ),
                },
            ));
        }
    });
    hits.sort_by_key(|(key, _)| *key);
    hits.into_iter().map(|(_, hit)| hit).collect()
}

fn text_hit(a: &Plate, b: &Plate, kind: &str) -> M6Hit {
    let mid = a.center().mix(b.center(), 0.5);
    M6Hit {
        at: [mid.x, mid.y],
        a: a.label().to_owned(),
        b: b.label().to_owned(),
        detail: format!(
            "text \"{}\" overlaps {kind}\"{}\" near {:.1}, {:.1} mm",
            a.label(),
            b.label(),
            mid.x,
            mid.y
        ),
    }
}

fn exact_duplicate_plate(one: &Plate, two: &Plate) -> bool {
    one.label() == two.label()
        && one.center().to(two.center()) <= DUP_POS_TOL
        && turn_close(one.bits().0, two.bits().0)
}

fn text_hits(items: &[(usize, Plate)], frame: &[(usize, Plate)]) -> Vec<M6Hit> {
    let ib = sorted_boxes(items.iter().enumerate().map(|(i, (_, p))| (i, p.bounds())));
    let fb = sorted_boxes(frame.iter().enumerate().map(|(f, (_, p))| (f, p.bounds())));
    let mut hits = Vec::new();
    sweep_pairs(&ib, |i, j| {
        let (i, j) = (i.min(j), i.max(j));
        if let (Some((oi, a)), Some((oj, b))) = (items.get(i), items.get(j))
            && oi != oj
            && !exact_duplicate_plate(a, b)
            && a.meets_with(b, OVERLAP_INSET)
        {
            hits.push(((i, 0_u8, j), text_hit(a, b, "")));
        }
    });
    sweep_cross(&ib, &fb, |i, f| {
        if let (Some((_, a)), Some((_, b))) = (items.get(i), frame.get(f))
            && !exact_duplicate_plate(a, b)
            && a.meets_with(b, OVERLAP_INSET)
        {
            hits.push(((i, 1_u8, f), text_hit(a, b, "frame text ")));
        }
    });
    sweep_pairs(&fb, |i, j| {
        let (i, j) = (i.min(j), i.max(j));
        if let (Some((oi, a)), Some((oj, b))) = (frame.get(i), frame.get(j))
            && oi != oj
            && !exact_duplicate_plate(a, b)
            && a.meets_with(b, OVERLAP_INSET)
        {
            hits.push(((i, 2_u8, j), text_hit(a, b, "frame text ")));
        }
    });
    hits.sort_by_key(|(key, _)| *key);
    hits.into_iter().map(|(_, hit)| hit).collect()
}

fn outside_box(area: Box2, outer: Box2) -> bool {
    area.low.x < outer.low.x - FRAME_TOL
        || area.low.y < outer.low.y - FRAME_TOL
        || area.high.x > outer.high.x + FRAME_TOL
        || area.high.y > outer.high.y + FRAME_TOL
}

fn inset_box(area: Box2, inset: f64) -> Option<Box2> {
    let low = P2::new(area.low.x + inset, area.low.y + inset);
    let high = P2::new(area.high.x - inset, area.high.y - inset);
    (low.x < high.x && low.y < high.y).then_some(Box2 { low, high })
}

fn check_box_frame(
    kind: &str,
    label: &str,
    area: Box2,
    at: P2,
    outer: Box2,
    reserved: &[Box2],
    out: &mut Vec<M6Hit>,
) {
    if outside_box(area, outer) {
        out.push(M6Hit {
            at: [at.x, at.y],
            a: label.to_owned(),
            b: "frame".to_owned(),
            detail: format!(
                "{kind} \"{label}\" extends outside the sheet border near {:.1}, {:.1} mm",
                at.x, at.y
            ),
        });
        return;
    }
    if reserved
        .iter()
        .any(|box2| boxes_overlap(area, *box2, FRAME_TOL))
    {
        out.push(M6Hit {
            at: [at.x, at.y],
            a: label.to_owned(),
            b: "title_block".to_owned(),
            detail: format!(
                "{kind} \"{label}\" clips the title block or table near {:.1}, {:.1} mm",
                at.x, at.y
            ),
        });
    }
}

fn point_outside(p: P2, outer: Box2) -> bool {
    p.x < outer.low.x - FRAME_TOL
        || p.y < outer.low.y - FRAME_TOL
        || p.x > outer.high.x + FRAME_TOL
        || p.y > outer.high.y + FRAME_TOL
}

fn frame_hits(sheet: &Sheet, items: &[(usize, Plate)]) -> Vec<M6Hit> {
    let (outer, reserved) = frame_boxes(sheet);
    let inner_reserved: Vec<Box2> = reserved
        .iter()
        .filter_map(|area| inset_box(*area, FRAME_TOL))
        .collect();
    let mut out = Vec::new();
    for (_, plate) in items {
        check_box_frame(
            "text",
            plate.label(),
            plate.bounds(),
            plate.center(),
            outer,
            &reserved,
            &mut out,
        );
    }
    for balloon in balloons_of(sheet) {
        let Some(area) = balloon.area else {
            continue;
        };
        let center = balloon_center(&balloon);
        check_box_frame(
            "balloon",
            &balloon.label,
            area,
            center,
            outer,
            &reserved,
            &mut out,
        );
    }
    for item in &sheet.items {
        let Item::Dim(dim) = item else {
            continue;
        };
        let lines = dim.lines();
        if let Some((p, q)) = lines
            .iter()
            .copied()
            .find(|&(p, q)| point_outside(p, outer) || point_outside(q, outer))
        {
            let at = if point_outside(p, outer) { p } else { q };
            out.push(M6Hit {
                at: [at.x, at.y],
                a: dim.label.clone(),
                b: "frame".to_owned(),
                detail: format!(
                    "dimension \"{}\" extends outside the sheet border near {:.1}, {:.1} mm",
                    dim.label, at.x, at.y
                ),
            });
            continue;
        }
        if let Some(&(p, q)) = lines
            .iter()
            .find(|&&(p, q)| inner_reserved.iter().any(|area| seg_hits_box(p, q, *area)))
        {
            let mid = p.mix(q, 0.5);
            out.push(M6Hit {
                at: [mid.x, mid.y],
                a: dim.label.clone(),
                b: "title_block".to_owned(),
                detail: format!(
                    "dimension \"{}\" clips the title block or table near {:.1}, {:.1} mm",
                    dim.label, mid.x, mid.y
                ),
            });
        }
    }
    out
}

fn turn_close(a: [u64; 6], b: [u64; 6]) -> bool {
    let (ax, ay) = (f64::from_bits(a[2]), f64::from_bits(a[3]));
    let (bx, by) = (f64::from_bits(b[2]), f64::from_bits(b[3]));
    (ax - bx).hypot(ay - by) <= DUP_TURN_TOL
}

fn duplicate_texts(items: &[(usize, Plate)], frame: &[(usize, Plate)], out: &mut Vec<M6Hit>) {
    let mut all: Vec<(u8, usize, &Plate)> = Vec::with_capacity(items.len() + frame.len());
    all.extend(items.iter().map(|(i, p)| (0_u8, *i, p)));
    all.extend(frame.iter().map(|(i, p)| (1_u8, *i, p)));
    all.sort_by(|a, b| {
        a.2.label()
            .cmp(b.2.label())
            .then_with(|| a.2.center().x.total_cmp(&b.2.center().x))
            .then_with(|| a.2.center().y.total_cmp(&b.2.center().y))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    for (idx, &(src_a, id_a, plate_a)) in all.iter().enumerate() {
        let ax = plate_a.center().x;
        let bits_a = plate_a.bits().0;
        for &(src_b, id_b, plate_b) in all.iter().skip(idx + 1) {
            if plate_b.label() != plate_a.label() || plate_b.center().x - ax > DUP_POS_TOL {
                break;
            }
            if src_a == src_b && id_a == id_b {
                continue;
            }
            let bits_b = plate_b.bits().0;
            if plate_a.center().to(plate_b.center()) <= DUP_POS_TOL && turn_close(bits_a, bits_b) {
                let mid = plate_a.center().mix(plate_b.center(), 0.5);
                out.push(M6Hit {
                    at: [mid.x, mid.y],
                    a: plate_a.label().to_owned(),
                    b: plate_b.label().to_owned(),
                    detail: format!(
                        "duplicate text \"{}\" stacked near {:.1}, {:.1} mm",
                        plate_a.label(),
                        mid.x,
                        mid.y
                    ),
                });
            }
        }
    }
}

fn order_endpoints(a: P2, b: P2) -> (P2, P2) {
    let cmp = a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y));
    if cmp.is_le() { (a, b) } else { (b, a) }
}

fn duplicate_segments(sheet: &Sheet, out: &mut Vec<M6Hit>) {
    let mut segs: Vec<(&'static str, P2, P2)> = Vec::new();
    for item in sheet.frame.iter().chain(&sheet.items) {
        if let Item::Stroke(stroke) = item
            && let Path2::Line(a, b) = stroke.path
            && a.to(b) >= MIN_SEG_LEN
        {
            let (lo, hi) = order_endpoints(a, b);
            segs.push((stroke.ink.layer(), lo, hi));
        }
    }
    segs.sort_by(|one, two| {
        one.1
            .x
            .total_cmp(&two.1.x)
            .then_with(|| one.1.y.total_cmp(&two.1.y))
            .then_with(|| one.2.x.total_cmp(&two.2.x))
            .then_with(|| one.2.y.total_cmp(&two.2.y))
            .then_with(|| one.0.cmp(two.0))
    });
    for (idx, &(layer_a, a1, b1)) in segs.iter().enumerate() {
        for &(layer_b, a2, b2) in segs.iter().skip(idx + 1) {
            if a2.x - a1.x > DUP_POS_TOL {
                break;
            }
            if a1.to(a2) <= DUP_POS_TOL && b1.to(b2) <= DUP_POS_TOL {
                let mid = a1.mix(b1, 0.5);
                out.push(M6Hit {
                    at: [mid.x, mid.y],
                    a: layer_a.to_owned(),
                    b: layer_b.to_owned(),
                    detail: format!(
                        "duplicate segment ({layer_a}/{layer_b}) stacked at ({:.1}, {:.1})..({:.1}, {:.1}) mm",
                        a1.x, a1.y, b1.x, b1.y
                    ),
                });
            }
        }
    }
}

#[must_use]
pub fn audit_m6(sheet: &Sheet) -> M6Report {
    let items = item_plates(&sheet.items);
    let frame = item_plates(&sheet.frame);
    let mut duplicate_overprints = Vec::new();
    duplicate_texts(&items, &frame, &mut duplicate_overprints);
    duplicate_segments(sheet, &mut duplicate_overprints);
    M6Report {
        balloon_overlaps: balloon_hits(sheet, &items),
        text_overlaps: text_hits(&items, &frame),
        frame_touches: frame_hits(sheet, &items),
        duplicate_overprints,
    }
}

#[cfg(test)]
#[path = "m6.test.rs"]
mod tests;
