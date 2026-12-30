use arc_machine::{Node, Value};
use std::f64::consts::{FRAC_PI_2, TAU};

use arc_kernel::solid::{Body, Box3, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::layout::sheet::View;
use crate::layout::marks::Size;
use crate::layout::signs::Site;
use crate::project::part::axle;
use crate::project::view::detail::{clipped, face};
use crate::project::view::lines::Center;
use crate::project::view::section::Loop;

const GAP: f64 = 0.04;
const SLIT: f64 = 4.5;
const SWAY: f64 = 0.7;
const FINE: f64 = 1.5;
const WAVE: f64 = 0.3;
const STEPS: u32 = 48;
const FAR: f64 = 1e6;

struct Fold {
    way: V3,
    hold: f64,
    cuts: Vec<(f64, f64)>,
    gap: f64,
    wave: f64,
    turns: f64,
}

impl Fold {
    fn pick(&self, kept: &[usize]) -> Option<Self> {
        let cuts: Vec<(f64, f64)> = kept
            .iter()
            .filter_map(|index| self.cuts.get(*index).copied())
            .collect();
        if cuts.is_empty() {
            return None;
        }
        Some(Self {
            way: self.way,
            hold: self.hold,
            cuts,
            gap: self.gap,
            wave: self.wave,
            turns: self.turns,
        })
    }

    fn toward(&self, way: V3) -> Self {
        let turned = way.dot(self.way) < 0.0;
        let flip = |own: f64| if turned { -own } else { own };
        let cut = |(a, b): &(f64, f64)| (flip(*a).min(flip(*b)), flip(*a).max(flip(*b)));
        let mut cuts: Vec<(f64, f64)> = self.cuts.iter().map(cut).collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            way,
            hold: flip(self.hold),
            cuts,
            gap: self.gap,
            wave: self.wave,
            turns: self.turns,
        }
    }

    fn x(&self, x: f64) -> f64 {
        self.cuts.iter().fold(x, |sum, (a, b)| {
            let out = (b - a - self.gap).max(0.0);
            let part = |x: f64| ((x - a) / (b - a)).clamp(0.0, 1.0);
            sum - out * (part(x) - part(self.hold))
        })
    }

    fn point(&self, p: V3) -> V3 {
        let at = p.dot(self.way);
        p + self.way * (self.x(at) - at)
    }

    fn area(&self, area: &Box3) -> Box3 {
        Box3 {
            low: self.point(area.low),
            high: self.point(area.high),
        }
    }

    fn size(&self, size: &mut Size) {
        match size {
            Size::Span { a, b, around, .. } => {
                (*a, *b, *around) = (self.point(*a), self.point(*b), self.area(around));
            }
            Size::Round {
                from, to, twins, ..
            } => {
                (*from, *to) = (self.point(*from), self.point(*to));
                for twin in twins {
                    *twin = self.point(*twin);
                }
            }
            Size::Angle { center, arms, .. } => {
                let by = self.point(*center) - *center;
                (*center, arms.0, arms.1) = (*center + by, arms.0 + by, arms.1 + by);
            }
            Size::Note { at, twins, .. } => {
                *at = self.point(*at);
                for twin in twins {
                    *twin = self.point(*twin);
                }
            }
        }
    }

    fn site(&self, site: &mut Site) {
        match site {
            Site::Flat { corners, .. } => {
                for corner in corners {
                    *corner = self.point(*corner);
                }
            }
            Site::Ring { pose, a, b, .. } => {
                let way = pose.x.dot(self.way);
                let from = pose.at.dot(self.way);
                if way.abs() > 1.0 - 1e-9 {
                    for end in [a, b] {
                        end.0 = (self.x(way.mul_add(end.0, from)) - from) * way;
                    }
                } else {
                    pose.at = self.point(pose.at);
                }
            }
        }
    }
}

