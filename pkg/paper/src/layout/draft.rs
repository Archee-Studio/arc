use arc_machine::{Moved, Value};
use arc_kernel::solid::{Body, Box3, V3};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::layout::order::Order;
use crate::layout::sheet::{Note, Pass, View, project};
use crate::layout::marks::{
    Base, Form, Frame, Input, Scene, Size, Sketch, Written, filled, reading_with, shifted, spots,
    spots_with, told,
};
use crate::project::part::axle::Axle;
use crate::project::part::thread;
pub(crate) use crate::layout::rules::steer::{CutKind, DimRule, Side, SpanAxis, SpanFact, SpanRole, Steer, ViewRole};
pub(crate) use crate::project::view::lines::Center;

fn even(value: f64) -> f64 {
    let half = 2.0 * value;
    if (half - half.round()).abs() < 1e-6 {
        value
    } else {
        value.round()
    }
}

pub(crate) fn overall(bodies: &[Body], reach: &Box3, written: &Written) -> Vec<Size> {
    let size = reach.size();
    let low = reach.low;
    let ways: &[(V3, f64)] = if bodies.len() > 1 {
        &[(V3::X, size.x), (V3::Y, size.y), (V3::Z, size.z)]
    } else {
        &[(V3::X, size.x)]
    };
    ways.iter()
        .filter(|(_, value)| *value > 1e-6)
        .map(|(way, value)| Size::Span {
            a: low,
            b: low + *way * *value,
            around: *reach,
            label: written.length(if bodies.len() > 1 {
                even(*value)
            } else {
                *value
            }),
            value: *value,
            cut: false,
            base: Base::default(),
        })
        .collect()
}

pub(crate) fn span_on(reach: &Box3, way: V3) -> f64 {
    let s = reach.size();
    s.x.mul_add(way.x.abs(), s.y.mul_add(way.y.abs(), s.z * way.z.abs()))
}

