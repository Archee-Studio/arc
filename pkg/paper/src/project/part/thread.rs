mod bore;
mod draw;
mod name;
mod table;

use std::f64::consts::TAU;

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

use crate::ink::apart::BESIDE;
pub(crate) use crate::project::part::thread::bore::narrowed;
pub(crate) use crate::project::part::thread::draw::{Look, far_tips, gaps, in_gap, seen, spot_in_gap};
use crate::project::part::thread::name::{Name, ThreadSide, inside};

const MINOR: f64 = 1.082_531_755;
const TIP: f64 = 60.0;
const ABOVE: f64 = 0.01;
const SAME: f64 = 1e-4;

#[derive(Clone, Debug)]
pub(crate) struct Thread {
    pub(crate) path: String,
    pub(crate) label: String,
    pub(crate) hole: bool,
    pub(crate) length: f64,
    whole: f64,
    mouth: (f64, f64),
    poses: Vec<Pose>,
    pub(crate) major: f64,
    pub(crate) minor: f64,
    pub(crate) core: f64,
    pub(crate) pitch: f64,
    pub(crate) spans: Vec<(f64, f64)>,
    root_spans: Vec<(f64, f64)>,
    ring_spans: Vec<(f64, f64)>,
    tip: bool,
}

fn number(node: &Node, name: &str) -> Option<f64> {
    node.fact(name).and_then(Value::number).map(|q| q.base)
}

fn shown(value: f64) -> String {
    let value = Quantity::length((value * 100.0).round() / 100.0);
    value.shown().0.trim_end_matches(" mm").to_owned()
}

fn crest(pitch: f64) -> f64 {
    match pitch {
        small if small < 2.0 => 0.15,
        middle if middle < 6.0 => 0.25,
        large if large < 14.0 => 0.5,
        _ => 1.0,
    }
}

fn radius(outline: &Outline) -> f64 {
    outline
        .band()
        .map_or_else(|| outline.bounds().1.1, |(a, _)| a.1)
}

fn mouth(outline: &Outline, major: f64) -> (f64, f64) {
    let ((low, _), (high, _)) = outline.bounds();
    let Some((a, b)) = outline.band() else {
        return (low, high);
    };
    let inner = (major - a.1).max(0.0);
    let meets = |end: f64, at: f64| {
        outline.vertices.iter().any(|vertex| {
            (vertex.x - end).abs() < SAME && vertex.y > major + SAME && (at - end).abs() > SAME
        })
    };
    let from = if meets(low, a.0) { a.0 - inner } else { low };
    let to = if meets(high, b.0) { b.0 + inner } else { high };
    (from, to)
}

fn clamp_span(outline: &Outline, span: (f64, f64), target: f64) -> (f64, f64) {
    let (mut from, mut to) = span;
    for edge in outline.edges() {
        if edge.bulge.abs() >= SAME {
            continue;
        }
        if (edge.b.0 - edge.a.0).abs() < SAME || (edge.b.1 - edge.a.1).abs() < SAME {
            continue;
        }
        let (lo, hi) = if edge.a.0 < edge.b.0 {
            (edge.a, edge.b)
        } else {
            (edge.b, edge.a)
        };
        let (low_y, high_y) = (lo.1.min(hi.1), lo.1.max(hi.1));
        if target < low_y - SAME || target > high_y + SAME {
            continue;
        }
        let t = ((target - lo.1) / (hi.1 - lo.1)).clamp(0.0, 1.0);
        let hit = (hi.0 - lo.0).mul_add(t, lo.0);
        if lo.1 < hi.1
            && lo.0 <= span.0 + SAME
            && hi.0 > span.0
            && hit >= from - SAME
            && hit < to - SAME
        {
            from = from.max(hit);
        } else if lo.1 > hi.1
            && hi.0 >= span.1 - SAME
            && lo.0 < span.1
            && hit <= to + SAME
            && hit > from + SAME
        {
            to = to.min(hit);
        }
    }
    (from, to)
}

struct Wish<'d> {
    size: String,
    name: Option<Name>,
    wrong: Option<String>,
    length: Option<f64>,
    into: Option<f64>,
    solid: &'d Node,
    tip: bool,
}