fn read(root: &Node, reach: &Box3, (way, many): (V3, bool)) -> Result<Option<Fold>, String> {
    let Some(value) = root.hint("cad", "short") else {
        return Ok(None);
    };
    let ends = (reach.low.dot(way), reach.high.dot(way));
    let wrong = || {
        format!(
            "cad.short names a plain stretch to leave out, from and to along the part, such as [40 mm, 160 mm]; here the part runs from {} to {} mm",
            ends.0, ends.1
        )
    };
    let pair = |value: &Value| match value {
        Value::List(ends) => match ends.as_slice() {
            [a, b] => Some((a.number()?.base, b.number()?.base)),
            _ => None,
        },
        _ => None,
    };
    let cuts = match value {
        Value::List(items) if items.iter().all(|item| item.number().is_none()) => {
            items.iter().map(pair).collect::<Option<Vec<_>>>()
        }
        one => pair(one).map(|one| vec![one]),
    };
    let cuts = cuts.filter(|cuts| !cuts.is_empty()).ok_or_else(wrong)?;
    let mut ordered = cuts.clone();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let inside = |(a, b): &(f64, f64)| *a > ends.0 && b > a && *b < ends.1;
    let apart = ordered
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if a.1 < b.0));
    if !apart || !ordered.iter().all(inside) {
        return Err(wrong());
    }
    let kept = cuts
        .iter()
        .fold(ends.1 - ends.0, |sum, (a, b)| sum - (b - a));
    let least = cuts.iter().map(|(a, b)| b - a).fold(f64::MAX, f64::min);
    let most = if many { SLIT } else { kept * GAP };
    Ok(Some(Fold {
        way,
        hold: if many { f64::midpoint(ends.0, ends.1) } else { ends.0 },
        cuts,
        gap: most.min(least),
        wave: if many { SWAY } else { WAVE },
        turns: if many { 1.0 } else { 1.5 },
    }))
}

fn tall(strokes: &[Stroke], x: f64) -> Option<(f64, f64)> {
    let mut found: Option<(f64, f64)> = None;
    for stroke in strokes.iter().filter(|stroke| stroke.ink == Ink::Outline) {
        let at = |step: u32| stroke.path.at(f64::from(step) / f64::from(STEPS));
        for (p, q) in (0..STEPS).map(|step| (at(step), at(step + 1))) {
            if (p.x - x) * (q.x - x) < 0.0 {
                let y = p.mix(q, (x - p.x) / (q.x - p.x)).y;
                found = Some(found.map_or((y, y), |(low, high)| (low.min(y), high.max(y))));
            }
        }
    }
    found
}

struct Tear {
    x: f64,
    low: f64,
    high: f64,
    deep: f64,
    turns: f64,
}

impl Tear {
    fn new(strokes: &[Stroke], x: f64, fold: &Fold) -> Self {
        let (low, high) = tall(strokes, x).unwrap_or_default();
        Self {
            x,
            low,
            high,
            deep: fold.gap * fold.wave,
            turns: fold.turns,
        }
    }

    fn at(&self, y: f64) -> f64 {
        let t = ((y - self.low) / (self.high - self.low).max(1e-9)).clamp(0.0, 1.0);
        self.deep
            .mul_add((t * self.turns * TAU).sin(), self.x)
    }

    fn line(&self, by: f64) -> Stroke {
        let spot = |step: u32| {
            let t = f64::from(step) / f64::from(STEPS);
            let y = (self.high - self.low).mul_add(t, self.low);
            P2::new(self.at(y) + by, y)
        };
        Stroke {
            ink: Ink::Thin,
            path: Path2::Poly((0..=STEPS).map(spot).collect()),
        }
    }
}

