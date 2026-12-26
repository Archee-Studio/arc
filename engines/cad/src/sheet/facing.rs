use std::collections::VecDeque;

use arc_design::{Node, Value, face};
use arc_solid::{Body, V3};

use super::lines::{self, Center, Held};
use super::{View, detail, letter, settled};
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke, cell_coord};
use crate::marks::{Frame, Role, Size};
use crate::paper::{Anchor, Item, Words, wide};
use crate::sight::{Scene, see};

const DEEP: f64 = 1e-3;
const BESIDE: f64 = 5e-3;
const CELLS: usize = 96;
const COUNT: u16 = 96;
const TALL: f64 = 5.0;
const NEAR: f64 = 0.01;
const FACETS: u32 = 64;
const TRUE: f64 = 1e-3;
const BAND: f64 = 0.06;
const SPOTS: [f64; 5] = [0.12, 0.88, 0.25, 0.75, 0.5];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fold {
    Along(usize, P2),
    Spun(f64),
}

struct Wanted {
    path: String,
    at: V3,
    normal: V3,
    whole: bool,
    moved: bool,
}

fn read(root: &Node, value: &Value) -> Result<Wanted, String> {
    let path = value.field("of").unwrap_or(value).text();
    let path = path.ok_or_else(|| {
        "`cad.aux` names a sloped face, such as `aux = \"ramp.top\"` or \
         `aux = { of = \"ramp.top\", whole = true, moved = true }`"
            .to_owned()
    })?;
    let missing = || {
        format!(
            "`{path}` in cad.aux is no face; give the solid and its face, such as `ramp.top` or `plate.side3`"
        )
    };
    let (owner, name) = path.rsplit_once('.').ok_or_else(missing)?;
    let (node, pose) = detail::found(root, owner)
        .ok_or_else(|| format!("{}: {}", missing(), detail::lost(root, owner)))?;
    let face = pose.then(&face(node, name).ok_or_else(missing)?);
    if matches!(name, "side") {
        return Err(format!(
            "`{path}` in cad.aux is round; a view square to a face needs a flat one"
        ));
    }
    let flag = |name: &str| value.field(name).and_then(Value::flag) == Some(true);
    Ok(Wanted {
        path: path.to_owned(),
        at: face.at,
        normal: face.x,
        whole: flag("whole"),
        moved: flag("moved"),
    })
}

fn along(main: &Camera, normal: V3) -> Option<(Camera, P2)> {
    let way = main.flat(normal);
    if normal.dot(main.toward).abs() > 1e-6 || way.x.abs().min(way.y.abs()) < 1e-6 {
        return None;
    }
    let edge = main.right * way.y - main.up * way.x;
    let deep = -main.toward;
    let camera = Camera {
        right: edge * way.y + deep * way.x,
        up: deep * way.y - edge * way.x,
        toward: normal,
    };
    Some((camera, way))
}

fn upright(camera: &Camera, way: P2) -> (Camera, f64) {
    let turn = way.x.atan2(way.y);
    let half = std::f64::consts::PI;
    let turn = if turn > half / 2.0 {
        turn - half
    } else if turn < -half / 2.0 {
        turn + half
    } else {
        turn
    };
    let (sin, cos) = turn.sin_cos();
    let spun = Camera {
        right: camera.right * cos - camera.up * sin,
        up: camera.right * sin + camera.up * cos,
        toward: camera.toward,
    };
    (spun, turn)
}

struct Patch<'a> {
    body: &'a Body,
    camera: Camera,
    level: f64,
    area: Box2,
    held: Vec<bool>,
}