fn asked(node: &Node) -> Option<Wish<'_>> {
    if node.solid {
        let hint = node.hint("cad", "thread")?;
        let own = hint.field("size").and_then(Value::text);
        let size = hint.text().or(own).unwrap_or("");
        let length = hint.field("length").and_then(Value::number);
        let (name, wrong) = match Name::read(size).map(|name| name.hinted(hint)) {
            Some(Ok(name)) => (Some(name), None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, None),
        };
        return Some(Wish {
            size: size.to_owned(),
            name,
            wrong,
            length: length.map(|q| q.base),
            into: None,
            solid: node,
            tip: node.cut,
        });
    }
    let (minor, pitch) = (number(node, "minor_d")?, number(node, "pitch")?);
    let text = |name: &str| node.fact(name).and_then(Value::text);
    let steep = |mark: &&str| Name::read(mark).is_some_and(|name| name.steep);
    let size = text("mark").filter(steep).or_else(|| text("size"))?;
    let name = Name::read(size);
    let steep = name.as_ref().filter(|name| name.steep);
    let wide = steep.map_or_else(|| MINOR.mul_add(pitch, minor), |name| name.wide);
    let solid = node.nodes.iter().find(|child| {
        child.solid
            && child.pieces.first().is_some_and(|piece| {
                matches!(piece.shape, Shape::Turn { .. })
                    && (2.0 * radius(piece.shape.outline()) - wide).abs() < 0.01
            })
    })?;
    Some(Wish {
        size: size.to_owned(),
        name: name.map(|name| name.declared(node)),
        wrong: None,
        length: number(node, "thread"),
        into: number(node, "into"),
        solid,
        tip: false,
    })
}