fn center(fold: &Fold, center: &mut Center) {
    let flat = |p: P2| P2::new(fold.x(p.x), p.y);
    match center {
        Center::Path(Path2::Line(a, b))
        | Center::Hidden(Path2::Line(a, b))
        | Center::Thin(a, b) => (*a, *b) = (flat(*a), flat(*b)),
        Center::Level { from, to, shelf, .. } => {
            (*from, *to) = (flat(*from), flat(*to));
            *shelf = shelf.map(|(tip, knee)| (flat(tip), flat(knee)));
        }
        Center::Path(path) | Center::Hidden(path) => {
            let p = path.at(0.5);
            *path = path.moved(1.0, 0.0, P2::new(fold.x(p.x) - p.x, 0.0));
        }
        Center::Cross(at, _) | Center::Ring { at, .. } | Center::Look { at, .. } => *at = flat(*at),
        Center::Radial(at, hub, _) | Center::Bolt(at, hub, _) => (*at, *hub) = (flat(*at), flat(*hub)),
        Center::Trace { at, reach, .. } => (*at, *reach) = (fold.point(*at), fold.area(reach)),
        Center::Steps { stops, .. } => {
            for stop in stops {
                *stop = fold.point(*stop);
            }
        }
    }
}

fn dense(ring: &[P2]) -> Vec<P2> {
    let next = ring.iter().cycle().skip(1);
    let each = ring.iter().zip(next).flat_map(|(a, b)| {
        let count = (a.to(*b) / FINE).ceil().clamp(1.0, 400.0);
        let steps = std::iter::successors(Some(0.0), |step| Some(step + 1.0));
        let steps = steps.take_while(move |step| *step < count);
        steps.map(move |step| a.mix(*b, step / count))
    });
    each.collect()
}

fn held(ring: &Loop, tear: Option<&Tear>, (after, far): (bool, f64)) -> Loop {
    let Some(tear) = tear else {
        return ring.clone();
    };
    let away = |p: P2| if after { p.x - tear.x } else { tear.x - p.x };
    let side = |least: f64| ring.iter().all(|own| away(own.0) > least);
    if side(tear.deep + FINE) && ring.iter().all(|own| own.1.abs() < 1e-9) {
        return ring.clone();
    }
    let (from, to) = if after { (tear.x, far) } else { (-far, tear.x) };
    let edge = [(from, -far), (to, -far), (to, far), (from, far)].map(|(x, y)| P2::new(x, y));
    let whole = [(-far, -far), (far, -far), (far, far), (-far, far)].map(|(x, y)| P2::new(x, y));
    let plain = |ring: &Loop| ring.iter().map(|own| own.0).collect::<Vec<P2>>();
    let by = |p: P2| tear.at(p.y) - tear.x;
    let bent = dense(&plain(&face(ring, &whole)));
    let bent: Loop = bent.into_iter().map(|p| (p.shift(-by(p), 0.0), 0.0)).collect();
    let kept = dense(&plain(&face(&bent, &edge)));
    kept.into_iter().map(|p| (p.shift(by(p), 0.0), 0.0)).collect()
}

type Tears = Vec<(Tear, Tear)>;

fn torn(fold: &Fold, view: &View) -> Tears {
    let tear = |x: f64| Tear::new(&view.strokes, x, fold);
    let cuts = fold.cuts.iter();
    cuts.map(|(a, b)| (tear(*a), tear(*b))).collect()
}

fn strokes(fold: &Fold, view: &View, tears: &Tears, lost: &mut bool) -> Vec<Stroke> {
    let seen = |own: &&(Tear, Tear)| own.0.high > own.0.low && own.1.high > own.1.low;
    let tears: Vec<&(Tear, Tear)> = tears.iter().filter(seen).collect();
    let gone = |p: P2| {
        tears
            .iter()
            .any(|(a, b)| p.x > a.at(p.y) && p.x < b.at(p.y))
    };
    let mut out = Vec::new();
    for stroke in &view.strokes {
        for path in clipped(&stroke.path, &|p| !gone(p)) {
            let p = path.at(0.5);
            let past = |end: &Tear| p.x >= end.at(p.y) - 1e-6;
            let own = tears.iter().filter(|(_, end)| past(end));
            let mut own = own.map(|(_, end)| fold.x(end.x) - end.x);
            let by = own.next_back().unwrap_or_else(|| fold.x(-FAR) + FAR);
            out.push(Stroke {
                ink: stroke.ink,
                path: path.moved(1.0, 0.0, P2::new(by, 0.0)),
            });
        }
        let hid = clipped(&stroke.path, &gone);
        *lost |= stroke.ink != Ink::Thin
            && hid
            .iter()
            .any(|path| (path.at(0.0).y - path.at(1.0).y).abs() > 1e-4);
    }
    for (a, b) in tears {
        out.push(a.line(fold.x(a.x) - a.x));
        out.push(b.line(fold.x(b.x) - b.x));
    }
    out
}

