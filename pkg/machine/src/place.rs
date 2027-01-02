mod blend;
mod contact;
mod core;
mod cove;
mod extra;
mod fields;
mod frame;
mod gone;
mod helpers;
mod lean;
mod link;
mod matter;
mod mesh;
mod orient;
mod reword;
mod row;
mod schedule;
mod settle;
mod spot;
mod stand;
mod store;
mod things;
mod types;
mod way;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use arc_kernel::solid::{FeatureKind, Box3, Pose, Shape, Trim};

use crate::error::MachineError;
use crate::convert::{JoinsMap, convert_joins};
use crate::kind::{KINDS, Sizes, blends as kind_blends, build_shape, face, kind};
use crate::model::{Design, Join, Node, Piece, Seat, Step};
use crate::value::Value;

use self::core::joined;
use gone::touches;
use mesh::Mesh;
use spot::Spot;
use store::{Entry, Store};
use things::{Lookup, Things};
use crate::text::nearest;
use types::{Child, Found, Placed, blends, end_of, start_of};

pub(crate) use types::Wrong;

struct Placer<'a> {
    store: &'a Store,
    memo: RefCell<HashMap<usize, Rc<Placed>>>,
    refills: RefCell<HashMap<usize, Vec<Vec<Trim>>>>,
}

impl<'a> Placer<'a> {
    fn new(store: &'a Store) -> Self {
        Self {
            store,
            memo: RefCell::default(),
            refills: RefCell::default(),
        }
    }