fn plain_num(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn bare(s: &str) -> &str {
    match s.split_once("x ") {
        Some((n, r)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => r,
        _ => s,
    }
}

fn threaded(s: &str) -> bool {
    let r = bare(s);
    r.strip_prefix("Tr")
        .or_else(|| r.strip_prefix('M'))
        .is_some_and(|t| t.as_bytes().first().is_some_and(u8::is_ascii_digit))
}

fn bare_d(s: &str) -> bool {
    bare(s).strip_prefix('\u{2300}').is_some_and(plain_num)
}

pub(crate) fn round_bbox(round: &Size, way: V3, value: f64, reach: &Box3, near: f64) -> bool {
    let Size::Round {
        from,
        to,
        value: d,
        hole: false,
        ..
    } = round
    else {
        return false;
    };
    let axis = (*to - *from).unit();
    let other = axis.cross(way).unit();
    let mid = reach.middle();
    let off = (*from - mid)
        .dot(way)
        .abs()
        .max((*from - mid).dot(other).abs());
    (d - value).abs() < near
        && axis.dot(way).abs() <= 1e-6
        && (span_on(reach, way) - d).abs() < near
        && (span_on(reach, other) - d).abs() < near
        && off < near
}

pub(crate) fn is_round_span(round: &Size, span: &Size, reach: &Box3, near: f64) -> bool {
    matches!(
        span,
        Size::Span {
            a,
            b,
            value,
            cut: false,
            base,
            label,
            ..
        } if base.role == crate::layout::marks::Role::Own
            && !base.stated
            && base.seen == [0; 6]
            && plain_num(label)
            && round_bbox(round, (*b - *a).unit(), *value, reach, near)
    )
}

pub(crate) fn round_pair(one: &Size, two: &Size, near: f64) -> (bool, bool) {
    let (
        Size::Round {
            from: a,
            to: b,
            value: v1,
            label: own,
            own: first,
            ..
        },
        Size::Round {
            from: c,
            to: d,
            value: v2,
            label: other,
            own: second,
            ..
        },
    ) = (one, two)
    else {
        return (false, false);
    };
    let (ab, cd) = (*b - *a, *d - *c);
    let way = ab.unit();
    let long = ab.size();
    let (near_d, far_d) = ((*c - *a).dot(way), (*d - *a).dot(way));
    let apart = near_d.min(far_d) > long + 1e-6 || near_d.max(far_d) < -1e-6;
    let coaxial = long >= 1e-6 && cd.size() >= 1e-6 && way.cross(*c - *a).size() < 1e-4;
    if coaxial && !apart && (v1 - v2).abs() < near && way.cross(cd.unit()).size() < 1e-6 {
        let (t1, t2) = (threaded(own), threaded(other));
        if t1 && bare_d(other) {
            return (true, false);
        }
        if t2 && bare_d(own) {
            return (true, true);
        }
    }
    let dup = own == other && ab.cross(*c - *a).size() < 1e-6 && !(*first && *second && apart);
    (dup, false)
}

pub(crate) fn centres(order: &mut Order<'_>, views: &mut [View], turn: f64) {
    let names = match order.hint("centres") {
        Some(Value::Flag(false)) => Vec::new(),
        Some(Value::Text(_) | Value::List(_)) => order.texts("centres").unwrap_or_default(),
        _ => return,
    };
    let frame = |view: &View| Frame {
        camera: view.camera,
        scale: 1.0,
        turn,
    };
    let found: Vec<Vec<Result<Vec<P2>, String>>> = views
        .iter()
        .map(|view| spots(order.root, frame(view), &view.strokes, &names))
        .collect();
    let mut known = names.is_empty();
    for index in 0..names.len() {
        let mut each = found.iter().filter_map(|view| view.get(index));
        if each.clone().any(Result::is_ok) {
            known = true;
        } else if let Some(Err(message)) = each.next() {
            let text = format!("`{}.cad.centres`: {message}", order.root.path);
            order.notes.push(Note(text));
        }
    }
    if !known {
        return;
    }
    for (view, found) in views.iter_mut().zip(found) {
        let frame = frame(view);
        let spots: Vec<P2> = found.into_iter().flatten().flatten().collect();
        view.centers.retain(|center| center.among(&frame, &spots));
    }
}

pub(crate) type Inputs<'a> = &'a dyn Fn() -> Vec<Moved>;

fn shifts(inputs: &[Moved], frame: &Frame, pass: Pass) -> Vec<Input> {
    let shift = |input: &Moved| {
        let (threads, _) = thread::read(&input.design.root);
        let bodies = thread::shaped(&input.bodies, &threads);
        let strokes = project(&input.design, &bodies, frame.camera, pass);
        shifted(&input.name, input.by, &frame.strokes(&strokes))
    };
    inputs.iter().map(shift).collect()
}

fn has_num(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut rest = text;
    while let Some(at) = rest.find(needle) {
        let Some((head, tail)) = rest.split_at_checked(at) else {
            return false;
        };
        let Some(tail) = tail.strip_prefix(needle) else {
            return false;
        };
        let ok = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_digit() && c != '.' && c != ',');
        if ok(head.chars().next_back()) && ok(tail.chars().next()) {
            return true;
        }
        rest = tail;
    }
    false
}

fn notes_say(notes: Option<&Value>, label: &str) -> bool {
    let Some(notes) = notes else {
        return false;
    };
    let comma = label.replace('.', ",");
    crate::project::view::side::texts(notes).into_iter().any(|line| {
        let lower = line.to_lowercase();
        let kind = lower.contains("thick") || lower.contains("t =") || lower.contains("t=");
        kind && (has_num(&lower, label) || has_num(&lower, &comma))
    })
}

fn dim_names(value: &Value) -> Vec<&str> {
    match value {
        Value::Text(name) => vec![name.as_str()],
        Value::List(items) => items.iter().filter_map(Value::text).collect(),
        _ => Vec::new(),
    }
}

fn suppress_hidden(
    order: &Order<'_>,
    frame: Frame,
    view: &View,
    form: &Form,
    (first, many): (bool, bool),
    kept: &mut Vec<Size>,
) {
    let limit = if many { 1 } else { usize::MAX };
    for node in order.root.walk().take(limit) {
        let Some(Value::List(items)) = node.hint("cad", "dims") else {
            continue;
        };
        let home = node
            .path
            .strip_prefix(order.root.path.as_str())
            .unwrap_or("")
            .trim_start_matches('.');
        for value in items {
            if !matches!(value, Value::Record(_)) {
                continue;
            }
            let role = if first {
                ViewRole::First
            } else {
                ViewRole::Other
            };
            let Ok(steer) = Steer::read(value) else {
                continue;
            };
            if !steer.matches_view(&view.name, role) {
                continue;
            }
            let Some(hidden) = value.field("hide") else {
                continue;
            };
            let raw = dim_names(hidden);
            let full: Vec<String> = raw
                .iter()
                .map(|name| {
                    if home.is_empty() || name.starts_with(home) {
                        (*name).to_owned()
                    } else {
                        format!("{home}.{name}")
                    }
                })
                .collect();
            let refs: Vec<&str> = full.iter().map(String::as_str).collect();
            let found = spots_with(order.root, frame, form, &refs);
            if raw.len() == 1 {
                let pts: Vec<P2> = found.into_iter().flatten().flatten().collect();
                if pts.is_empty() {
                    continue;
                }
                kept.retain(|size| match size {
                    Size::Round { from, to, .. } => {
                        let (a, b) = (frame.flat(*from), frame.flat(*to));
                        let m = a.mix(b, 0.5);
                        !pts.iter()
                            .any(|p| p.to(a) < 0.05 || p.to(b) < 0.05 || p.to(m) < 0.05)
                    }
                    _ => true,
                });
            } else if raw.len() >= 2 {
                let side = steer.side;
                let aligned = value.field("aligned").and_then(Value::flag) == Some(true);
                let ends: Vec<Option<P2>> = found
                    .into_iter()
                    .map(|r| r.ok()?.into_iter().next())
                    .collect();
                for pair in ends.windows(2) {
                    let [Some(p), Some(q)] = *pair else { continue };
                    let close = |a: P2, b: P2, c: P2, d: P2, w: P2| {
                        let g = |u: P2, v: P2| P2::new(u.x - v.x, u.y - v.y).dot(w).abs();
                        (g(a, c) < 0.05 && g(b, d) < 0.05) || (g(a, d) < 0.05 && g(b, c) < 0.05)
                    };
                    let hit = |fa: P2, fb: P2| {
                        let d = fa.way(fb);
                        if aligned {
                            let w = p.way(q);
                            d.dot(w).abs() > 1.0 - 1e-3 && close(fa, fb, p, q, w)
                        } else {
                            let cx = !matches!(side, Some(Side::Left | Side::Right))
                                && (p.x - q.x).abs() > 1e-6;
                            let cy = !matches!(side, Some(Side::Above | Side::Below))
                                && (p.y - q.y).abs() > 1e-6;
                            let hx = cx
                                && d.x.abs() > 1.0 - 1e-3
                                && close(fa, fb, p, q, P2::new(1.0, 0.0));
                            let hy = cy
                                && d.y.abs() > 1.0 - 1e-3
                                && close(fa, fb, p, q, P2::new(0.0, 1.0));
                            hx || hy
                        }
                    };
                    kept.retain(|size| match size {
                        Size::Span { a, b, .. } => !hit(frame.flat(*a), frame.flat(*b)),
                        _ => true,
                    });
                }
            }
        }
    }
}

pub(crate) fn sketch(
    order: &mut Order<'_>,
    views: &mut [View],
    sizes: Vec<Size>,
    (turn, auto, many): (f64, bool, bool),
    written: &Written,
    inputs: Inputs<'_>,
) -> Vec<Size> {
    let names = match order.hint("centres") {
        Some(Value::Flag(false)) => Some(Vec::new()),
        Some(Value::Text(_) | Value::List(_)) => order.texts("centres"),
        _ => None,
    };
    let alone = views.iter().filter(|view| view.name != "iso").count() == 1;
    let has_edge = order.plate.as_ref().is_some_and(|plate| {
        views
            .iter()
            .any(|view| view.name != "iso" && !plate.faces(&view.camera))
    });
    let pass = if order.hidden() == Some(false) {
        Pass::Outside
    } else {
        Pass::Through
    };
    let mut kept = sizes;
    let mut wrong = Vec::new();
    let mut done = false;
    for (index, view) in views.iter_mut().enumerate() {
        let frame = Frame {
            camera: view.camera,
            scale: 1.0,
            turn,
        };
        let strokes = frame.strokes(&view.strokes);
        let form = Form::read(&strokes);
        suppress_hidden(order, frame, view, &form, (index == 0, many), &mut kept);
        let scene = Scene {
            root: order.root,
            frame,
            name: &view.name,
            first: index == 0,
            many,
        };
        let faced = order
            .plate
            .as_ref()
            .filter(|plate| view.name != "iso" && plate.faces(&view.camera));
        let own = auto && !done && faced.is_some();
        let read = reading_with(&scene, form, &mut wrong);
        let inputs = if own {
            shifts(&inputs(), &frame, pass)
        } else {
            Vec::new()
        };
        let flags = (faced.is_some(), own);
        let solid = (faced.is_some() || own).then(|| filled(&strokes));
        let none = |_: P2| false;
        let check: &dyn Fn(P2) -> bool = match &solid {
            Some(f) => f,
            None => &none,
        };
        let Some(mut sketch) = Sketch::new(read, check, flags, &inputs) else {
            continue;
        };
        if faced.is_some() && !done {
            let found = told(&scene, &sketch);
            order.told.extend(found);
        }
        if faced.is_some() {
            let back = Frame {
                turn: -turn,
                ..frame
            };
            let mut axes = std::mem::take(&mut sketch.choice.axes);
            if let Some(names) = names.as_ref() {
                let held = spots(order.root, frame, &view.strokes, names);
                let held: Vec<P2> = held.into_iter().flatten().flatten().collect();
                axes.retain(|path| {
                    let on = |at: &P2| match path {
                        Path2::Line(a, b) => {
                            let way = a.way(*b);
                            let off = P2::new(at.x - a.x, at.y - a.y);
                            off.dot(way.left()).abs() < 0.05
                                && off.dot(way) > -0.05
                                && off.dot(way) < a.to(*b) + 0.05
                        }
                        Path2::Arc { center, .. } => center.to(*at) < 0.05,
                        _ => false,
                    };
                    held.iter().any(on)
                });
            }
            view.centers.retain(Center::kept);
            let axes = axes.iter().map(|path| Center::Path(back.path(path)));
            view.centers.extend(axes);
        }
        if let Some(plate) = faced.filter(|_| own) {
            done = true;
            let thick = written.length(plate.length);
            let noted_extra = !alone && !has_edge && notes_say(order.hint("notes"), &thick);
            kept = left(&mut sketch, &frame, (kept, alone));
            view.note = (alone || noted_extra).then(|| format!("t = {thick}"));
        } else {
            let mut gone: Vec<f64> = Vec::new();
            kept.retain(|size| match size {
                Size::Span { value, .. } | Size::Round { value, .. } => {
                    let again = gone.iter().any(|known| (known - value).abs() < 1e-6);
                    if again || !sketch.gives(*value) {
                        return true;
                    }
                    gone.push(*value);
                    false
                }
                _ => true,
            });
        }
        view.sketch = Some(sketch);
    }
    order.notes.extend(wrong.into_iter().map(Note));
    kept
}

pub(crate) fn steer_sizes(root: &arc_machine::Node, views: &mut [View], (count, reach): (usize, &Box3)) {
    let limit = if count > 1 { 1 } else { usize::MAX };
    let mut rules = Vec::new();
    for node in root.walk().take(limit) {
        let Some(Value::List(items)) = node.hint("cad", "dims") else {
            continue;
        };
        for value in items {
            if let Ok(Some(rule)) = DimRule::read(value) {
                rules.push(rule);
            }
        }
    }
    if rules.is_empty() {
        return;
    }
    for view in views {
        for size in &mut view.sizes {
            let Size::Span {
                a,
                b,
                label,
                cut,
                base,
                ..
            } = size
            else {
                continue;
            };
            let (fa, fb) = (view.camera.flat(*a), view.camera.flat(*b));
            let axis = if (fa.y - fb.y).abs() < 1e-6 && (fa.x - fb.x).abs() > 1e-6 {
                SpanAxis::Horizontal
            } else if (fa.x - fb.x).abs() < 1e-6 && (fa.y - fb.y).abs() > 1e-6 {
                SpanAxis::Vertical
            } else {
                SpanAxis::Other
            };
            let fact = SpanFact {
                cut: if *cut { CutKind::Cut } else { CutKind::Solid },
                axis,
                role: match base.centres {
                    (true, true) if crate::layout::deal::grounded(*a, *b, reach) => SpanRole::Feet,
                    (true, true) => SpanRole::Centres,
                    _ => SpanRole::Other,
                },
            };
            let own = rules.iter().filter(|rule| rule.matches_view(&view.name));
            let own: Vec<_> = own.filter(|rule| rule.matches_span(label, fact)).collect();
            for rule in own {
                if rule.steer.side.is_some() {
                    base.side = rule.steer.side;
                    base.stated = true;
                }
                if let Some(limits) = rule.limits.as_ref().filter(|_| plain(label)) {
                    label.push_str(limits);
                }
            }
        }
    }
}

pub(crate) fn parted(views: &mut [View], axles: &[Axle]) {
    let lies = |view: &View| {
        let whole = view.planes.iter().filter(|(_, around)| around.is_none());
        whole.map(|(plane, _)| plane).any(|plane| {
            let on = |axle: &&Axle| {
                axle.way.dot(plane.toward).abs() < 1e-6
                    && (axle.at - plane.at).dot(plane.toward).abs() < 1e-3
            };
            axles.iter().filter(on).count() > 1
        })
    };
    let titled: Vec<usize> = (0..views.len())
        .filter(|index| views.get(*index).is_some_and(|view| view.title.is_some()))
        .collect();
    let [only] = *titled else { return };
    let Some(view) = views.get_mut(only).filter(|view| lies(view)) else {
        return;
    };
    view.title = None;
    for view in views {
        let trace = |center: &Center| matches!(center, Center::Trace { .. });
        view.centers.retain(|center| !trace(center));
    }
}

fn plain(label: &str) -> bool {
    let rest = match label.split_once("x ") {
        Some((count, rest)) if count.parse::<usize>().is_ok() => rest,
        _ => label,
    };
    rest.trim_start_matches(['\u{2300}', 'R'])
        .trim_end_matches('\u{b0}')
        .parse::<f64>()
        .is_ok()
}

fn left(sketch: &mut Sketch, frame: &Frame, (sizes, alone): (Vec<Size>, bool)) -> Vec<Size> {
    let mut kept = Vec::new();
    for size in sizes {
        match &size {
            Size::Round { label, .. } | Size::Note { label, .. } if plain(label) => {}
            Size::Round { from, r, label, .. } if sketch.name(frame.flat(*from), *r, label) => {}
            Size::Note { at, label, .. } => {
                if !label.contains(" x 45") {
                    sketch.drop(frame.flat(*at));
                }
                kept.push(size);
            }
            Size::Span { a, b, .. } if alone || frame.flat(*a).to(frame.flat(*b)) > 1e-6 => {}
            Size::Angle { .. } => {}
            _ => kept.push(size),
        }
    }
    kept
}
