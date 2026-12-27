use std::cmp::Reverse;
use std::collections::HashMap;
use std::f64::consts::TAU;

use arc_solid::{Box3, V3};

use super::super::mate::is_fit_class;
use super::View;
use crate::flat::{P2, Path2, Stroke, bounds};
use crate::marks::{Base, Role, Size, Written, crosses, shows};
use crate::paper::STACK;
use crate::sheet::draft::round_bbox;

pub(super) const NEAR: f64 = 0.02;
const CLOSE: f64 = 1e-3;
pub(super) const DRAWN: f64 = 1e-2;
const LOOSE: f64 = 0.005;

fn is_fit_word(word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    if word.contains('/') {
        word.split('/').all(is_fit_class)
    } else {
        !word.starts_with('M') && is_fit_class(word)
    }
}

pub(super) fn label_rank(label: &str) -> u8 {
    if label.contains('±') || label.contains(STACK) {
        2
    } else if label.split_whitespace().skip(1).any(is_fit_word) {
        1
    } else {
        0
    }
}

fn compatible_labels(one: &str, two: &str) -> bool {
    label_rank(one) == 0 || label_rank(two) == 0 || one.trim() == two.trim()
}

fn same_parallel_span((pa, pb): (V3, V3), (a, b): (V3, V3)) -> bool {
    let pvec = pb - pa;
    let vec = b - a;
    let plen = pvec.size();
    let len = vec.size();
    if plen < CLOSE || len < CLOSE || (plen - len).abs() >= CLOSE {
        return false;
    }
    let dir = pvec * (1.0 / plen);
    let unit = vec * (1.0 / len);
    if dir.cross(unit).size() >= CLOSE {
        return false;
    }
    let lo = pa.dot(dir).min(pb.dot(dir));
    let hi = pa.dot(dir).max(pb.dot(dir));
    let slo = a.dot(dir).min(b.dot(dir));
    let shi = a.dot(dir).max(b.dot(dir));
    (lo - slo).abs() < CLOSE && (hi - shi).abs() < CLOSE
}

pub(in crate::sheet) fn same_axial_span((pa, pb): (V3, V3), (a, b): (V3, V3)) -> bool {
    if !same_parallel_span((pa, pb), (a, b)) {
        return false;
    }
    let dir = (pb - pa).unit();
    (a - pa).cross(dir).size() < CLOSE
}

fn same_span(one: &Size, two: &Size) -> bool {
    let (
        Size::Span {
            a: pa,
            b: pb,
            value: pv,
            label: plabel,
            base: pbase,
            ..
        },
        Size::Span {
            a,
            b,
            value,
            label,
            base,
            ..
        },
    ) = (one, two)
    else {
        return false;
    };
    pbase.role != Role::Ring
        && base.role != Role::Ring
        && (*pv - *value).abs() < CLOSE
        && compatible_labels(plabel, label)
        && same_parallel_span((*pa, *pb), (*a, *b))
}