fn quarter(view: &mut View, back: bool) {
    let sign = if back { 1.0 } else { -1.0 };
    let angle = sign * FRAC_PI_2;
    let go = |p: P2| P2::new(-sign * p.y, sign * p.x);
    for stroke in &mut view.strokes {
        stroke.path = stroke.path.moved(1.0, angle, P2::default());
    }
    for p in view.cut.iter_mut().flat_map(|own| &mut own.1).flatten() {
        p.0 = go(p.0);
    }
    for own in &mut view.centers {
        match own {
            Center::Path(path) | Center::Hidden(path) => {
                *path = path.moved(1.0, angle, P2::default())
            }
            Center::Thin(a, b)
            | Center::Radial(a, b, _)
            | Center::Bolt(a, b, _) => (*a, *b) = (go(*a), go(*b)),
            Center::Level { from, to, shelf, .. } => {
                (*from, *to) = (go(*from), go(*to));
                *shelf = shelf.map(|(tip, knee)| (go(tip), go(knee)));
            }
            Center::Cross(at, arms) => {
                *at = go(*at);
                if back {
                    arms.rotate_right(1);
                } else {
                    arms.rotate_left(1);
                }
            }
            Center::Ring { at, .. } | Center::Look { at, .. } => *at = go(*at),
            Center::Trace { .. } | Center::Steps { .. } => {}
        }
    }
    for spot in view.tips.iter_mut().flat_map(|tip| &mut tip.spots) {
        *spot = go(*spot);
    }
}

fn along(bodies: &[Body]) -> V3 {
    let axles = axle::axles(bodies);
    let way = axles.first().map_or(V3::X, |own| own.way);
    let near = |own: &V3| own.dot(way).abs() > 1.0 - 1e-6;
    [V3::X, V3::Y, V3::Z].into_iter().find(near).unwrap_or(V3::X)
}

pub(crate) fn shorten(
    root: &Node,
    views: &mut [View],
    (reach, bodies): (&Box3, &[Body]),
) -> Vec<String> {
    let many = bodies.len() > 1;
    let way = if many { along(bodies) } else { V3::X };
    let fold = match read(root, reach, (way, many)) {
        Ok(Some(fold)) => fold,
        Ok(None) => return Vec::new(),
        Err(message) => return vec![message],
    };
    let mut lost = false;
    let far = reach.size().size() + 10.0;
    let (named, mut wrong) = broken(root, fold.cuts.len());
    let unknown = named
        .iter()
        .filter(|(name, _)| views.iter().all(|view| view.name != **name));
    wrong.extend(unknown.map(|(name, _)| {
        format!("cad.short_in names the view `{name}`, and the sheet has none of that name")
    }));
    for view in views.iter_mut().filter(|view| view.scale.is_none()) {
        let Some(chosen) = chosen_cuts(&named, &view.name, fold.cuts.len()) else {
            continue;
        };
        let Some(picked) = fold.pick(&chosen) else {
            continue;
        };
        let level = |own: V3| own.dot(way).abs() > 1.0 - 1e-9;
        if level(view.camera.right) {
            folded(&picked.toward(view.camera.right), view, far, &mut lost);
        } else if many && level(view.camera.up) {
            quarter(view, false);
            folded(&picked.toward(view.camera.up), view, far, &mut lost);
            quarter(view, true);
        }
    }
    if lost {
        wrong.push(
            "the stretch cad.short leaves out is not plain: an edge inside it is not drawn"
                .to_owned(),
        );
    }
    wrong
}

