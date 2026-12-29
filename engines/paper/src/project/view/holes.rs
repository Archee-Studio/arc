use crate::lower::{Node, Value};
use arc_kernel::solid::{Box3, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::part::thread;
pub(crate) use crate::project::part::thread::Thread;
use crate::project::view::camera::Camera;

const CLOSE: f64 = 1e-3;

#[derive(Clone, Debug)]
pub(crate) struct Hole {
    pub(crate) name: String,
    pub(crate) size: String,
    pub(crate) at: P2,
    pub(crate) pose: Pose,
    pub(crate) r: f64,
}

struct Bore {
    at: P2,
    pose: Pose,
    sizes: Vec<(f64, String)>,
}

struct Look<'l> {
    camera: Camera,
    threads: &'l [Thread],
    thru: bool,
    bores: Vec<Bore>,
    body: Vec<P2>,
    solids: Vec<Box3>,
}

pub(crate) fn plain(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

impl Look<'_> {
    fn thread(&self, node: &Node) -> Option<&Thread> {
        self.threads.iter().find(|thread| {
            let rest = node.path.strip_prefix(&thread.path);
            thread.hole && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    }

    fn sizes(&self, node: &Node, shape: &Shape) -> Vec<(f64, String)> {
        let mut out: Vec<(f64, String)> = Vec::new();
        if let Some(thread) = self.thread(node) {
            out.push((thread.major, thread.label.clone()));
        }
        for edge in shape.outline().edges() {
            let (low, high) = (edge.a.1.min(edge.b.1), edge.a.1.max(edge.b.1));
            if (edge.a.0 - edge.b.0).abs() < CLOSE || low < CLOSE {
                continue;
            }
            let word = if high - low < CLOSE { "" } else { "cone " };
            let threaded = out.first().is_some_and(|first| high < first.0 + CLOSE);
            if !(threaded && self.thread(node).is_some()) {
                out.push((high, format!("{word}\u{2300}{}", plain(2.0 * high))));
            }
        }
        out
    }

    fn spans_host(&self, cut_box: &Box3, at: V3) -> bool {
        let flat = self.camera.flat(at);
        let mut host: Option<(f64, f64)> = None;
        for solid in &self.solids {
            let (mut low_x, mut high_x) = (f64::MAX, f64::MIN);
            let (mut low_y, mut high_y) = (f64::MAX, f64::MIN);
            let (mut low_d, mut high_d) = (f64::MAX, f64::MIN);
            for corner in solid.corners() {
                let p = self.camera.flat(corner);
                low_x = low_x.min(p.x);
                high_x = high_x.max(p.x);
                low_y = low_y.min(p.y);
                high_y = high_y.max(p.y);
                let d = corner.dot(self.camera.toward);
                low_d = low_d.min(d);
                high_d = high_d.max(d);
            }
            if flat.x >= low_x - CLOSE
                && flat.x <= high_x + CLOSE
                && flat.y >= low_y - CLOSE
                && flat.y <= high_y + CLOSE
            {
                host = Some(host.map_or((low_d, high_d), |(a, b)| (a.min(low_d), b.max(high_d))));
            }
        }
        let Some((host_low, host_high)) = host else {
            return false;
        };
        if host_high - host_low < CLOSE {
            return false;
        }
        let (mut cut_low, mut cut_high) = (f64::MAX, f64::MIN);
        for corner in cut_box.corners() {
            let d = corner.dot(self.camera.toward);
            cut_low = cut_low.min(d);
            cut_high = cut_high.max(d);
        }
        cut_low <= host_low + CLOSE && cut_high >= host_high - CLOSE
    }

    fn bore(&mut self, node: &Node, shape: &Shape, pose: Pose, cut_box: Box3) {
        if pose.x.dot(self.camera.toward).abs() < 1.0 - 1e-6 {
            return;
        }
        let mut sizes = self.sizes(node, shape);
        if sizes.is_empty() {
            return;
        }
        if self.thru && self.spans_host(&cut_box, pose.at) {
            for (_, text) in &mut sizes {
                if !text.starts_with("cone ") && !text.ends_with(" THRU") {
                    text.push_str(" THRU");
                }
            }
        }
        let at = self.camera.flat(pose.at);
        match self.bores.iter_mut().find(|bore| bore.at.to(at) < CLOSE) {
            Some(bore) => bore.sizes.extend(sizes),
            None => self.bores.push(Bore { at, pose, sizes }),
        }
    }

    fn walk(&mut self, node: &Node, pose: &Pose) {
        for piece in &node.pieces {
            let pose = pose.then(&piece.pose);
            let boxed = piece.shape.bounds().moved(&pose);
            if !(node.cut || piece.cut) {
                let corners = boxed.corners();
                let seen = corners.map(|p| self.camera.flat(p));
                self.body.extend(seen);
                self.solids.push(boxed);
            } else if matches!(piece.shape, Shape::Turn { .. }) {
                self.bore(node, &piece.shape, pose, boxed);
            }
        }
        for child in &node.nodes {
            for inner in &child.poses {
                self.walk(child, &pose.then(inner));
            }
        }
    }
}

impl Bore {
    fn told(&mut self) -> (f64, String) {
        self.sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.sizes.dedup_by(|a, b| a.1 == b.1);
        let texts: Vec<&str> = self.sizes.iter().map(|size| size.1.as_str()).collect();
        let widest = self.sizes.last().map_or(0.0, |size| size.0);
        (widest, texts.join(", "))
    }
}

fn taken(root: &Node) -> Vec<&str> {
    let marks = root.walk().filter_map(|node| node.hint("cad", "marks"));
    let each = marks.flat_map(|value| match value {
        Value::List(items) => items.as_slice(),
        one => std::slice::from_ref(one),
    });
    each.filter_map(|mark| mark.field("datum")?.text())
        .collect()
}

fn letters(index: usize) -> String {
    let own = |index: usize| ('A'..='Z').nth(index % 26).unwrap_or('Z');
    match index / 26 {
        0 => own(index).to_string(),
        more => format!("{}{}", own(more - 1), own(index)),
    }
}

fn tables(root: &Node) -> &[Value] {
    match root.hint("cad", "tables") {
        Some(Value::List(tables)) => tables.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    }
}

fn chart(
    root: &Node,
    camera: Camera,
    threads: &[Thread],
    free: &mut impl Iterator<Item = String>,
) -> Vec<Hole> {
    let mut look = Look {
        camera,
        threads,
        thru: root.hint("cad", "thru").and_then(Value::flag) == Some(true),
        bores: Vec::new(),
        body: Vec::new(),
        solids: Vec::new(),
    };
    look.walk(root, &Pose::default());
    let zero = Box2::around(look.body).map_or_else(P2::default, |area| area.low);
    let mut all: Vec<(f64, String, P2, Pose)> = look
        .bores
        .iter_mut()
        .map(|bore| {
            let (r, size) = bore.told();
            let at = P2::new(bore.at.x - zero.x, bore.at.y - zero.y);
            (r, size, at, bore.pose)
        })
        .collect();
    all.sort_by(|a, b| {
        let size = b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1));
        let place = a.2.x.total_cmp(&b.2.x).then(a.2.y.total_cmp(&b.2.y));
        size.then(place)
    });
    let mut out: Vec<Hole> = Vec::new();
    let mut number = 0;
    let mut letter = String::new();
    for (r, size, at, pose) in all {
        match out.last() {
            Some(last) if last.size == size => number += 1,
            _ => {
                letter = free.next().unwrap_or_default();
                number = 1;
            }
        }
        out.push(Hole {
            name: format!("{letter}{number}"),
            size,
            at,
            pose,
            r,
        });
    }
    out
}

pub(crate) fn charts(root: &Node, wrong: &mut Vec<String>) -> Vec<Vec<Hole>> {
    let (threads, _) = thread::read(root);
    let taken = taken(root);
    let mut free = (0..700)
        .map(letters)
        .filter(|letter| !taken.contains(&letter.as_str()));
    let mut out = Vec::new();
    for value in tables(root).iter().filter_map(|table| table.field("holes")) {
        let view = value.text().unwrap_or("top");
        let camera = Camera::named(view).filter(|camera| {
            let square = |axis: V3| camera.toward.dot(axis).abs() > 1.0 - 1e-6;
            [V3::X, V3::Y, V3::Z].into_iter().any(square)
        });
        let Some(camera) = camera else {
            wrong.push(format!(
                "cad.tables: holes takes the view that shows them round, such as \"top\", not `{view}`"
            ));
            out.push(Vec::new());
            continue;
        };
        let holes = chart(root, camera, &threads, &mut free);
        if holes.is_empty() {
            wrong.push(format!("cad.tables: no round hole faces the {view} view"));
        }
        out.push(holes);
    }
    out
}