fn span_bucket(value: f64) -> Option<i64> {
    let scaled = (value / (2.0 * CLOSE)).round();
    if !scaled.is_finite() {
        return None;
    }
    let bits = scaled.to_bits();
    let negative = (bits >> 63) != 0;
    let exp_raw = (bits >> 52) & 0x7ff;
    if exp_raw < 1023 {
        return Some(0);
    }
    let exp = exp_raw - 1023;
    if exp >= 52 {
        return None;
    }
    let mantissa = (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000;
    let mag = i64::try_from(mantissa >> (52 - exp)).ok()?;
    Some(if negative { -mag } else { mag })
}

const MAX_BUCKET: i64 = (1_i64 << 52) - 1;

#[derive(Default)]
struct SpanIndex {
    buckets: HashMap<i64, Vec<usize>>,
    fallback: Vec<usize>,
}

impl SpanIndex {
    fn insert(&mut self, value: f64, idx: usize) {
        self.insert_key(span_bucket(value), idx);
    }

    fn insert_key(&mut self, key: Option<i64>, idx: usize) {
        if let Some(key) = key {
            self.buckets.entry(key).or_default().push(idx);
        } else {
            self.fallback.push(idx);
        }
    }

    fn remove_from(&mut self, key: Option<i64>, idx: usize) {
        let list = match key {
            Some(k) => self.buckets.get_mut(&k),
            None => Some(&mut self.fallback),
        };
        if let Some(list) = list
            && let Some(pos) = list.iter().position(|&item| item == idx)
        {
            list.swap_remove(pos);
        }
    }

    fn first_match(&self, value: f64, pool: &[Size], candidate: &Size) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut scan = |list: &[usize]| {
            for &idx in list {
                if best.is_some_and(|b| idx >= b) {
                    continue;
                }
                if let Some(existing) = pool.get(idx)
                    && same_span(existing, candidate)
                {
                    best = Some(idx);
                }
            }
        };
        if let Some(key) = span_bucket(value) {
            for neighbor in [key - 1, key, key + 1] {
                if let Some(list) = self.buckets.get(&neighbor) {
                    scan(list);
                }
            }
        } else if value.is_finite() {
            let edge = if value.is_sign_positive() {
                MAX_BUCKET
            } else {
                -MAX_BUCKET
            };
            if let Some(list) = self.buckets.get(&edge) {
                scan(list);
            }
        }
        scan(&self.fallback);
        best
    }
}

fn merge_span(prev: &mut Size, next: Size) -> Option<(Option<i64>, Option<i64>)> {
    let Size::Span {
        ref label,
        value,
        cut,
        base,
        ..
    } = next
    else {
        return None;
    };
    let Size::Span {
        label: prev_label,
        value: prev_value,
        cut: prev_cut,
        base: prev_base,
        ..
    } = prev
    else {
        return None;
    };
    let mut merged = *prev_base;
    for (dst, src) in merged.seen.iter_mut().zip(base.seen) {
        *dst = (*dst).max(src);
    }
    merged.stated |= base.stated;
    merged.centres = (
        prev_base.centres.0 || base.centres.0,
        prev_base.centres.1 || base.centres.1,
    );
    let prev_score = (
        label_rank(prev_label),
        u8::from(*prev_cut),
        prev_base.seen.iter().copied().max().unwrap_or(0),
    );
    let next_score = (
        label_rank(label),
        u8::from(cut),
        base.seen.iter().copied().max().unwrap_or(0),
    );
    let mut moved = None;
    if next_score > prev_score {
        let old_key = span_bucket(*prev_value);
        let new_key = span_bucket(value);
        *prev = next;
        if old_key != new_key {
            moved = Some((old_key, new_key));
        }
    }
    if let Size::Span { base: dst, .. } = prev {
        *dst = merged;
    }
    moved
}

pub(in crate::sheet) fn uncovered(extra: Vec<Size>, existing: &[Size]) -> Vec<Size> {
    if extra.is_empty() || existing.is_empty() {
        return extra;
    }
    let mut index = SpanIndex::default();
    for (idx, size) in existing.iter().enumerate() {
        if let Size::Span { value, base, .. } = size
            && base.role != Role::Ring
        {
            index.insert(*value, idx);
        }
    }
    extra
        .into_iter()
        .filter(|candidate| {
            let Size::Span { value, base, .. } = candidate else {
                return true;
            };
            if base.role == Role::Ring {
                return true;
            }
            index.first_match(*value, existing, candidate).is_none()
        })
        .collect()
}

pub(in crate::sheet) fn sliced(sizes: &[Size]) -> Vec<Size> {
    let cut = |size: &&Size| matches!(size, Size::Span { cut: true, base, .. } if base.role != Role::Ring);
    let mut out: Vec<Size> = sizes.iter().filter(cut).cloned().collect();
    out.sort_by_key(|size| match size {
        Size::Span { label, .. } => Reverse(label_rank(label)),
        _ => Reverse(0),
    });
    out
}