impl Wish<'_> {
    fn doubt(&self) -> Option<String> {
        let name = self.name.as_ref()?;
        if !name.checks_iso_class() {
            return None;
        }
        let class = name.class.as_deref()?;
        let hole = self.solid.cut;
        (inside(class) != Some(hole)).then(|| {
            let (which, good) = if hole { ("hole", "6H") } else { ("screw", "6g") };
            format!(
                "`{}`: {class} is not a tolerance class for the thread of a {which}; ISO 965-1 writes it like {good}",
                self.solid.path
            )
        })
    }

    fn thread(self, poses: &[Pose]) -> Result<Thread, String> {
        let path = &self.solid.path;
        if let Some(why) = &self.wrong {
            return Err(format!("the thread of `{path}` is not drawn: {why}"));
        }
        let Some(name) = &self.name else {
            return Err(format!(
                "the thread of `{path}` is not drawn: write thread = \"M10\", \"M10x1.5\", \"G1/2\", \"1/4-20 UNC\", \"1/2-14 NPT\", \"1/2-10 ACME\", \"Tr20x4\" or {{ size = \"M10\", pitch = 1.25 mm, class = \"6H\", hand = \"left\", starts = 2, length = 20 mm }}"
            ));
        };
        let (wide, steep) = (name.wide, name.steep);
        let Some(pitch) = name.pitch.or_else(|| name.coarse().map(|row| row.1)) else {
            return Err(format!(
                "the thread of `{path}` is not drawn: the coarse pitch of {} is not known here; write {{ size = \"{}\", pitch = 1 mm }}",
                self.size, self.size
            ));
        };
        let Some(Shape::Turn { outline, .. }) = self.solid.pieces.first().map(|piece| &piece.shape)
        else {
            return Err(format!(
                "the thread of `{path}` is not drawn: only a round solid carries a thread"
            ));
        };
        let d = 2.0 * radius(outline);
        let hole = self.solid.cut;
        let d1 = name.minor(pitch, ThreadSide::Internal);
        let drilled = if hole {
            if steep {
                let drill = wide - pitch;
                ((d - drill).abs() < 0.01).then_some(drill)
            } else {
                (d >= d1 - 0.10 && d <= 0.45f64.mul_add(-pitch, wide)).then_some(d)
            }
        } else {
            None
        };
        if drilled.is_none() && (d - wide).abs() > 0.01 {
            return Err(format!(
                "the thread of `{path}` is not drawn: {} needs d = {} mm here, and this is {} mm",
                self.size,
                shown(wide),
                shown(d)
            ));
        }
        let whole = outline.bounds().1.0;
        let length = self.length.map_or(whole, |length| length.min(whole));
        let mut spans = if hole {
            vec![(0.0, length)]
        } else {
            vec![(whole - length, whole)]
        };
        if let Some(into) = self.into {
            spans = vec![(0.0, length), (whole - into, whole)];
        }
        let mouth = if hole {
            mouth(outline, wide / 2.0)
        } else {
            (0.0, whole)
        };
        for (from, to) in &mut spans {
            (*from, *to) = (from.max(mouth.0), to.min(mouth.1));
        }
        let side = if hole {
            ThreadSide::Internal
        } else {
            ThreadSide::External
        };
        let root = name.minor(pitch, side);
        let minor = drilled.unwrap_or(root);
        let root_spans = if hole {
            spans.clone()
        } else {
            spans
                .iter()
                .map(|span| clamp_span(outline, *span, minor / 2.0))
                .collect()
        };
        let ring_spans = if hole {
            spans.clone()
        } else {
            spans
                .iter()
                .map(|span| clamp_span(outline, *span, wide / 2.0))
                .collect()
        };
        let drill = outline.edges().filter(|edge| {
            (edge.a.1 - edge.b.1).abs() < SAME && (edge.a.1 - minor / 2.0).abs() < 0.01
        });
        let drill = drill
            .map(|edge| edge.a.0.max(edge.b.0))
            .fold(whole, f64::min);
        let mut label = name.write(pitch);
        if hole && length < drill - SAME {
            label = format!(
                "{label}-{}/\u{2300}{}x{}",
                shown(length),
                shown(drilled.unwrap_or_else(|| name.drill(pitch))),
                shown(drill)
            );
        }
        Ok(Thread {
            path: path.clone(),
            label,
            hole,
            length,
            whole,
            mouth,
            poses: poses.to_vec(),
            major: wide / 2.0,
            minor: minor / 2.0,
            core: minor / 2.0,
            pitch,
            spans,
            root_spans,
            ring_spans,
            tip: self.tip,
        })
    }
}

impl Thread {
    pub(crate) fn spaced(&self, scale: f64) -> Self {
        let clear = (self.major - BESIDE / scale).max(0.5 * self.major);
        Self {
            core: self.minor.min(clear),
            ..self.clone()
        }
    }

    pub(crate) fn blind(&self, pose: &Pose, body: Option<&Body>) -> bool {
        let below = V3::new(self.whole + 2.0 * ABOVE, self.minor, 0.0);
        self.hole
            && self.length > self.whole - SAME
            && body.is_some_and(|body| body.contains(pose.apply(below)))
    }

    pub(crate) fn deep(&self) -> String {
        shown(self.length)
    }

    pub(crate) fn ends(&self) -> (f64, f64) {
        self.spans.last().copied().unwrap_or((0.0, self.length))
    }
}

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Thread>, wrong: &mut Vec<String>) {
    if let Some(wish) = asked(node) {
        let solid = wish.solid;
        let inner = if node.solid {
            vec![Pose::default()]
        } else {
            solid.poses.clone()
        };
        let piece = solid.pieces.first().map(|piece| piece.pose);
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| inner.iter().map(|next| pose.then(next)))
            .map(|pose| piece.map_or(pose, |piece| pose.then(&piece)))
            .collect();
        wrong.extend(wish.doubt());
        match wish.thread(&placed) {
            Ok(thread) => out.push(thread),
            Err(message) => wrong.push(message),
        }
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, out, wrong);
    }
}

pub(crate) fn read(root: &Node) -> (Vec<Thread>, Vec<String>) {
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    walk(root, &[Pose::default()], &mut out, &mut wrong);
    (out, wrong)
}