    fn entry(&self, id: usize) -> Found<&'a Entry> {
        self.store
            .get(id)
            .ok_or_else(|| Wrong::new("missing node in placement store", "check the part tree"))
    }

    fn things(&self, id: usize) -> Found<Vec<(String, usize)>> {
        let entry = self.entry(id)?;
        let mut out = Vec::new();
        for &child_id in &entry.children {
            let child = self.entry(child_id)?;
            if entry.exports.iter().any(|(alias, _)| alias == &child.name) {
                continue;
            }
            if child.home == Some(id) {
                out.push((child.name.clone(), child_id));
            }
        }
        Ok(out)
    }

    fn bounds(&self, id: usize) -> Found<Option<Box3>> {
        let only = self.cuts(id)?;
        self.reach(id, only)
    }

    fn reach(&self, id: usize, only: Option<bool>) -> Found<Option<Box3>> {
        let mut found: Option<Box3> = None;
        let mut add = |b: Box3| found = Some(found.map_or(b, |f| f.joined(&b)));
        if self.entry(id)?.solid {
            if only == Some(true) || self.cuts(id)? == Some(false) {
                for raw in self.raws(id)?.iter().filter(|raw| !raw.hollow) {
                    add(raw.shape.bounds().moved(&raw.pose));
                }
            }
            return Ok(found);
        }
        for child in &self.place(id)?.children {
            if let Some(b) = self.reach(child.id, only)? {
                for pose in &child.poses {
                    add(b.moved(pose));
                }
            }
        }
        Ok(found)
    }

    fn spot(&self, _home: usize, path: &[String], things: &impl Lookup) -> Found<Spot> {
        let (first, rest) = path
            .split_first()
            .ok_or_else(|| Wrong::new("empty path in join", "name a shape or face"))?;
        let Some((child, mut id)) = things.locate(first) else {
            let known = things.names();
            let fix = nearest(first, known.clone()).map_or_else(
                || {
                    format!(
                        "this part is made of {}",
                        known.collect::<Vec<_>>().join(", ")
                    )
                },
                |near| format!("did you mean `{near}`?"),
            );
            return Err(Wrong::new(
                format!("`{first}` is not one of the shapes here"),
                fix,
            ));
        };
        let mut pose = Pose::default();
        for (index, name) in rest.iter().enumerate() {
            let entry = self.entry(id)?;
            let last = index + 1 == rest.len();
            if !entry.solid {
                let placed = self.place(id)?;
                if let Some(next) = placed.child(name) {
                    let first_pose = next
                        .poses
                        .first()
                        .ok_or_else(|| Wrong::new("child has no pose", "place the child first"))?;
                    pose = pose.then(first_pose);
                    id = next.id;
                    continue;
                }
                match self.resolve_exported_spot(child, id, name, pose)? {
                    Some(Ok(spot)) => return Ok(spot),
                    Some(Err((new_id, new_pose))) => {
                        id = new_id;
                        pose = new_pose;
                        continue;
                    }
                    None => {}
                }
            }
            if last && let Some(face) = self.face(id, name)? {
                let extrude = entry.solid && entry.of == "extrude";
                let mirror = extrude && !matches!(name.as_str(), "start" | "end");
                return Ok(Spot {
                    child,
                    id,
                    pose: pose.then(&face),
                    face: true,
                    hub: (name == "side").then_some(pose),
                    mirror,
                });
            }
            let faces = if entry.solid {
                KINDS
                    .iter()
                    .find(|kind| kind.name == entry.of)
                    .map_or_else(String::new, |kind| kind.faces.join(", "))
            } else {
                let placed = self.place(id)?;
                let names = placed.children.iter().map(|child| child.name.as_str());
                ["start", "end"]
                    .into_iter()
                    .chain(names)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(Wrong::new(
                format!("`{}` has no place called `{name}`", entry.path),
                format!("it has {faces}"),
            ));
        }
        Ok(Spot {
            child,
            id,
            pose,
            face: false,
            hub: None,
            mirror: false,
        })
    }

    fn face(&self, id: usize, name: &str) -> Found<Option<Pose>> {
        let entry = self.entry(id)?;
        if entry.solid {
            let node = entry.face_node();
            return Ok(face(&node, name));
        }
        Ok(match (name, joined(&self.core(id)?)) {
            ("start", Some(b)) => Some(start_of(b.low.x)),
            ("end", Some(b)) => Some(end_of(b.high.x)),
            _ => None,
        })
    }

    fn end(&self, spot: &Spot, name: &str) -> Found<Pose> {
        if spot.face {
            return Ok(spot.pose);
        }
        self.face(spot.id, name)?
            .map(|face| spot.pose.then(&face))
            .ok_or_else(|| Wrong::new(format!("missing `{name}` face"), "check the shape kind"))
    }

    fn place(&self, id: usize) -> Found<Rc<Placed>> {
        if let Some(placed) = self.memo.borrow().get(&id) {
            return Ok(Rc::clone(placed));
        }
        self.arrange(id)
    }

    fn arrange(&self, id: usize) -> Found<Rc<Placed>> {
        let entry = self.entry(id)?;
        let gone = self.gone(id)?;
        let mut raw_things = Vec::new();
        for (name, child) in self.things(id)? {
            if !gone.contains(&name) && self.cuts(child)?.is_some() {
                raw_things.push((name, child));
            }
        }
        let things = Things::new(raw_things);
        let mut placed = Placed {
            children: things
                .rows
                .iter()
                .map(|(name, cid)| Child {
                    name: name.clone(),
                    id: *cid,
                    poses: Vec::new(),
                    host: None,
                    seat: Seat::default(),
                    sunk: None,
                    loose: false,
                    shifts: Vec::new(),
                    evens: Vec::new(),
                    rounds: Vec::new(),
                })
                .collect(),
            ..Placed::default()
        };
        for (index, child) in placed.children.iter_mut().enumerate() {
            let child_entry = self.entry(child.id)?;
            if child_entry.solid && blends(&child_entry.of) {
                child.poses = vec![Pose::default()];
                let _ = placed.shaped.insert(index);
            }
        }
        let mut links = Vec::new();
        for join in &entry.joins {
            if !touches(join, &gone) && self.join_active(join)? {
                self.link(id, join, &things, &mut links, &mut placed)?;
            }
        }
        placed.gone = gone;
        Self::paired(&placed, &mut links)?;
        self.settle(&mut placed, links)?;
        self.looks(&placed)?;
        Self::run_together(&placed)?;
        placed.positions.clone_from(&things.positions);
        let before = placed.clone();
        let first = self
            .coved(id, &mut placed, &things, true)
            .and_then(|()| self.blended(id, &mut placed, &things));
        if let Err(wrong) = first {
            if !self.cast(id)? {
                return Err(wrong);
            }
            placed = before;
            self.coved(id, &mut placed, &things, false)?;
            self.blended(id, &mut placed, &things)?;
        }
        let placed = Rc::new(placed);
        let _ = self.memo.borrow_mut().insert(id, Rc::clone(&placed));
        Ok(placed)
    }
}