impl Patch<'_> {
    fn on(&self, p: P2) -> bool {
        let Camera { right, up, toward } = self.camera;
        let at = |level: f64| right * p.x + up * p.y + toward * level;
        self.body.contains(at(self.level - DEEP)) && !self.body.contains(at(self.level + DEEP))
    }

    fn step(&self) -> P2 {
        let size = |low: f64, high: f64| (high - low) / f64::from(COUNT);
        P2::new(
            size(self.area.low.x, self.area.high.x),
            size(self.area.low.y, self.area.high.y),
        )
    }

    fn middle(&self, index: usize) -> P2 {
        let step = self.step();
        let (row, column) = (index / CELLS, index % CELLS);
        let part = |at: usize| u16::try_from(at).map_or(0.0, f64::from);
        self.area
            .low
            .shift((part(column) + 0.5) * step.x, (part(row) + 0.5) * step.y)
    }

    fn beside(index: usize) -> impl Iterator<Item = usize> {
        let (row, column) = (index / CELLS, index % CELLS);
        let spots = [
            (row.wrapping_sub(1), column),
            (row + 1, column),
            (row, column.wrapping_sub(1)),
            (row, column + 1),
        ];
        let inside = spots.into_iter().filter(|(a, b)| *a < CELLS && *b < CELLS);
        inside.map(|(row, column)| row * CELLS + column)
    }

    fn spread(&self, starts: Vec<usize>, open: &[bool]) -> Vec<bool> {
        let mut seen = vec![false; CELLS * CELLS];
        let mut next = VecDeque::from(starts);
        while let Some(index) = next.pop_front() {
            let free = open.get(index) == Some(&true);
            let Some(slot) = seen.get_mut(index).filter(|slot| free && !**slot) else {
                continue;
            };
            *slot = true;
            next.extend(Self::beside(index));
        }
        seen
    }

    fn fill(&mut self, from: P2) {
        let face: Vec<bool> = (0..CELLS * CELLS)
            .map(|index| self.on(self.middle(index)))
            .collect();
        let near = (0..CELLS * CELLS)
            .filter(|index| face.get(*index) == Some(&true))
            .min_by(|a, b| {
                let far = |index: usize| self.middle(index).to(from);
                far(*a).total_cmp(&far(*b))
            });
        let own = self.spread(near.into_iter().collect(), &face);
        let rest: Vec<bool> = own.iter().map(|own| !own).collect();
        let rim = |index: &usize| {
            let (row, column) = (index / CELLS, index % CELLS);
            [row, column].iter().any(|at| *at == 0 || at + 1 == CELLS)
        };
        let outside = self.spread((0..CELLS * CELLS).filter(rim).collect(), &rest);
        self.held = outside.into_iter().map(|out| !out).collect();
    }

    fn cell(&self, p: P2) -> Option<usize> {
        let step = self.step();
        let place = |at: f64, low: f64, step: f64| {
            if at < low || step <= 0.0 {
                return None;
            }
            let est = cell_coord(at - low, step)?;
            for cand in [est - 1, est, est + 1] {
                if cand < 0 || cand >= i64::from(COUNT) {
                    continue;
                }
                let idx = u16::try_from(cand).ok()?;
                let lo = f64::from(idx).mul_add(step, low);
                let hi = f64::from(idx + 1).mul_add(step, low);
                if at >= lo && at < hi {
                    return Some(usize::from(idx));
                }
            }
            None
        };
        let row = place(p.y, self.area.low.y, step.y)?;
        Some(row * CELLS + place(p.x, self.area.low.x, step.x)?)
    }

    fn holds(&self, p: P2) -> bool {
        let Some(cell) = self.cell(p) else {
            return false;
        };
        let known = |index: usize| self.held.get(index) == Some(&true);
        let close = known(cell) || Self::beside(cell).any(known);
        if !close {
            return false;
        }
        let deep = known(cell) && Self::beside(cell).all(known);
        deep || (0..8).any(|turn| {
            let turn = std::f64::consts::FRAC_PI_4 * f64::from(turn);
            self.on(p.polar(BESIDE, turn))
        })
    }
}

fn patch<'a>(bodies: &'a [Body], camera: Camera, wanted: &Wanted) -> Option<Patch<'a>> {
    let level = camera.toward.dot(wanted.at);
    let from = camera.flat(wanted.at);
    let mut patch = bodies.iter().find_map(|body| {
        let corners = body.bounds()?.corners().map(|p| camera.flat(p));
        let area = Box2::around(corners)?;
        let patch = Patch {
            body,
            camera,
            level,
            area: Box2 {
                low: area.low.shift(-1.0, -1.0),
                high: area.high.shift(1.0, 1.0),
            },
            held: Vec::new(),
        };
        (0..CELLS * CELLS)
            .any(|index| patch.on(patch.middle(index)))
            .then_some(patch)
    })?;
    patch.fill(from);
    Some(patch)
}

