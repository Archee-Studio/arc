use arc_machine::{Node, Trace, Value, trace, traces};
use arc_machine::nearest;
use arc_kernel::solid::{Outline, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::layout::marks::form::Form;
use crate::layout::marks::place::Frame;
use crate::layout::signs::Site;

pub(crate) const THIN: f64 = 1e-4;
const FEW: usize = 8;
const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Feature {
    Spot(P2),
    Line(P2, P2),
    Ring { at: P2, r: f64 },
    Bar { a: P2, b: P2, r: f64 },
}

impl Feature {
    pub(crate) fn middle(&self) -> P2 {
        match *self {
            Self::Spot(at) | Self::Ring { at, .. } => at,
            Self::Line(a, b) | Self::Bar { a, b, .. } => a.mix(b, 0.5),
        }
    }
}

pub(crate) struct Seen<'d> {
    pub(crate) root: &'d Node,
    pub(crate) frame: Frame,
    pub(crate) form: &'d Form,
    pub(crate) home: &'d str,
}

struct Place<'d> {
    node: &'d Node,
    poses: Vec<Pose>,
    rest: String,
}

fn solids(node: &Node) -> Vec<&Node> {
    node.walk().filter(|node| node.solid).collect()
}

pub(crate) fn few(names: &[String]) -> String {
    let shown = names.iter().take(FEW).cloned().collect::<Vec<_>>();
    match names.len().saturating_sub(FEW) {
        0 => shown.join(", "),
        more => format!("{}, or one of {more} more", shown.join(", ")),
    }
}

fn items(node: &Node) -> &[Value] {
    match node.fact("outline") {
        Some(Value::List(items)) => items,
        _ => &[],
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TurnKind {
    Cut,
    Solid,
}

fn turn_radius(outline: &Outline, kind: TurnKind) -> f64 {
    let (_, high) = outline.bounds();
    let mut best: Option<(f64, f64)> = None;
    for edge in outline.edges() {
        if edge.round().is_some() {
            continue;
        }
        let (a, b) = (edge.at(0.0), edge.at(1.0));
        let len = (b.0 - a.0).abs();
        let r = f64::midpoint(a.1, b.1);
        if (a.1 - b.1).abs() > 1e-6 || r <= 1e-6 || len <= 1e-6 {
            continue;
        }
        let better = match best {
            None => true,
            Some((best_len, best_r)) => {
                len > best_len + 1e-6
                    || ((len - best_len).abs() <= 1e-6
                        && if kind == TurnKind::Cut {
                            r < best_r
                        } else {
                            r > best_r
                        })
            }
        };
        if better {
            best = Some((len, r));
        }
    }
    best.map_or(high.1, |(_, r)| r)
}

fn walk<'d>(root: &'d Node, name: &str) -> Option<Place<'d>> {
    let (mut node, mut poses) = (root, vec![Pose::default()]);
    let parts: Vec<&str> = name.split('.').collect();
    let mut used = 0;
    for part in &parts {
        let (word, copy) = part.split_once('#').unwrap_or((part, ""));
        let Some(next) = node.nodes.iter().find(|child| child.name == word) else {
            break;
        };
        let own = match copy.parse::<usize>() {
            Ok(copy) => std::slice::from_ref(next.poses.get(copy.checked_sub(1)?)?),
            Err(_) => &next.poses,
        };
        let placed = poses.iter();
        poses = placed
            .flat_map(|pose| own.iter().map(|inner| pose.then(inner)))
            .collect();
        node = next;
        used += 1;
    }
    (used > 0).then(|| Place {
        node,
        poses,
        rest: parts.get(used..).unwrap_or_default().join("."),
    })
}

fn lane(items: &[Value]) -> Option<((f64, f64), f64)> {
    let [first, last] = <[String; 2]>::try_from(traces(items)).ok()?;
    let disc = |name: &str, after: &str| match trace(items, &format!("{name}.{after}"))? {
        Trace::Disc { at, r } => Some((at, r)),
        _ => None,
    };
    let one = disc(&first, "round")?;
    let two = disc(&last, "round")?;
    let near = (one.0.0 - two.0.0).hypot(one.0.1 - two.0.1) < 1e-6;
    near.then(|| (one.0, f64::midpoint(one.1, two.1)))
}

