use std::fmt::Write as _;

use arc_cad::{Camera, P2};
use arc_solid::V3;

use super::carve::{Act, Plan, Prism};
use super::grid::Grid;
use super::trace::{TIE, part, plane};
use crate::holes::{Hole, Seat, holes};
use crate::prism::{boxed, named};
use crate::proof::{Guess, Shot};
use crate::ring::{Area, Hand, Ring};
use crate::view::Layout;
use crate::write::{Listed, Pen, list, wrapped};

#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    axes: [usize; 3],
    signs: [f64; 3],
    by: V3,
}

pub(super) fn lift(axis: usize, p: P2, depth: f64) -> V3 {
    match axis {
        0 => V3::new(depth, p.x, p.y),
        1 => V3::new(p.x, depth, p.y),
        _ => V3::new(p.x, p.y, depth),
    }
}

impl Frame {
    fn all(base: usize) -> Vec<Self> {
        let (p, q) = plane(base);
        let mut out = Vec::new();
        for axes in [[base, p, q], [base, q, p]] {
            for mask in 0..8_u8 {
                let sign = |bit: u8| if mask & bit == 0 { 1.0 } else { -1.0 };
                let frame = Self {
                    axes,
                    signs: [sign(1), sign(2), sign(4)],
                    by: V3::default(),
                };
                let [x, y, z] = [V3::X, V3::Y, V3::Z].map(|way| frame.turn(way));
                if x.cross(y).dot(z) > 0.0 {
                    out.push(frame);
                }
            }
        }
        out
    }

    pub(super) fn turns() -> Vec<Self> {
        (0..3).flat_map(Self::all).collect()
    }

    pub(super) fn turn(&self, v: V3) -> V3 {
        let [a, b, c] = self.axes;
        let [i, j, k] = self.signs;
        V3::new(i * part(v, a), j * part(v, b), k * part(v, c))
    }

    pub(super) fn go(&self, p: V3) -> V3 {
        self.turn(p) + self.by
    }

    pub(super) fn camera(&self, camera: &Camera) -> Camera {
        Camera {
            right: self.turn(camera.right),
            up: self.turn(camera.up),
            toward: self.turn(camera.toward),
        }
    }

    fn best(base: usize, cameras: &[Option<Camera>]) -> Option<Self> {
        Self::all(base).into_iter().max_by_key(|frame| {
            let seen = cameras.iter().flatten();
            let rank = |camera: &Camera| match named(&frame.camera(camera)) {
                Some("front" | "top" | "right") => 5,
                Some("left") => 4,
                Some(_) => 2,
                None => 0,
            };
            seen.map(rank).sum::<usize>()
        })
    }
}

struct Block {
    ring: Ring,
    way: usize,
    from: f64,
    to: f64,
    cut: bool,
}

impl Block {
    fn new(prism: &Prism, grid: &Grid, frame: &Frame) -> Option<Self> {
        let levels = grid.line(prism.axis);
        let (low, high) = (*levels.get(prism.from)?, *levels.get(prism.to + 1)?);
        let way = frame.axes.iter().position(|axis| *axis == prism.axis)?;
        let go = |p: P2| {
            let p = frame.go(lift(prism.axis, p, low));
            super::trace::flat(p, way)
        };
        let (o, u, v) = (
            go(P2::new(0.0, 0.0)),
            go(P2::new(1.0, 0.0)),
            go(P2::new(0.0, 1.0)),
        );
        let turn = (u.x - o.x).mul_add(v.y - o.y, -((u.y - o.y) * (v.x - o.x)));
        let hand = if turn > 0.0 { Hand::Same } else { Hand::Mirror };
        let ends =
            [low, high].map(|depth| part(frame.go(lift(prism.axis, P2::default(), depth)), way));
        let [a, b] = ends;
        Some(Self {
            ring: prism.ring.mapped(&go, hand),
            way,
            from: a.min(b),
            to: a.max(b),
            cut: prism.cut,
        })
    }
}

struct Host {
    name: String,
    start: P2,
    along: P2,
    level: f64,
}

struct Desk<'d> {
    pen: &'d Pen,
    own: Ring,
    listed: Option<Listed>,
    length: f64,
    text: String,
    solids: usize,
    count: [usize; 6],
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TIE
}