fn closed(path: Path2, corners: &[(P2, usize)], reach: f64) -> Option<Path2> {
    let Path2::Line(a, b) = path else {
        return Some(path);
    };
    if a.to(b) < TRUE {
        return None;
    }
    let side = a.way(b).left();
    let snap = |end: P2| {
        if !end.x.is_finite() || !reach.is_finite() || reach <= 0.0 {
            return end;
        }
        let end_side = end.dot(side);
        let start = corners.partition_point(|&(p, _)| p.x <= end.x - reach);
        let hi_x = end.x + reach;
        let mut best: Option<(f64, usize, P2)> = None;
        for &(p, idx) in corners.iter().skip(start) {
            if p.x >= hi_x {
                break;
            }
            if (p.dot(side) - end_side).abs() >= TRUE {
                continue;
            }
            let dist = p.to(end);
            if dist >= reach {
                continue;
            }
            let take = match best {
                None => true,
                Some((bd, bi, _)) => {
                    let ord = dist.total_cmp(&bd);
                    ord.is_lt() || (ord.is_eq() && idx < bi)
                }
            };
            if take {
                best = Some((dist, idx, p));
            }
        }
        best.map_or(end, |(_, _, p)| p)
    };
    let (a, b) = (snap(a), snap(b));
    (a.to(b) > TRUE).then_some(Path2::Line(a, b))
}

fn kept(center: Center, held: &dyn Fn(P2) -> bool) -> Option<Center> {
    match center {
        Center::Path(path) => {
            let mut parts = detail::clipped(&path, held).into_iter();
            parts.next().map(Center::Path)
        }
        Center::Cross(at, arms) => held(at).then_some(Center::Cross(at, arms)),
        Center::Radial(at, hub, arm) => held(at).then_some(Center::Radial(at, hub, arm)),
        other => Some(other),
    }
}

fn clear(face: &[P2], way: P2, strokes: &[Stroke]) -> P2 {
    let run = way.left();
    let ends =
        |best: fn(f64, f64) -> f64, from: f64| face.iter().map(|p| p.dot(run)).fold(from, best);
    let (low, high) = (ends(f64::min, f64::MAX), ends(f64::max, f64::MIN));
    let span = high - low;
    let bw = BAND * span;
    let level = face.first().map_or(0.0, |p| p.dot(way));
    let ats = SPOTS.map(|share| share.mul_add(span, low));
    let mut best = [0.0_f64; 5];
    let inv = 1.0 / f64::from(FACETS);
    for stroke in strokes {
        let mut active = [true; 5];
        if let Path2::Line(a, b) = stroke.path {
            let (ra, rb) = (a.dot(run), b.dot(run));
            let (s_lo, s_hi) = (ra.min(rb), ra.max(rb));
            let s_top = a.dot(way).max(b.dot(way)) - level;
            let mut any = false;
            for i in 0..5 {
                let Some(flag) = active.get_mut(i) else {
                    continue;
                };
                let (Some(&cur), Some(&at)) = (best.get(i), ats.get(i)) else {
                    *flag = false;
                    continue;
                };
                let hit = s_top >= cur - 1e-9 && s_hi >= at - bw - 1e-9 && s_lo <= at + bw + 1e-9;
                *flag = hit;
                any |= hit;
            }
            if !any {
                continue;
            }
        }
        for step in 0..=FACETS {
            let p = stroke.path.at(f64::from(step) * inv);
            let pr = p.dot(run);
            let over = p.dot(way) - level;
            for i in 0..5 {
                if let (Some(&true), Some(&at), Some(slot)) =
                    (active.get(i), ats.get(i), best.get_mut(i))
                    && over > *slot
                    && (pr - at).abs() < bw
                {
                    *slot = over;
                }
            }
        }
    }
    let tries: [(f64, f64); 5] = [0, 1, 2, 3, 4].map(|i| {
        (
            ats.get(i).copied().unwrap_or_default(),
            best.get(i).copied().unwrap_or_default(),
        )
    });
    let free = tries.iter().find(|(_, over)| *over < 0.5);
    let least = tries.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let (at, over) = free.or(least).copied().unwrap_or_default();
    P2::default().along(run, at).along(way, level + over)
}