pub(in crate::sheet) fn repeated(views: &mut [View], sizes: &[Size]) {
    for view in views {
        let Some(at) = view.at else { continue };
        for size in sizes {
            let seen = crosses(size, at)
                && within(view, size, DRAWN)
                && shows(size, &view.camera, &view.name) > 0;
            if seen && !view.sizes.iter().any(|known| same_span(known, size)) {
                view.sizes.push(size.clone());
            }
        }
    }
}

pub(super) fn dedup(sizes: &mut Vec<Size>) {
    let mut keep: Vec<Size> = Vec::with_capacity(sizes.len());
    let mut index = SpanIndex::default();
    for size in sizes.drain(..) {
        if let Size::Span { value, base, .. } = &size
            && base.role != Role::Ring
            && let Some(prev_idx) = index.first_match(*value, &keep, &size)
            && let Some(prev) = keep.get_mut(prev_idx)
        {
            if let Some((old_key, new_key)) = merge_span(prev, size) {
                index.remove_from(old_key, prev_idx);
                index.insert_key(new_key, prev_idx);
            }
            continue;
        }
        let idx = keep.len();
        if let Size::Span { value, base, .. } = &size
            && base.role != Role::Ring
        {
            index.insert(*value, idx);
        }
        keep.push(size);
    }
    *sizes = keep;
}

pub(super) fn noted(views: &mut [View], label: &str) -> bool {
    let said = format!("t = {label}");
    if views
        .iter()
        .any(|view| view.note.as_deref() == Some(said.as_str()))
    {
        return true;
    }
    let mut ortho = views.iter_mut().filter(|view| view.name != "iso");
    let (Some(view), None) = (ortho.next(), ortho.next()) else {
        return false;
    };
    view.note.get_or_insert_with(|| said.clone()) == &said
}