fn bored(leaf: &Leaf, thread: &Thread) -> Leaf {
    let mut shape = leaf.shape.clone();
    if let Shape::Turn { outline, .. } = &mut shape {
        let ((low, _), (high, _)) = outline.bounds();
        let deep = thread.major - thread.minor;
        for vertex in &mut outline.vertices {
            if (vertex.y - thread.major).abs() < SAME {
                vertex.y = thread.minor;
                if thread.mouth.0 > low + SAME && (vertex.x - thread.mouth.0).abs() < SAME {
                    vertex.x += deep;
                } else if thread.mouth.1 < high - SAME && (vertex.x - thread.mouth.1).abs() < SAME {
                    vertex.x -= deep;
                }
            }
        }
    }
    let next = Leaf::new(leaf.path.clone(), shape, leaf.pose);
    if leaf.cut { next.hole() } else { next }
}

fn filled(bodies: &[Body], thread: &Thread, pose: &Pose) -> Vec<(f64, f64)> {
    let from = pose.apply(V3::Y * (thread.minor + SAME));
    let others = bodies
        .iter()
        .filter(|body| body.leaves.iter().all(|leaf| leaf.path != thread.path));
    let spans = others.flat_map(|body| body.spans(from, pose.x));
    let mut spans: Vec<(f64, f64)> = spans
        .map(|(a, b)| (a.max(0.0), b.min(thread.whole)))
        .filter(|(a, b)| b - a > ABOVE)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

fn bare(bodies: &[Body], thread: &Thread, from: V3, along: V3) -> Vec<(f64, f64)> {
    let mut hosts = bodies
        .iter()
        .filter(|body| body.leaves.iter().any(|leaf| leaf.path == thread.path))
        .peekable();
    if hosts.peek().is_none() {
        return Vec::new();
    }
    let mut walls: Vec<(f64, f64)> = hosts.flat_map(|body| body.spans(from, along)).collect();
    walls.sort_by(|a, b| a.0.total_cmp(&b.0));
    let end = thread.whole + 1.0;
    let mut out = Vec::new();
    let mut at = -1.0;
    for (a, b) in walls {
        if a.min(end) - at > ABOVE {
            out.push((at, a.min(end)));
        }
        at = f64::max(at, b);
    }
    if end - at > ABOVE {
        out.push((at, end));
    }
    out
}

fn free(span: (f64, f64), filled: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut from = span.0;
    for (a, b) in filled {
        if a.min(span.1) - from > ABOVE {
            out.push((from, a.min(span.1)));
        }
        from = from.max(*b);
    }
    if span.1 - from > ABOVE {
        out.push((from, span.1));
    }
    out
}

#[must_use]
pub(crate) fn shaped(bodies: &[Body], threads: &[Thread]) -> Vec<Body> {
    let mut out = bodies.to_vec();
    for body in &mut out {
        let mut tips = Vec::new();
        let solid = body.clone();
        for leaf in &mut body.leaves {
            let own = |thread: &&Thread| thread.hole && thread.path == leaf.path;
            let Some(thread) = threads.iter().find(own) else {
                continue;
            };
            for (a, b) in filled(bodies, thread, &leaf.pose) {
                let outline =
                    Outline::polygon(&[(a, 0.0), (b, 0.0), (b, thread.major), (a, thread.major)]);
                let shape = Shape::Turn {
                    outline,
                    sweep: TAU,
                };
                tips.push(Leaf::new(leaf.path.clone(), shape, leaf.pose).hole());
            }
            let end = leaf.shape.outline().bounds().1.0;
            *leaf = bored(leaf, thread);
            let below = leaf.pose.apply(V3::X * (end + ABOVE));
            if thread.tip && leaf.cut && solid.contains(below) {
                let deep = thread.minor / TIP.to_radians().tan();
                let outline =
                    Outline::polygon(&[(end, 0.0), (end + deep, 0.0), (end, thread.minor)]);
                let shape = Shape::Turn {
                    outline,
                    sweep: TAU,
                };
                tips.push(Leaf::new(leaf.path.clone(), shape, leaf.pose).hole());
            }
        }
        body.leaves.extend(tips);
    }
    out
}