fn faced(
    root: &Node,
    bodies: &[Body],
    views: &mut Vec<View>,
    (wanted, mark, third): (&Wanted, char, bool),
) -> Result<(), String> {
    let path = &wanted.path;
    let square = |view: &&View| {
        view.name != "iso" && wanted.normal.dot(view.camera.toward).abs() > 1.0 - 1e-6
    };
    if let Some(view) = views.iter().find(square) {
        return Err(format!(
            "`{path}` already shows true size in the view `{}`; leave it out of cad.aux",
            view.name
        ));
    }
    let edge_on = views.iter().enumerate().find_map(|(index, view)| {
        let plain = view.name != "iso" && view.at.is_none() && view.scale.is_none();
        let (camera, way) = plain
            .then(|| along(&view.camera, wanted.normal))
            .flatten()?;
        Some((index, camera, way))
    });
    let Some((host, camera, way)) = edge_on else {
        return Err(format!(
            "no view shows `{path}` edge on, so nothing can carry its arrow; add that view to cad.views, or turn the part so the slope is seen from the front"
        ));
    };
    let (camera, fold) = if wanted.moved {
        let (camera, turn) = upright(&camera, way);
        (camera, Fold::Spun(turn))
    } else {
        let side = if third { 1.0 } else { -1.0 };
        (
            camera,
            Fold::Along(host, P2::new(way.x * side, way.y * side)),
        )
    };
    let seen = see(&Scene {
        bodies,
        whole: &vec![false; bodies.len()],
        camera,
        plane: None,
        hidden: false,
        bores: false,
        only_cut: false,
        plain: &[],
        rooms: &[],
        ribs: &[],
    });
    let patch = patch(bodies, camera, wanted).ok_or_else(|| {
        format!("nothing is left of `{path}` to show in cad.aux; other shapes cover it")
    })?;
    let held = |p: P2| wanted.whole || patch.holds(p);
    let shown = settled(&seen.strokes);
    let step = patch.step();
    let reach = if wanted.whole {
        0.0
    } else {
        step.x.hypot(step.y)
    };
    let mut corners: Vec<(P2, usize)> = shown
        .iter()
        .flat_map(|stroke| [stroke.path.at(0.0), stroke.path.at(1.0)])
        .enumerate()
        .map(|(idx, p)| (p, idx))
        .collect();
    corners.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.1.cmp(&b.1)));
    let strokes: Vec<Stroke> = shown
        .iter()
        .filter(|stroke| stroke.ink != Ink::Hidden)
        .flat_map(|stroke| {
            let parts = detail::clipped(&stroke.path, &held).into_iter();
            let parts = parts.filter_map(|path| closed(path, &corners, reach));
            parts.map(|path| Stroke {
                ink: stroke.ink,
                path,
            })
        })
        .collect();
    let centers = lines::centers(root, bodies, (&camera, strokes.as_slice()), Held::All);
    let centers = centers.into_iter().filter_map(|center| kept(center, &held));
    let centers = centers.collect();
    let cells = (0..CELLS * CELLS).filter(|index| patch.held.get(*index) == Some(&true));
    let spot = |p: P2| camera.right * p.x + camera.up * p.y + camera.toward * patch.level;
    if let Some(view) = views.get_mut(host) {
        let face: Vec<P2> = cells
            .map(|index| view.camera.flat(spot(patch.middle(index))))
            .collect();
        let at = clear(&face, way, &view.strokes);
        view.centers.push(Center::Look { at, way, mark });
    }
    let column = views.iter().map(|view| view.cell.1).max().unwrap_or(0) + 1;
    views.push(View {
        name: format!("aux {mark}"),
        camera,
        strokes,
        shades: Vec::new(),
        cut: Vec::new(),
        centers,
        sizes: Vec::new(),
        title: Some(mark.to_string()),
        cell: (0, column),
        planes: Vec::new(),
        at: None,
        scale: None,
        fold: Some(fold),
        tips: Vec::new(),
        traces: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        owners: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    });
    Ok(())
}

