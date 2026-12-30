use arc_machine::{Node, Value};
use arc_kernel::solid::{Box3, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::layout::sheet::View;
use crate::layout::marks::Size;
use crate::layout::signs::Site;
use crate::project::view::detail::{clipped, face};
use crate::project::view::lines::Center;

const GAP: f64 = 0.04;
const WAVE: f64 = 0.3;
const STEPS: u32 = 48;

struct Fold {
    cuts: Vec<(f64, f64)>,
    gap: f64,
}

impl Fold {
    fn x(&self, x: f64) -> f64 {
        self.cuts.iter().fold(x, |sum, (a, b)| {
            let out = (b - a - self.gap).max(0.0);
            sum - out * ((x - a) / (b - a)).clamp(0.0, 1.0)
        })
    }

    fn point(&self, p: V3) -> V3 {
        V3::new(self.x(p.x), p.y, p.z)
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
                let way = pose.x.x;
                if way.abs() > 1.0 - 1e-9 {
                    for end in [a, b] {
                        end.0 = (self.x(way.mul_add(end.0, pose.at.x)) - pose.at.x) * way;
                    }
                } else {
                    pose.at = self.point(pose.at);
                }
            }
        }
    }
}

fn read(root: &Node, reach: &Box3) -> Result<Option<Fold>, String> {
    let Some(value) = root.hint("cad", "short") else {
        return Ok(None);
    };
    let wrong = || {
        format!(
            "cad.short names a plain stretch to leave out, from and to along the part, such as [40 mm, 160 mm]; here the part runs from {} to {} mm",
            reach.low.x, reach.high.x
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
    let mut cuts = cuts.filter(|cuts| !cuts.is_empty()).ok_or_else(wrong)?;
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let inside = |(a, b): &(f64, f64)| *a > reach.low.x && b > a && *b < reach.high.x;
    let apart = cuts
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if a.1 < b.0));
    if !apart || !cuts.iter().all(inside) {
        return Err(wrong());
    }
    let kept = cuts
        .iter()
        .fold(reach.size().x, |sum, (a, b)| sum - (b - a));
    let least = cuts.iter().map(|(a, b)| b - a).fold(f64::MAX, f64::min);
    let gap = (kept * GAP).min(least);
    Ok(Some(Fold { cuts, gap }))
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
}

impl Tear {
    fn new(strokes: &[Stroke], x: f64, gap: f64) -> Option<Self> {
        let (low, high) = tall(strokes, x)?;
        let deep = gap * WAVE;
        Some(Self { x, low, high, deep })
    }

    fn at(&self, y: f64) -> f64 {
        let t = ((y - self.low) / (self.high - self.low).max(1e-9)).clamp(0.0, 1.0);
        self.deep
            .mul_add((t * 1.5 * std::f64::consts::TAU).sin(), self.x)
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
        | Center::Thin(a, b)
        | Center::Level { from: a, to: b, .. } => (*a, *b) = (flat(*a), flat(*b)),
        Center::Path(path) => {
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

fn strokes(fold: &Fold, view: &View, lost: &mut bool) -> Vec<Stroke> {
    let tear = |x: f64| Tear::new(&view.strokes, x, fold.gap);
    let tears: Vec<(Tear, Tear)> = fold
        .cuts
        .iter()
        .filter_map(|(a, b)| Some((tear(*a)?, tear(*b)?)))
        .collect();
    let gone = |p: P2| {
        tears
            .iter()
            .any(|(a, b)| p.x > a.at(p.y) && p.x < b.at(p.y))
    };
    let mut out = Vec::new();
    for stroke in &view.strokes {
        for path in clipped(&stroke.path, &|p| !gone(p)) {
            let p = path.at(0.5);
            let past = tears.iter().zip(&fold.cuts);
            let by = past
                .filter(|((_, end), _)| p.x >= end.at(p.y) - 1e-6)
                .fold(0.0, |sum, (_, (a, b))| sum - (b - a - fold.gap));
            out.push(Stroke {
                ink: stroke.ink,
                path: path.moved(1.0, 0.0, P2::new(by, 0.0)),
            });
        }
        let hid = clipped(&stroke.path, &gone);
        *lost |= hid
            .iter()
            .any(|path| (path.at(0.0).y - path.at(1.0).y).abs() > 1e-4);
    }
    for (a, b) in &tears {
        out.push(a.line(fold.x(a.x) - a.x));
        out.push(b.line(fold.x(b.x) - b.x));
    }
    out
}

pub(crate) fn shorten(root: &Node, views: &mut [View], reach: &Box3) -> Vec<String> {
    let fold = match read(root, reach) {
        Ok(Some(fold)) => fold,
        Ok(None) => return Vec::new(),
        Err(message) => return vec![message],
    };
    let mut lost = false;
    let far = reach.size().size() + 10.0;
    for view in views {
        let level = view.camera.right.dot(V3::X) > 1.0 - 1e-9;
        if !level || view.scale.is_some() {
            continue;
        }
        view.strokes = strokes(&fold, view, &mut lost);
        let ends = fold.cuts.iter().map(|cut| cut.1);
        let starts = std::iter::once(reach.low.x - far).chain(ends);
        let stops = fold.cuts.iter().map(|cut| cut.0);
        let kept: Vec<(f64, f64)> = starts.zip(stops.chain([reach.high.x + far])).collect();
        for (_, found) in &mut view.cut {
            let mut next = Vec::new();
            for (a, b) in &kept {
                let (low, high) = (-far, far);
                let edge =
                    [(*a, low), (*b, low), (*b, high), (*a, high)].map(|(x, y)| P2::new(x, y));
                let by = fold.x(*b) - b;
                for ring in found.iter() {
                    let mut ring = face(ring, &edge);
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
            center(&fold, one);
        }
        for size in &mut view.sizes {
            fold.size(size);
        }
        for mark in &mut view.marks {
            fold.site(&mut mark.site);
        }
        for tip in view.tips.iter_mut().flat_map(|tip| &mut tip.spots) {
            tip.x = fold.x(tip.x);
        }
    }
    if lost {
        vec![
            "the stretch cad.short leaves out is not plain: an edge inside it is not drawn"
                .to_owned(),
        ]
    } else {
        Vec::new()
    }
}