fn parse_entry(entry: &str, count: usize) -> Result<(&str, Option<usize>), String> {
    let Some((name, raw)) = entry.split_once(':') else {
        return Ok((entry, None));
    };
    let index = raw.parse::<usize>().ok().filter(|i| *i < count);
    index.map(|i| (name, Some(i))).ok_or_else(|| {
        format!("cad.short_in entry `{entry}` picks a stretch that cad.short does not have (expected 0..{count})")
    })
}

fn chosen_cuts(named: &[(&str, Option<usize>)], view: &str, count: usize) -> Option<Vec<usize>> {
    if named.is_empty() {
        return Some((0..count).collect());
    }
    let mut picked = Vec::new();
    for (name, which) in named {
        if *name != view {
            continue;
        }
        match which {
            None => return Some((0..count).collect()),
            Some(index) => {
                if !picked.contains(index) {
                    picked.push(*index);
                }
            }
        }
    }
    picked.sort_unstable();
    (!picked.is_empty()).then_some(picked)
}

fn broken(root: &Node, count: usize) -> (Vec<(&str, Option<usize>)>, Vec<String>) {
    let raw: Vec<&str> = match root.hint("cad", "short_in") {
        Some(Value::List(names)) => names.iter().filter_map(Value::text).collect(),
        Some(one) => one.text().into_iter().collect(),
        None => Vec::new(),
    };
    let mut entries = Vec::new();
    let mut wrong = Vec::new();
    for text in raw {
        match parse_entry(text, count) {
            Ok(entry) => entries.push(entry),
            Err(message) => wrong.push(message),
        }
    }
    (entries, wrong)
}

fn folded(fold: &Fold, view: &mut View, far: f64, lost: &mut bool) {
    let tears = torn(fold, view);
    view.strokes = strokes(fold, view, &tears, lost);
    let last = fold.cuts.len();
    for (_, found) in &mut view.cut {
        let mut next = Vec::new();
        for piece in 0..=last {
            let start = piece.checked_sub(1).and_then(|own| tears.get(own));
            let stop = tears.get(piece);
            let cut = piece.checked_sub(1).and_then(|own| fold.cuts.get(own));
            let from = cut.map_or(-FAR, |cut| cut.1);
            let by = fold.x(from) - from;
            for ring in found.iter() {
                let ring = held(ring, start.map(|own| &own.1), (true, far));
                let mut ring = held(&ring, stop.map(|own| &own.0), (false, far));
                for p in &mut ring {
                    p.0 = p.0.shift(by, 0.0);
                }
                if ring.len() > 2 {
                    next.push(ring);
                }
            }
        }
        *found = next;
    }
    for one in &mut view.centers {
        center(fold, one);
    }
    for size in &mut view.sizes {
        fold.size(size);
    }
    for mark in &mut view.marks {
        fold.site(&mut mark.site);
    }
    let slit = |p: &P2| fold.cuts.iter().any(|(a, b)| p.x > a - fold.gap && p.x < b + fold.gap);
    for tip in &mut view.tips {
        if !tip.spots.iter().all(slit) {
            tip.spots.retain(|p| !slit(p));
        }
        for spot in &mut tip.spots {
            spot.x = fold.x(spot.x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{chosen_cuts, parse_entry};

    #[test]
    fn short_in_selects_all_or_indexed_stretches_per_view() {
        let entries = [
            parse_entry("left:0", 2),
            parse_entry("section_top", 2),
        ];
        assert!(entries.iter().all(Result::is_ok));
        let named: Vec<(&str, Option<usize>)> = entries.into_iter().flatten().collect();
        assert_eq!(chosen_cuts(&named, "left", 2), Some(vec![0]));
        assert_eq!(chosen_cuts(&named, "section_top", 2), Some(vec![0, 1]));
        assert_eq!(chosen_cuts(&named, "front", 2), None);
        assert_eq!(chosen_cuts(&[], "left", 2), Some(vec![0, 1]));
        assert!(parse_entry("left:2", 2).is_err());
        assert!(parse_entry("left:x", 2).is_err());
    }
}