pub(super) fn on(path: &Path2, way: P2, at: f64) -> bool {
    let close = |p: P2| (p.dot(way) - at).abs() < NEAR;
    match path {
        Path2::Line(a, b) => close(*a) || close(*b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let turn = way.y.atan2(way.x);
            let held = |turn: f64| {
                let by = (turn - from).rem_euclid(TAU);
                let by = if *sweep < 0.0 { TAU - by } else { by };
                by % TAU <= sweep.abs() + 1e-6
            };
            let tops = [(turn, 1.0), (turn + TAU / 2.0, -1.0)];
            close(path.at(0.0))
                || close(path.at(1.0))
                || close(*center)
                || tops
                    .iter()
                    .any(|(turn, sign)| held(*turn) && close(center.along(way, sign * radius)))
        }
        Path2::Poly(points) => points.iter().any(|p| close(*p)),
        _ => [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .any(|t| close(path.at(*t))),
    }
}

fn rounded(view: &View, way: V3) -> bool {
    let flat = P2::new(view.camera.right.dot(way), view.camera.up.dot(way));
    if view.name == "iso" || view.at.is_some() || flat.x.hypot(flat.y) < 0.999 {
        return false;
    }
    let ends = |path: &Path2| {
        let spots = match path {
            Path2::Line(a, b) => vec![*a, *b],
            _ => (0..=16)
                .map(|step| path.at(f64::from(step) / 16.0))
                .collect(),
        };
        spots.iter().map(|p| p.dot(flat)).collect::<Vec<f64>>()
    };
    [1.0_f64, -1.0].into_iter().any(|sign| {
        let most = |path: &Path2| {
            let round = match path {
                Path2::Arc { center, radius, .. } => {
                    let top = sign.mul_add(*radius, center.dot(flat));
                    on(path, flat, top).then_some(sign * top)
                }
                _ => None,
            };
            let seen = ends(path).into_iter().map(|at| sign * at);
            seen.chain(round).fold(f64::MIN, f64::max)
        };
        let reached = view.strokes.iter().map(|stroke| most(&stroke.path));
        let edge = reached.fold(f64::MIN, f64::max);
        let last = |stroke: &&Stroke| most(&stroke.path) > edge - NEAR;
        let mut arc = false;
        for stroke in view.strokes.iter().filter(last) {
            if let Path2::Line(..) = stroke.path {
                if ends(&stroke.path).iter().all(|at| sign * at > edge - NEAR) {
                    return false;
                }
            } else {
                arc = true;
            }
        }
        arc
    })
}

fn same(size: &Size, wanted: f64) -> bool {
    matches!(size, Size::Span { value, .. } | Size::Round { value, .. } if (value - wanted).abs() < NEAR)
}

pub(super) fn removed(view: &View, size: &Size) -> bool {
    let Size::Span { around, .. } = size else {
        return false;
    };
    let mut full = view.planes.iter().filter(|(_, part)| part.is_none());
    full.any(|(plane, _)| plane.clears(around))
}

pub(super) fn unringed(view: &View, size: &Size) -> bool {
    let Size::Round {
        from, to, r, label, ..
    } = size
    else {
        return false;
    };
    let at = view.camera.flat(*from);
    let ring = |path: &Path2| match path {
        Path2::Arc { center, radius, .. } => center.to(at) < NEAR && (radius - r).abs() < NEAR,
        _ => false,
    };
    let bare = label.rsplit("x ").next();
    bare.is_some_and(|own| own.starts_with('\u{2300}'))
        && view.camera.flat(*to).to(at) < NEAR
        && !view.strokes.iter().any(|stroke| ring(&stroke.path))
}

pub(super) fn loose(size: &Size) -> f64 {
    match size {
        Size::Span { value, .. } => DRAWN.max(value * LOOSE),
        _ => DRAWN,
    }
}

pub(super) fn within(view: &View, size: &Size, spare: f64) -> bool {
    let Size::Span {
        a, b, cut: false, ..
    } = size
    else {
        return true;
    };
    let (a, b) = (view.camera.flat(*a), view.camera.flat(*b));
    let slack = |from: f64, to: f64| {
        if (from - to).abs() < 1e-6 {
            f64::MAX
        } else {
            spare
        }
    };
    let (wide, high) = (slack(a.x, b.x), slack(a.y, b.y));
    bounds(&view.strokes).is_some_and(|area| {
        [a, b].iter().all(|p| {
            p.x > area.low.x - wide
                && p.x < area.high.x + wide
                && p.y > area.low.y - high
                && p.y < area.high.y + high
        })
    })
}

pub(in crate::sheet) fn whole(views: &mut [View], reach: &Box3, written: &Written) -> Vec<String> {
    let mut lost = Vec::new();
    let size = reach.size();
    for (way, value) in [(V3::X, size.x), (V3::Y, size.y), (V3::Z, size.z)] {
        let known = |size: &Size| {
            matches!(size, Size::Span { a, b, value: known, .. }
                if (known - value).abs() < NEAR && (*b - *a).unit().dot(way).abs() > 0.999)
        };
        if views
            .iter()
            .flat_map(|view| &view.sizes)
            .any(|s| known(s) || round_bbox(s, way, value, reach, NEAR))
            || views.iter().any(|view| rounded(view, way))
        {
            continue;
        }
        let a = reach.low;
        let size = Size::Span {
            a,
            b: a + way * value,
            around: *reach,
            label: written.length(value),
            value,
            cut: false,
            base: Base::default(),
        };
        let best = views
            .iter_mut()
            .filter(|view| {
                view.name != "iso"
                    && !view.name.starts_with("partial ")
                    && view.at.is_none()
                    && view.fold.is_none()
                    && within(view, &size, loose(&size))
            })
            .map(|view| (shows(&size, &view.camera, &view.name), view))
            .filter(|(score, _)| *score > 0)
            .reduce(|a, b| if b.0 > a.0 { b } else { a });
        if let Some((_, view)) = best {
            view.sizes.push(size);
        } else if !views
            .iter()
            .flat_map(|view| &view.sizes)
            .any(|own| same(own, value))
            && !noted(views, &written.length(value))
        {
            lost.push(written.length(value));
        }
    }
    lost
}

#[cfg(test)]
#[path = "span.test.rs"]
mod tests;