impl Desk<'_> {
    fn line(&mut self, text: &str) {
        if writeln!(self.text, "  {text}").is_err() {
            self.text.clear();
        }
    }

    fn name(&mut self, slot: usize) -> String {
        let word = ["pocket", "window", "recess", "notch", "boss", "rib"]
            .get(slot)
            .copied()
            .unwrap_or("piece");
        let count = self.count.get_mut(slot).map_or(0, |count| {
            *count += 1;
            *count
        });
        if count > 1 {
            format!("{word}{count}")
        } else {
            word.to_owned()
        }
    }

    fn hosts(&self, way: P2) -> Vec<Host> {
        let Some(listed) = &self.listed else {
            return Vec::new();
        };
        let rows = self.own.paths.iter().enumerate();
        rows.filter_map(|(index, path)| {
            let arc_cad::Path2::Line(a, b) = path else {
                return None;
            };
            let run = a.way(*b);
            let facing = P2::new(run.y, -run.x).dot(way);
            let (side, start) = listed.sides.get(&index)?;
            (facing > 1.0 - 1e-6).then(|| Host {
                name: format!("side{side}"),
                start: *start,
                along: run,
                level: way.dot(*a),
            })
        })
        .collect()
    }

    fn shape(&self, ring: &Ring, depth: &str, act: Act) -> (String, P2) {
        let pen = self.pen;
        let cut = if act == Act::Cut { "cut = true, " } else { "" };
        if let Some((at, r)) = ring.disc() {
            let d = pen.across(2.0 * r);
            let text = if cut.is_empty() {
                format!("cylinder {{ d = {d}, length = {depth} }}")
            } else {
                format!("hole {{ d = {d}, depth = {depth} }}")
            };
            return (text, at);
        }
        if let Some((area, round)) = boxed(ring) {
            let round = if round > 0.0 {
                format!(", round = {}", pen.size(round))
            } else {
                String::new()
            };
            let text = format!(
                "block {{ {cut}length = {depth}, width = {}, height = {}{round} }}",
                pen.size(area.wide()),
                pen.size(area.high())
            );
            return (text, area.middle());
        }
        let low = ring.extent().map_or_else(P2::default, |own| own.low);
        let moved = ring.mapped(&|p| p.shift(-low.x, -low.y), Hand::Same);
        let items = list(&moved, pen).items;
        let text = format!(
            "extrude {{ {cut}length = {depth}, outline = {} }}",
            wrapped(&items)
        );
        (text, low)
    }

    fn place(&self, at: P2, lift: f64) -> String {
        let mut fields = Vec::new();
        for (word, value) in [("at", at.x), ("across", at.y), ("lift", lift)] {
            if value.abs() > TIE {
                fields.push(format!("{word} = {}", self.pen.size(value)));
            }
        }
        if fields.is_empty() {
            String::new()
        } else {
            format!(" {{ {} }}", fields.join(", "))
        }
    }

    fn along(&mut self, block: &Block, word: usize) {
        let depth = block.to - block.from;
        let depth = if near(depth, self.length) {
            "thickness".to_owned()
        } else {
            self.pen.size(depth)
        };
        let name = self.name(word);
        if let Some((at, _)) = block.ring.disc()
            && !block.cut
            && near(block.from, self.length)
        {
            let (shape, _) = self.shape(&block.ring, &depth, Act::Add);
            let place = self.place(at, 0.0);
            self.line(&format!("{name} = {shape}"));
            self.line(&format!("join {name} on body.end{place}"));
            return;
        }
        let cut = if block.cut { "cut = true, " } else { "" };
        let items = list(&block.ring, self.pen).items;
        self.line(&format!(
            "{name} = extrude {{ {cut}length = {depth}, outline = {} }}",
            wrapped(&items)
        ));
        let place = self.place(P2::new(block.from, 0.0), 0.0);
        self.line(&format!("join {name} on body{place}"));
    }

    fn across(&mut self, block: &Block, word: usize) -> Option<()> {
        let mut best: Option<(f64, Host, f64)> = None;
        for sign in [1.0, -1.0] {
            let way = if block.way == 1 {
                P2::new(sign, 0.0)
            } else {
                P2::new(0.0, sign)
            };
            let ends = [block.from * sign, block.to * sign];
            let [a, b] = ends;
            let start = if block.cut { a.max(b) } else { a.min(b) };
            for host in self.hosts(way) {
                let off = start - host.level;
                let cost = off.abs() + if sign < 0.0 { 1e-6 } else { 0.0 };
                if best.as_ref().is_none_or(|old| cost < old.0 - 1e-9) {
                    best = Some((cost, host, off));
                }
            }
        }
        let (_, host, off) = best?;
        let way = block.way;
        let go = |p: P2| {
            let full = lift(way, p, 0.0);
            let spot = P2::new(full.y - host.start.x, full.z - host.start.y);
            let spot = if way == 1 {
                P2::new(0.0, spot.y)
            } else {
                P2::new(spot.x, 0.0)
            };
            P2::new(full.x, host.along.dot(spot))
        };
        let sign = if way == 1 { host.along.y } else { host.along.x };
        let hand = if sign > 0.0 { Hand::Same } else { Hand::Mirror };
        let ring = block.ring.mapped(&go, hand);
        let depth = self.pen.size(block.to - block.from);
        let (shape, at) = self.shape(&ring, &depth, if block.cut { Act::Cut } else { Act::Add });
        let name = self.name(word);
        let place = self.place(at, off);
        let word = if block.cut { "in" } else { "on" };
        self.line(&format!("{name} = {shape}"));
        self.line(&format!("join {name} {word} body.{}{place}", host.name));
        Some(())
    }

    fn seat(&self, block: &Block) -> Option<Hole> {
        if !block.cut {
            return None;
        }
        let (at, r) = block.ring.disc()?;
        if block.way == 0 {
            let open = near(block.from, 0.0) || near(block.to, self.length);
            return open.then(|| Hole {
                ring: block.ring.clone(),
                from: block.from,
                to: block.to,
                seat: Seat::Face,
            });
        }
        let way = if block.way == 1 {
            P2::new(1.0, 0.0)
        } else {
            P2::new(0.0, 1.0)
        };
        let facing =
            |way: P2, level: f64| self.hosts(way).iter().any(|host| near(host.level, level));
        if !facing(way, block.to) && !facing(P2::new(-way.x, -way.y), -block.from) {
            return None;
        }
        let middle = if block.way == 1 {
            P2::new(0.0, at.y)
        } else {
            P2::new(at.y, 0.0)
        };
        let disc = crate::ink::arc(middle, r, 0.0, std::f64::consts::TAU);
        Some(Hole {
            ring: Ring {
                paths: vec![disc],
                plain: true,
            },
            from: block.from,
            to: block.to,
            seat: Seat::Side { x: at.x, way },
        })
    }
}