impl Seen<'_> {
    fn known(&self) -> Vec<String> {
        let own = self.root.nodes.iter().map(|node| node.name.clone());
        let pieces = solids(self.root)
            .into_iter()
            .flat_map(|node| traces(items(node)));
        let sides = SIDES.iter().map(|side| (*side).to_owned());
        own.chain(pieces).chain(sides).collect()
    }

    pub(crate) fn called(&self, at: P2, r: Option<f64>) -> String {
        for name in self.known() {
            let found = self.find(&name).unwrap_or_default();
            let many = found.len() > 1;
            for (index, feature) in found.iter().enumerate() {
                let here = match (*feature, r) {
                    (Feature::Ring { at: hub, r: own }, Some(r)) => {
                        hub.to(at) < 0.05 && (own - r).abs() < 0.05
                    }
                    (Feature::Line(a, b), None) => {
                        let way = a.way(b);
                        let off = P2::new(at.x - a.x, at.y - a.y);
                        off.dot(way.left()).abs() < 0.05 && a.mix(b, 0.5).to(at) < a.to(b)
                    }
                    _ => false,
                };
                if here {
                    return if many {
                        format!("{name}#{}", index + 1)
                    } else {
                        name
                    };
                }
            }
        }
        let what = r.map_or_else(|| "the edge".to_owned(), |r| format!("the R{r:.2} curve"));
        format!("{what} at {:.2}, {:.2}", at.x, at.y)
    }

    fn lost(&self, name: &str) -> String {
        let known = self.known();
        let word = name.rsplit('.').next().unwrap_or(name);
        if known.iter().any(|known| known == word) {
            return format!("`{name}` has no straight part left between its curves in this view");
        }
        let near = nearest(word, known.iter().map(String::as_str));
        near.map_or_else(
            || format!("nothing is called `{name}`; use {}", few(&known)),
            |near| format!("nothing is called `{name}`; did you mean `{near}`?"),
        )
    }

    fn edge(&self, name: &str) -> Option<Feature> {
        let area = self.form.area?;
        let (low, high) = (area.low, area.high);
        let (a, b, way) = match name {
            "left" => (low, P2::new(low.x, high.y), P2::new(-1.0, 0.0)),
            "right" => (P2::new(high.x, low.y), high, P2::new(1.0, 0.0)),
            "top" => (P2::new(low.x, high.y), high, P2::new(0.0, 1.0)),
            "bottom" => (low, P2::new(high.x, low.y), P2::new(0.0, -1.0)),
            _ => return None,
        };
        let held: Vec<P2> = self
            .form
            .tips(way)
            .into_iter()
            .filter(|p| (p.dot(way) - a.dot(way)).abs() < 0.02)
            .collect();
        let (a, b) = Box2::around(held).map_or((a, b), |area| (area.low, area.high));
        Some(Feature::Line(a, b))
    }

    fn whole(&self, node: &Node, pose: &Pose) -> Option<Feature> {
        let piece = node.pieces.first()?;
        let pose = pose.then(&piece.pose);
        let (low, high) = piece.shape.outline().bounds();
        let flat = |p: V3| self.frame.flat(pose.apply(p));
        let along = pose.x.dot(self.frame.camera.toward).abs();
        match &piece.shape {
            Shape::Turn { outline, .. } => {
                let kind = if node.cut {
                    TurnKind::Cut
                } else {
                    TurnKind::Solid
                };
                let r = turn_radius(outline, kind);
                if along > 1.0 - 1e-9 {
                    Some(Feature::Ring {
                        at: flat(V3::default()),
                        r,
                    })
                } else {
                    Some(Feature::Bar {
                        a: flat(V3::X * low.0),
                        b: flat(V3::X * high.0),
                        r,
                    })
                }
            }
            Shape::Extrude { length, .. } => {
                if let [name] = traces(items(node)).as_slice()
                    && let Some(Trace::Disc { .. }) = trace(items(node), name)
                {
                    return self.piece(node, &pose, name);
                }
                if let Some((at, r)) = lane(items(node)) {
                    let at = flat(V3::new(0.0, at.0, at.1));
                    return Some(Feature::Ring { at, r });
                }
                let middle = V3::new(
                    length / 2.0,
                    f64::midpoint(low.0, high.0),
                    f64::midpoint(low.1, high.1),
                );
                Some(Feature::Spot(flat(middle)))
            }
            Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
                Some(Feature::Spot(flat(piece.shape.bounds().middle())))
            }
        }
    }

    fn piece(&self, node: &Node, pose: &Pose, name: &str) -> Option<Feature> {
        let turned = node.pieces.first()?;
        let turned = matches!(turned.shape, Shape::Turn { .. });
        let along = pose.x.dot(self.frame.camera.toward).abs();
        if turned && along > 1e-6 {
            return None;
        }
        let side = pose.x.cross(self.frame.camera.toward).unit();
        let flat = |p: (f64, f64)| {
            let p = if turned {
                pose.apply(V3::X * p.0) + side * -p.1
            } else {
                pose.apply(V3::new(0.0, p.0, p.1))
            };
            self.frame.flat(p)
        };
        let found = trace(items(node), name)?;
        if let (Trace::Spot((x, r)), true) = (&found, turned) {
            let at = |x: f64| self.frame.flat(pose.apply(V3::X * x));
            return Some(Feature::Bar {
                a: at(x - THIN),
                b: at(x + THIN),
                r: *r,
            });
        }
        Some(match found {
            Trace::Spot(p) => Feature::Spot(flat(p)),
            Trace::Line(a, b) => Feature::Line(flat(a), flat(b)),
            Trace::Disc { at, r } => Feature::Ring { at: flat(at), r },
        })
    }

    fn face(&self, node: &Node, pose: &Pose, name: &str) -> Option<Feature> {
        let flat = |p: V3| self.frame.flat(p);
        match Site::new(node, pose, name)? {
            Site::Ring { pose, a, b, .. } => {
                let along = pose.x.dot(self.frame.camera.toward).abs();
                if along > 1.0 - 1e-9 {
                    let at = flat(pose.apply(V3::X * a.0));
                    return Some(Feature::Ring {
                        at,
                        r: a.1.max(b.1),
                    });
                }
                let side = pose.x.cross(self.frame.camera.toward).unit();
                let spot =
                    |(x, r): (f64, f64), by: f64| flat(pose.apply(V3::X * x) + side * (r * by));
                if (a.0 - b.0).abs() < 1e-9 {
                    let r = if a.1 > b.1 { a } else { b };
                    return Some(Feature::Line(spot(r, -1.0), spot(r, 1.0)));
                }
                Some(Feature::Line(spot(a, 1.0), spot(b, 1.0)))
            }
            Site::Flat { corners, normal } => {
                if normal.dot(self.frame.camera.toward).abs() > 1e-6 {
                    return None;
                }
                let flat: Vec<P2> = corners.into_iter().map(flat).collect();
                let first = flat.first().copied()?;
                let last = flat
                    .iter()
                    .copied()
                    .reduce(|a, b| if first.to(b) > first.to(a) { b } else { a })?;
                Some(Feature::Line(first, last))
            }
        }
    }

    fn one(&self, node: &Node, pose: &Pose, name: &str) -> Option<Feature> {
        if name.is_empty() {
            let (mut node, mut pose) = (node, *pose);
            while node.pieces.is_empty() {
                node = node.nodes.first()?;
                pose = pose.then(node.poses.first()?);
            }
            return self.whole(node, &pose);
        }
        let own = node.pieces.first().map(|piece| pose.then(&piece.pose));
        let direct = own
            .and_then(|own| self.piece(node, &own, name))
            .or_else(|| self.face(node, pose, name));
        if direct.is_some() {
            return direct;
        }
        if node.pieces.is_empty() {
            let inside = node.nodes.iter().find_map(|child| {
                let pose = pose.then(child.poses.first()?);
                self.one(child, &pose, name)
            });
            if inside.is_some() {
                return inside;
            }
        }
        let (inner, end) = name.rsplit_once('.').unwrap_or(("", name));
        let found = self.one(node, pose, inner)?;
        match (found, end) {
            (Feature::Ring { at, r }, "left") => Some(Feature::Spot(at.shift(-r, 0.0))),
            (Feature::Ring { at, r }, "right") => Some(Feature::Spot(at.shift(r, 0.0))),
            (Feature::Ring { at, r }, "top") => Some(Feature::Spot(at.shift(0.0, r))),
            (Feature::Ring { at, r }, "bottom") => Some(Feature::Spot(at.shift(0.0, -r))),
            (Feature::Line(a, _), "start") => Some(Feature::Spot(a)),
            (Feature::Line(_, b), "end") => Some(Feature::Spot(b)),
            _ => None,
        }
    }

    pub(crate) fn find(&self, name: &str) -> Result<Vec<Feature>, String> {
        if self.home.is_empty() {
            return self.seek(name);
        }
        let inner = self.seek(&format!("{}.{name}", self.home));
        inner.or_else(|wrong| self.seek(name).or(Err(wrong)))
    }

    fn seek(&self, name: &str) -> Result<Vec<Feature>, String> {
        if let Some(place) = walk(self.root, name) {
            let found: Option<Vec<Feature>> = place
                .poses
                .iter()
                .map(|pose| self.one(place.node, pose, &place.rest))
                .collect();
            return found.ok_or_else(|| self.lost(name));
        }
        if let Some(edge) = self.edge(name) {
            return Ok(vec![edge]);
        }
        let mut found = Vec::new();
        for node in solids(self.root) {
            let path = node.path.strip_prefix(self.root.path.as_str());
            let Some(place) = path.and_then(|path| walk(self.root, path.trim_start_matches('.')))
            else {
                continue;
            };
            if items(node).is_empty() {
                continue;
            }
            let poses = place.poses.iter();
            let own: Option<Vec<Feature>> = poses
                .map(|pose| {
                    let piece = node.pieces.first()?;
                    let own = pose.then(&piece.pose);
                    self.piece(node, &own, name)
                        .or_else(|| self.one(node, pose, name))
                })
                .collect();
            if let Some(own) = own.filter(|own| !own.is_empty()) {
                found.push((node.name.clone(), own));
            }
        }
        match found.len() {
            0 => Err(self.lost(name)),
            1 => Ok(found.swap_remove(0).1),
            _ => {
                let names: Vec<String> = found
                    .iter()
                    .map(|(node, _)| format!("{node}.{name}"))
                    .collect();
                Err(format!(
                    "`{name}` is in more than one shape; use {}",
                    names.join(" or ")
                ))
            }
        }
    }
}
