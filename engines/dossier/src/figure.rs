use arc_design::{Design, Node, Value};
use arc_solid::Body;

mod beam;
mod board;
mod bush;
mod cycle;
mod drive;
mod key;
mod load;
mod outline;
mod pair;
mod tongue;
mod view;

use board::Board;
use bush::Bush;
use cycle::Cycle;
use drive::Drive;
use key::Slot;
use load::Beam;
use outline::Outline;
use pair::Pair;
use tongue::Tongue;
pub use view::{Line, Trace, View, common, wants};

use crate::drawing::Drawing;
use crate::speech::{Speech, capital};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Load,
    Outline,
    Key,
    Pair,
    Bush,
    Drive,
    Cycle,
    Section,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub drawing: Drawing,
    pub title: String,
    pub kind: Kind,
}

fn number(node: &Node, name: &str) -> Option<f64> {
    node.fact(name)?.number().map(|number| number.base)
}

fn held(value: &Value, name: &str) -> f64 {
    let found = value.field(name).and_then(Value::number);
    found.map_or(0.0, |number| number.base)
}

fn library(node: &Node) -> bool {
    node.facts.iter().any(|fact| fact.file.starts_with("std/"))
}

#[must_use]
pub fn handed(design: &Design, views: &[View], path: &str) -> Vec<Figure> {
    let Some(node) = design.root.walk().find(|node| node.path == path) else {
        return Vec::new();
    };
    let tongue = Tongue::of(&design.root);
    let name = node.fact("name").and_then(Value::text);
    let name = Speech::of(&design.root).part(name.unwrap_or(&node.name));
    let own: Vec<&View> = views.iter().filter(|view| view.path == path).collect();
    let title = tongue.fill("Section of {}, mm", &name);
    let board = view::cut(&own, tongue)
        .filter(|_| !own.is_empty())
        .into_iter();
    board
        .map(|board| (Kind::Section, title.clone(), board))
        .map(figure)
        .collect()
}

fn figure((kind, title, board): (Kind, String, Board)) -> Figure {
    Figure {
        drawing: board.drawing(),
        title: capital(&title),
        kind,
    }
}

#[must_use]
pub fn figures(design: &Design, _bodies: &[Body], path: &str) -> Vec<Figure> {
    boards(design, path).into_iter().map(figure).collect()
}

#[must_use]
pub fn loaded(design: &Design, node: &Node) -> Option<Figure> {
    turning(design, node).map(figure)
}

fn turning(design: &Design, node: &Node) -> Option<(Kind, String, Board)> {
    let home = node.path.rsplit_once('.').map(|(home, _)| home);
    let home = home.and_then(|home| design.root.walk().find(|node| node.path == home));
    let beam = Beam::of(node, home).filter(|beam| !beam.idle())?;
    let tongue = Tongue::of(&design.root);
    let title = tongue.say("Forces, shear forces, bending moments and torque");
    let line = home
        .filter(|home| library(home))
        .map_or(&node.name, |home| &home.name);
    let line = Speech::of(&design.root).home(line);
    let title = if line.is_empty() {
        title
    } else {
        format!("{title} ({line})")
    };
    Some((Kind::Load, title, beam::drawn(&beam, tongue)))
}

fn boards(design: &Design, path: &str) -> Vec<(Kind, String, Board)> {
    let tongue = Tongue::of(&design.root);
    let find = |path: &str| design.root.walk().find(|node| node.path == path);
    let Some(node) = find(path) else {
        return Vec::new();
    };
    let home = path.rsplit_once('.').and_then(|(home, _)| find(home));
    let mut out: Vec<(Kind, String, Board)> = Vec::new();
    if node.path == design.root.path
        && let Some(drive) = Drive::of(node)
    {
        let title = tongue.say("Drive from the motor to the load");
        out.push((Kind::Drive, title, drive.drawn(tongue)));
    }
    if let Some(cycle) = Cycle::of(node) {
        let title = tongue.say("Load over one cycle");
        out.push((Kind::Cycle, title, cycle.drawn(tongue)));
    }
    let own = !home.is_some_and(library);
    if let Some(pair) = Pair::of(node).filter(|_| own) {
        let base = tongue.say("Centre distance, pitch diameters and width, mm");
        let names = pair.names(&design.root);
        let stage = Speech::of(&design.root).homed(&node.name);
        let title = if stage.is_empty() {
            base
        } else {
            format!("{base} ({stage})")
        };
        out.push((Kind::Pair, title, pair.drawn(tongue, &names)));
    }
    out.extend(turning(design, node));
    if let Some(outline) = Outline::of(node, tongue) {
        let title = tongue.say("Diameters and lengths, mm");
        out.push((Kind::Outline, title, outline.drawn(tongue)));
    }
    for slot in Slot::all(node).into_iter().filter(|_| own) {
        let title = tongue.say("Key and its slots, mm");
        out.push((Kind::Key, title, slot.drawn(tongue)));
    }
    for bush in Bush::all(node).into_iter().filter(|_| own) {
        let title = tongue.fill("Section of {}, mm", &bush.name);
        out.push((Kind::Bush, title, bush.drawn(tongue)));
    }
    out
}

#[cfg(test)]
#[path = "figure.test.rs"]
mod tests;