fn thing_path(path: &[String], spot: &Spot) -> String {
    let keep = path.len().saturating_sub(usize::from(spot.face));
    path.iter()
        .take(keep)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(".")
}

#[derive(Default)]
struct Waived {
    overlaps: Vec<(String, String)>,
    meets: Vec<Vec<String>>,
    corners: Vec<[String; 2]>,
}

fn apply_node(
    placer: &Placer<'_>,
    node: &mut Node,
    id: usize,
    waived: &mut Waived,
) -> Found<()> {
    node.cut = placer.cuts(id)?.unwrap_or(node.cut);
    node.fused &= !node.cut;
    if node.solid {
        return Ok(());
    }
    let placed = placer.place(id)?;
    waived.overlaps.extend(placed.overlaps.iter().cloned());
    waived.meets.extend(placed.meets.iter().cloned());
    waived.corners.extend(placed.meshes.iter().filter_map(Mesh::corner));
    node.gone = placed.gone.iter().cloned().collect();
    node.gone.sort();
    node.nodes.retain(|child| !placed.gone.contains(&child.name));
    let mut child_map = HashMap::new();
    for &cid in &placer.entry(id)?.children {
        if let Some(child_entry) = placer.store.get(cid) {
            let _ = child_map.insert(child_entry.name.clone(), cid);
        }
    }
    for child in &mut node.nodes {
        if let Some(found) = placed.child(&child.name) {
            child.poses.clone_from(&found.poses);
            child.host.clone_from(&found.host);
            child.seat.clone_from(&found.seat);
            child.sunk = found.sunk;
            child.loose = found.loose;
            child.shifts.clone_from(&found.shifts);
            child.evens.clone_from(&found.evens);
            child.rounds.clone_from(&found.rounds);
        }
        if let Some(&cid) = child_map.get(&child.name) {
            apply_node(placer, child, cid, waived)?;
        }
    }
    Ok(())
}

fn shell_open_indices(node: &Node, child_of: &str, inner_shape: &Shape) -> Vec<usize> {
    let Some(Value::List(items)) = node.fact("open") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        if let Some(q) = item.number()
            && q.base.is_finite()
            && q.base >= 0.0
            && let Ok(idx) = format!("{:.0}", q.base.round()).parse::<usize>()
        {
            out.push(idx);
        } else if let Some(name) = item.text() {
            let idx = match (child_of, inner_shape, name) {
                ("block", _, "bottom") => Some(0),
                ("block", _, "back") => Some(1),
                ("block", _, "top") => Some(2),
                ("block", _, "front") => Some(3),
                ("block", _, "start") => Some(4),
                ("block", _, "end") => Some(5),
                (_, Shape::Extrude { outline, .. }, "start") => Some(outline.vertices.len()),
                (_, Shape::Extrude { outline, .. }, "end") => Some(outline.vertices.len() + 1),
                (_, Shape::Loft { .. }, "start") => Some(1),
                (_, Shape::Loft { .. }, "end") => Some(2),
                (_, Shape::Sweep { holes, .. }, "start") => Some(holes.len() + 1),
                (_, Shape::Sweep { holes, .. }, "end") => Some(holes.len() + 2),
                _ => None,
            };
            if let Some(idx) = idx {
                out.push(idx);
            }
        }
    }
    out
}