pub(super) fn facing(
    root: &Node,
    bodies: &[Body],
    views: &mut Vec<View>,
    (first, third): (usize, bool),
) -> Vec<String> {
    let asked = match root.hint("cad", "aux") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => return Vec::new(),
    };
    let mut wrong = Vec::new();
    let mut count = first;
    for value in asked {
        let made = read(root, value)
            .and_then(|wanted| faced(root, bodies, views, (&wanted, letter(count), third)));
        match made {
            Ok(()) => count += 1,
            Err(message) => wrong.push(message),
        }
    }
    wrong
}

pub(super) fn own(views: &mut [View], sizes: &mut Vec<Size>) {
    for view in views {
        if view.fold.is_none() {
            continue;
        }
        let camera = view.camera;
        let area = view
            .strokes
            .iter()
            .flat_map(|stroke| (0..=4).map(|step| stroke.path.at(f64::from(step) / 4.0)));
        let Some(area) = Box2::around(area) else {
            continue;
        };
        let inside = |p: V3| {
            let p = camera.flat(p);
            (area.low.x - NEAR..=area.high.x + NEAR).contains(&p.x)
                && (area.low.y - NEAR..=area.high.y + NEAR).contains(&p.y)
        };
        let crossed = |p: V3| {
            let p = camera.flat(p);
            let at = |center: &Center| matches!(center, Center::Cross(at, _) | Center::Radial(at, _, _) if at.to(p) < NEAR);
            view.centers.iter().any(at)
        };
        let (mine, rest) = std::mem::take(sizes).into_iter().partition(|size| {
            matches!(size, Size::Span { a, b, base, .. } if matches!(base.role, Role::Place)
                && camera.toward.dot(*b - *a).abs() < NEAR
                && inside(*a) && inside(*b)
                && (crossed(*a) || crossed(*b)))
        });
        *sizes = rest;
        let mine: Vec<Size> = mine;
        view.sizes.extend(mine);
    }
}

pub(super) fn look((at, way, mark): (P2, P2, char), frame: &Frame, items: &mut Vec<Item>) {
    let spot = |p: P2| frame.path(&Path2::Line(p, p)).at(0.0);
    let from = spot(at);
    let way = from.way(spot(at.along(way, 1.0)));
    let (tip, tail) = (from.along(way, 2.0), from.along(way, 12.0));
    items.push(Item::Stroke(Stroke {
        ink: Ink::Dim,
        path: Path2::Line(tail, tip),
    }));
    items.push(Item::Arrow { tip, from: tail });
    items.push(Item::Words(Words {
        at: tail.shift(2.0, 0.5),
        text: mark.to_string(),
        height: TALL,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
}

pub(super) fn spun(turn: f64, title: &str, at: P2, items: &mut Vec<Item>) {
    let start = at.x + wide(title, TALL) / 2.0 + 1.5;
    let r = 0.4 * TALL;
    let center = P2::new(start + r, at.y + 0.4 * TALL);
    let half = std::f64::consts::PI;
    let (from, sweep) = if turn > 0.0 {
        (-half / 6.0, half * 4.0 / 3.0)
    } else {
        (half * 7.0 / 6.0, -half * 4.0 / 3.0)
    };
    let end = from + sweep;
    let tip = center.polar(r, end);
    let back = center.polar(r, end - 0.9 * sweep.signum());
    items.push(Item::Stroke(Stroke {
        ink: Ink::Dim,
        path: Path2::Arc {
            center,
            radius: r,
            from,
            sweep,
        },
    }));
    items.push(Item::Arrow { tip, from: back });
    let angle = (turn.abs().to_degrees() * 10.0).round() / 10.0;
    items.push(Item::Words(Words {
        at: P2::new(start + 2.0 * r + 1.5, at.y),
        text: format!("{angle}\u{b0}"),
        height: TALL,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
}