#[derive(Debug)]
pub(super) struct Page<'p> {
    pub(super) head: &'p str,
    pub(super) pen: &'p Pen,
    pub(super) grid: &'p Grid,
    pub(super) cameras: &'p [Option<Camera>],
    pub(super) cuts: &'p [bool],
    pub(super) layout: Layout,
    pub(super) marks: &'p [(usize, f64)],
}

fn names(marks: &[f64], reach: f64, whole: &str, step: &str) -> Vec<(f64, String)> {
    let mut own: Vec<f64> = marks.iter().copied().filter(|v| *v < reach - TIE).collect();
    own.sort_by(f64::total_cmp);
    own.dedup_by(|a, b| near(*a, *b));
    let rows = own.iter().enumerate();
    let mut out: Vec<(f64, String)> = rows
        .map(|(index, value)| (*value, format!("{step}{}", index + 1)))
        .collect();
    out.push((reach, whole.to_owned()));
    out
}

impl Page<'_> {
    fn sizes(&self, frame: &Frame, reach: Area) -> [Vec<(f64, String)>; 2] {
        let along = |slot: usize| -> Vec<f64> {
            let axis = frame.axes.get(slot).copied().unwrap_or(0);
            let sign = frame.signs.get(slot).copied().unwrap_or(1.0);
            let by = part(frame.by, slot);
            let own = self.marks.iter().filter(|(own, _)| *own == axis);
            own.map(|(_, value)| sign.mul_add(*value, by)).collect()
        };
        let used = |mut names: Vec<(f64, String)>| {
            names.retain(|(value, _)| *value > TIE);
            names
        };
        [
            used(names(&along(1), reach.high.x, "width", "run")),
            used(names(&along(2), reach.high.y, "height", "rise")),
        ]
    }

    pub(super) fn guess(&self, plan: &Plan) -> Option<Guess> {
        let base = plan.adds.first()?;
        let mut frame = Frame::best(base.axis, self.cameras)?;
        let block = Block::new(base, self.grid, &frame)?;
        let own = block.ring.extent()?;
        let o = block.ring.disc().map_or(own.low, |(at, _)| at);
        frame.by = V3::new(-block.from, -o.x, -o.y);
        let block = Block::new(base, self.grid, &frame)?;
        let length = block.to - block.from;
        let disc = block.ring.disc();
        let reach = block.ring.extent()?;
        let names = if disc.is_some() {
            [Vec::new(), Vec::new()]
        } else {
            self.sizes(&frame, reach)
        };
        let pen = self.pen.with(names.clone());
        let listed = disc.is_none().then(|| list(&block.ring, &pen));
        let mut desk = Desk {
            pen: self.pen,
            listed,
            own: block.ring,
            length,
            text: String::new(),
            solids: 1,
            count: [0; 6],
        };
        desk.line(&format!("thickness = {}", self.pen.size(length)));
        let outline = desk.listed.as_ref().map(|listed| wrapped(&listed.items));
        if let Some(outline) = &outline {
            let words: Vec<&str> = outline.split(|c: char| !c.is_alphanumeric()).collect();
            for (value, name) in names.iter().flatten() {
                if words.contains(&name.as_str()) {
                    desk.line(&format!("{name} = {}", self.pen.size(*value)));
                }
            }
        }
        desk.text.push('\n');
        match (&outline, disc) {
            (Some(outline), _) => desk.line(&format!(
                "body = extrude {{ length = thickness, outline = {outline} }}"
            )),
            (None, Some((_, r))) => desk.line(&format!(
                "body = cylinder {{ d = {}, length = thickness }}",
                self.pen.across(2.0 * r)
            )),
            _ => return None,
        }
        let rest = plan.adds.iter().skip(1).chain(&plan.cuts);
        let mut drilled = Vec::new();
        for prism in rest {
            let block = Block::new(prism, self.grid, &frame)?;
            if let Some(hole) = desk.seat(&block) {
                drilled.push(hole);
                continue;
            }
            desk.solids += 1;
            desk.text.push('\n');
            let slot = self.kind(prism, &block, &desk);
            if block.way == 0 {
                desk.along(&block, slot);
            } else {
                desk.across(&block, slot)?;
            }
        }
        let size = (length, "thickness");
        let cuts = holes(&drilled, self.pen, size, &desk.own, desk.listed.as_ref());
        if !cuts.text.is_empty() {
            desk.text.push('\n');
            desk.text.push_str(&cuts.text);
        }
        let solids = desk.solids + cuts.solids;
        let hints = self.hints(&frame);
        if !hints.is_empty() {
            desk.text.push('\n');
            desk.line(&format!("cad = {{ {hints} }}"));
        }
        let head = if desk.text.contains(" = hole {") {
            self.head.replacen("\n\n", "\n\nuse std/hole\n\n", 1)
        } else {
            self.head.to_owned()
        };
        let rows = self.cameras.iter().zip(self.cuts).enumerate();
        let shots = rows.filter_map(|(view, (camera, cut))| {
            let camera = frame.camera(camera.as_ref()?);
            Some(Shot {
                view,
                camera,
                cut: cut.then(|| arc_cad::Pass::Section(V3::default())),
            })
        });
        let guess = Guess {
            text: format!("{head}{}}}\n", desk.text),
            shots: shots.collect(),
            said: Vec::new(),
            solids,
        };
        Some(guess)
    }

    fn kind(&self, prism: &Prism, block: &Block, desk: &Desk<'_>) -> usize {
        if !block.cut {
            return if block.ring.disc().is_some() { 4 } else { 5 };
        }
        let (p, q) = plane(prism.axis);
        let ends = |axis: usize| self.grid.line(axis).last().copied().unwrap_or(0.0);
        let edge = prism.ring.extent().is_some_and(|own| {
            own.low.x < TIE
                || own.low.y < TIE
                || own.high.x > ends(p) - TIE
                || own.high.y > ends(q) - TIE
        });
        let deep = if block.way == 0 {
            near(block.to - block.from, desk.length)
        } else {
            near(block.to - block.from, ends(prism.axis))
        };
        match (edge, deep) {
            (false, false) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (true, true) => 3,
        }
    }

    fn hints(&self, frame: &Frame) -> String {
        let mut order: Vec<&str> = Vec::new();
        for (camera, cut) in self.cameras.iter().zip(self.cuts) {
            let Some(camera) = camera else { continue };
            let Some(name) = named(&frame.camera(camera)) else {
                return String::new();
            };
            if !cut && !order.contains(&name) {
                order.push(name);
            }
        }
        order.sort_by_key(|name| arc_cad::VIEWS.iter().position(|known| known == name));
        let quoted: Vec<String> = order.iter().map(|name| format!("\"{name}\"")).collect();
        let third = if self.layout == Layout::Third {
            ", projection = \"third\""
        } else {
            ""
        };
        format!("views = [{}]{third}", quoted.join(", "))
    }
}