fn populate_pieces(node: &mut Node) -> Result<(), MachineError> {
    if node.solid && node.of == "shell" {
        for child in &mut node.nodes {
            populate_pieces(child)?;
        }
        let thickness = node
            .fact("thickness")
            .or_else(|| node.fact("wall"))
            .or_else(|| node.fact("arg1"))
            .and_then(Value::number)
            .map(|q| q.base)
            .ok_or_else(|| {
                MachineError::Design(format!("{}: `shell` needs a positive `thickness`", node.path))
            })?;
        if !thickness.is_finite() || thickness <= 0.0 {
            return Err(MachineError::Design(format!(
                "{}: `shell` thickness must be more than zero",
                node.path
            )));
        }
        let mut pieces = Vec::new();
        for child in &node.nodes {
            for piece in &child.pieces {
                let open = shell_open_indices(node, &child.of, &piece.shape);
                pieces.push(Piece {
                    shape: Shape::Shell {
                        inner: Box::new(piece.shape.clone()),
                        thickness,
                        open,
                    },
                    pose: piece.pose,
                    cut: node.cut != piece.cut,
                    trims: Vec::new(),
                });
            }
        }
        if pieces.is_empty() {
            return Err(MachineError::Design(format!(
                "{}: `shell` inner shape produced no solid",
                node.path
            )));
        }
        node.pieces = pieces;
        node.nodes.clear();
        return Ok(());
    }
    if node.solid {
        if !kind_blends(&node.of)
            && let Some(shape_kind) = kind(&node.of)
        {
            let cut = node.fact("cut").and_then(Value::flag).unwrap_or(node.cut);
            let mut fields: Vec<(String, Value)> = node
                .facts
                .iter()
                .map(|fact| (fact.name.clone(), fact.value.clone()))
                .collect();
            if cut && node.fact("cut").is_none() {
                fields.push(("cut".to_owned(), Value::Flag(true)));
            }
            let sizes = Sizes { fields: &fields };
            let raws = build_shape(shape_kind, &sizes).map_err(|wrong| {
                MachineError::Design(format!("{}: {}; {}", node.path, wrong.message, wrong.fix))
            })?;
            let mut pieces = Vec::new();
            let mut kinds = Vec::new();
            let mut edge_kinds = Vec::new();
            for raw in raws {
                let piece_cut = cut != raw.hollow;
                if cut && !piece_cut {
                    continue;
                }
                pieces.push(Piece {
                    shape: raw.shape,
                    pose: raw.pose,
                    cut: piece_cut,
                    trims: raw.trims,
                });
                kinds.push(raw.kind);
                edge_kinds.push(raw.edge_kinds);
            }
            if kinds.iter().all(FeatureKind::is_plain) {
                kinds.clear();
            }
            if edge_kinds.iter().all(Vec::is_empty) {
                edge_kinds.clear();
            }
            node.cut = cut;
            node.pieces = pieces;
            node.piece_kinds = kinds;
            node.piece_edge_kinds = edge_kinds;
        }
        return Ok(());
    }
    for child in &mut node.nodes {
        populate_pieces(child)?;
    }
    Ok(())
}

fn joined_by(node: &mut Node, joins: &BTreeMap<String, Vec<Join>>) {
    node.joins = joins.get(&node.path).cloned().unwrap_or_default();
    for child in &mut node.nodes {
        joined_by(child, joins);
    }
}

fn steps(placer: &Placer<'_>, id: usize, out: &mut Vec<Step>) -> Found<()> {
    if placer.entry(id)?.solid {
        return Ok(());
    }
    let placed = placer.place(id)?;
    let path = |index: usize| -> Found<String> {
        let child = placed.children.get(index);
        let child = child.ok_or_else(|| Wrong::new("missing placed child", "check the joins"))?;
        Ok(placer.entry(child.id)?.path.clone())
    };
    for (index, hosts) in &placed.order {
        out.push(Step {
            path: path(*index)?,
            on: hosts.iter().map(|host| path(*host)).collect::<Found<_>>()?,
        });
        if let Some(child) = placed.children.get(*index) {
            steps(placer, child.id, out)?;
        }
    }
    Ok(())
}

pub(crate) fn run(
    mut root: Node,
    joins: &JoinsMap,
) -> Result<(Design, Vec<[String; 2]>), MachineError> {
    populate_pieces(&mut root)?;
    let joins_by_path = convert_joins(joins)?;
    joined_by(&mut root, &joins_by_path);
    let (mut store, root_id) = Store::from_tree(&mut root, &joins_by_path);
    let mut waived = Waived::default();
    let mut order = Vec::new();
    let refills = {
        let placer = Placer::new(&store);
        apply_node(&placer, &mut root, root_id, &mut waived)
            .and_then(|()| steps(&placer, root_id, &mut order))
            .map_err(|wrong| MachineError::Design(wrong.to_string()))?;
        placer.refills.into_inner()
    };
    for (solid_id, trims_per_piece) in refills {
        if let Some(entry) = store.entries.get_mut(solid_id) {
            for (piece, trims) in entry.pieces.iter_mut().zip(trims_per_piece) {
                piece.trims = trims;
            }
        }
    }
    store.restore_tree(&mut root, root_id);
    let design = Design {
        root,
        overlaps: waived.overlaps,
        shared: waived.meets,
        order,
    };
    Ok((design, waived.corners))
}
