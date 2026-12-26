mod blend;
mod contact;
mod core;
mod cove;
mod extra;
mod fields;
mod frame;
mod gone;
mod lean;
mod loose;
mod matter;
mod orient;
mod reword;
mod row;
mod schedule;
mod seat;
mod settle;
mod spot;
mod stand;
mod things;
mod way;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use arc_solid::{Box3, Pose, Trim, V3};
use arc_syntax::{Join, Member, Path, Place, Span, nearest};

use crate::eval::{Engine, Found, Halt};
use crate::ground::placed as step;
use crate::kind::{Sizes, blends, end_of, start_of};
use crate::library::Of;
use crate::memo::{PartMemo, refill_under};
use crate::model::{Even, Rim, Round, Seat, Shift};
use crate::value::Value;
use core::joined;
use cove::Cove;
use fields::NUMBERS;
use gone::touches;
use spot::{Spot, axis};
use stand::Stand;
use things::Things;
pub(crate) use way::{WAYS, Way};

#[derive(Clone, Debug)]
pub(crate) struct Child {
    pub(crate) name: String,
    pub(crate) id: usize,
    pub(crate) poses: Vec<Pose>,
    pub(crate) host: Option<String>,
    pub(crate) seat: Seat,
    pub(crate) sunk: Option<Pose>,
    pub(crate) loose: bool,
    pub(crate) rim: Rim,
    pub(crate) shifts: Vec<Shift>,
    pub(crate) evens: Vec<Even>,
    pub(crate) rounds: Vec<Round>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Placed {
    pub(crate) children: Vec<Child>,
    positions: HashMap<String, usize>,
    pub(crate) overlaps: Vec<(String, String)>,
    pub(crate) bases: Vec<(String, String)>,
    pub(crate) meets: Vec<Vec<String>>,
    pub(crate) gone: std::collections::HashSet<String>,
    stands: Vec<Stand>,
    coves: Vec<Cove>,
}

pub(crate) struct Placer<'e, 'a> {
    pub(crate) engine: &'e Engine<'a>,
    memo: RefCell<HashMap<usize, Rc<Placed>>>,
    refills: RefCell<HashMap<usize, Vec<Vec<Trim>>>>,
    pub(crate) cache: Option<&'e RefCell<PartMemo>>,
}

struct Link {
    mover: usize,
    host: usize,
    host_label: Option<String>,
    poses: Vec<Pose>,
    shifts: Vec<Shift>,
    span: Span,
}

impl<'e, 'a> Placer<'e, 'a> {
    pub(crate) fn new(engine: &'e Engine<'a>, cache: Option<&'e RefCell<PartMemo>>) -> Self {
        Self {
            engine,
            memo: RefCell::default(),
            refills: RefCell::default(),
            cache,
        }
    }

    pub(crate) fn has_refill_under(&self, id: usize) -> bool {
        refill_under(self.engine, &self.refills.borrow(), id)
    }

    fn things(&self, id: usize) -> Found<Vec<(String, usize)>> {
        let scope = self.engine.scope(id)?;
        let mut out = Vec::new();
        let mut broken = false;
        for member in self.engine.active_members(id, &scope)? {
            let Member::Set(field) = member else { continue };
            if let Of::Part(file_idx, part_idx) = scope.of
                && self
                    .engine
                    .library
                    .part((file_idx, part_idx))
                    .is_some_and(|p| p.exports.iter().any(|(a, _)| a.text == field.name.text))
            {
                continue;
            }
            match self.engine.peek(id, &field.name, scope.file) {
                Ok(Value::Thing { id: child, .. }) => {
                    let name = &field.name.text;
                    self.engine.read(|| format!("{}.{name}", scope.path));
                    if self.engine.scope(child)?.home == Some(id) {
                        out.push((field.name.text.clone(), child));
                    }
                }
                Ok(_) => {}
                Err(Halt) => broken = true,
            }
        }
        if broken { Err(Halt) } else { Ok(out) }
    }

    pub(crate) fn bounds(&self, id: usize) -> Found<Option<Box3>> {
        let only = self.cuts(id)?;
        self.reach(id, only)
    }

    fn reach(&self, id: usize, only: Option<bool>) -> Found<Option<Box3>> {
        let mut found: Option<Box3> = None;
        let mut add = |b: Box3| found = Some(found.map_or(b, |f| f.joined(&b)));
        if let Of::Solid(_) = self.engine.scope(id)?.of {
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

    fn spot(&self, home: usize, path: &Path, things: &impl things::Lookup) -> Found<Spot> {
        let file = self.engine.scope(home)?.file;
        let (first, rest) = path.names.split_first().ok_or(Halt)?;
        let Some((child, mut id)) = things.locate(&first.text) else {
            if self.engine.lost(&*self.engine.scope(home)?, &first.text) {
                return Err(Halt);
            }
            let known = things.names();
            let fix = nearest(&first.text, known.clone()).map_or_else(
                || {
                    format!(
                        "this part is made of {}",
                        known.collect::<Vec<_>>().join(", ")
                    )
                },
                |near| format!("did you mean `{near}`?"),
            );
            let message = format!("`{}` is not one of the shapes here", first.text);
            return self.engine.fail(file, first.span, message, fix);
        };
        let mut pose = Pose::default();
        for (index, name) in rest.iter().enumerate() {
            let scope = self.engine.scope(id)?;
            let last = index + 1 == rest.len();
            if let Of::Part(file_idx, part_idx) = scope.of {
                let placed = self.place(id)?;
                if let Some(next) = placed.child(&name.text) {
                    pose = pose.then(next.poses.first().ok_or(Halt)?);
                    id = next.id;
                    continue;
                }
                match self.resolve_exported_spot(child, id, file_idx, part_idx, name, pose)? {
                    Some(Ok(spot)) => return Ok(spot),
                    Some(Err((new_id, new_pose))) => {
                        id = new_id;
                        pose = new_pose;
                        continue;
                    }
                    None => {}
                }
            }
            if last && let Some(face) = self.face(id, &name.text)? {
                let extrude = matches!(scope.of, Of::Solid(kind) if kind.name == "extrude");
                let mirror = extrude && !matches!(name.text.as_str(), "start" | "end");
                return Ok(Spot {
                    child,
                    id,
                    pose: pose.then(&face),
                    face: true,
                    hub: (name.text == "side").then_some(pose),
                    mirror,
                });
            }
            let faces = match scope.of {
                Of::Solid(kind) => kind.faces.join(", "),
                Of::Part(..) => {
                    let placed = self.place(id)?;
                    let names = placed.children.iter().map(|child| child.name.as_str());
                    ["start", "end"]
                        .into_iter()
                        .chain(names)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            return self.engine.fail(
                file,
                name.span,
                format!("`{}` has no place called `{}`", scope.path, name.text),
                format!("it has {faces}"),
            );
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
        let scope = self.engine.scope(id)?;
        match scope.of {
            Of::Solid(kind) if kind.has_face(name) || kind.name == "extrude" => {
                let fields = self.sizes(id)?;
                Ok(kind.face(&Sizes { fields: &fields }, name))
            }
            Of::Solid(_) => Ok(None),
            Of::Part(..) => Ok(match (name, joined(&self.core(id)?)) {
                ("start", Some(b)) => Some(start_of(b.low.x)),
                ("end", Some(b)) => Some(end_of(b.high.x)),
                _ => None,
            }),
        }
    }

    fn end(&self, spot: &Spot, name: &str) -> Found<Pose> {
        if spot.face {
            return Ok(spot.pose);
        }
        self.face(spot.id, name)?
            .map(|face| spot.pose.then(&face))
            .ok_or(Halt)
    }

    fn link(
        &self,
        id: usize,
        join: &Join,
        things: &Things,
        links: &mut Vec<Link>,
        placed: &mut Placed,
    ) -> Found<()> {
        if self.stands(id, join, things)? {
            return self.stand(id, join, things, placed);
        }
        let scope = self.engine.scope(id)?;
        let spots = join
            .chain
            .iter()
            .map(|path| self.spot(id, path, things))
            .collect::<Found<Vec<_>>>()?;
        let fields = self.fields(id, join)?;
        for (index, pair) in spots.windows(2).enumerate() {
            let [host, mover] = pair else { continue };
            if host.child == mover.child {
                return self.engine.fail(
                    scope.file,
                    join.span,
                    "these two are already in one part",
                    "join two different shapes",
                );
            }
            let end = self.end(host, "end")?;
            let start = axis(&self.end(mover, "start")?);
            let shift = if index == 0 {
                fields.list(2)
            } else {
                vec![0.0]
            };
            let gap = if fields.gap.is_some() || fields.overlap_mm.is_some() {
                fields.gap.unwrap_or(0.0) - fields.overlap_mm.unwrap_or(0.0)
            } else {
                shift.first().copied().unwrap_or(0.0)
            };
            links.push(Link {
                mover: mover.child,
                host: host.child,
                host_label: None,
                poses: vec![end.then(&Pose::shift(V3::X * gap)).then(&start.inverse())],
                shifts: Vec::new(),
                span: join.span,
            });
        }
        for pair in spots.windows(2) {
            placed.cove(&fields, pair);
        }
        let (Some((place, path)), Some(mover)) = (&join.host, spots.first()) else {
            return Ok(());
        };
        let host = self.spot(id, path, things)?;
        if host.child == mover.child {
            return self.engine.fail(
                scope.file,
                join.span,
                "a shape cannot be joined to itself",
                "name another shape after `on`",
            );
        }
        if mover.face && !host.face {
            return self.engine.fail(
                scope.file,
                path.span,
                "this names a shape, but the other side names a face",
                "name a face on both sides, such as box.top",
            );
        }
        let mover_path = things
            .get(mover.child)
            .map_or_else(String::new, |(name, _)| format!("{}.{name}", scope.path));
        let near = if fields.flip { "end" } else { "start" };
        let mut sides = vec![(mover, near)];
        if !host.face {
            sides.push((&host, "start"));
        }
        for (spot, side) in sides {
            let basis = self.basis(spot, side)?;
            placed
                .bases
                .extend(basis.map(|basis| (mover_path.clone(), basis)));
        }
        let reach = self.end(mover, near)?;
        let into = host.face && *place == Place::In;
        let mount = if into { reach } else { axis(&reach) }.inverse();
        let base = if host.face {
            host.pose
        } else {
            axis(&self.end(&host, "start")?)
        };
        let order = |at: f64, across: f64, lift: f64| {
            if host.face {
                V3::new(lift, at, if host.mirror { -across } else { across })
            } else {
                V3::new(at, across, lift)
            }
        };
        let middle = match &fields.centre {
            None => V3::default(),
            Some((at, across)) if host.face && host.hub.is_none() => {
                order(at.base, across.base, 0.0)
            }
            Some(_) => {
                return self.engine.fail(
                    scope.file,
                    path.span,
                    "`centre` needs a flat face to turn on",
                    "name one, such as plate.end; on a round side `around` turns about its axis",
                );
            }
        };
        let hub = base.then(&Pose::shift(middle));
        let mut poses = orient::poses(&fields, &host, &hub, &mount, order);
        if fields.flags.has(fields::JoinFlags::MESH)
            && fields.lists.first().is_none_or(Vec::is_empty)
            && fields.lists.get(1).is_none_or(Vec::is_empty)
            && let Some(dist) = self.mesh_pair_distance(mover.id, host.id)?
        {
            poses = poses
                .into_iter()
                .map(|p| Pose::shift(V3::new(0.0, dist, 0.0)).then(&p))
                .collect();
        }
        let seat = host.seat(&hub, fields.list(3).first().copied().unwrap_or(0.0));
        let mut shifts = Vec::new();
        if let Some((at, across)) = &fields.centre {
            let ends = [
                (at, order(at.base, 0.0, 0.0)),
                (across, order(0.0, across.base, 0.0)),
            ];
            for (name, (size, to)) in NUMBERS.into_iter().zip(ends) {
                if size.base.abs() > 1e-9 {
                    shifts.push(Shift {
                        name,
                        size: size.clone(),
                        from: base.apply(V3::default()),
                        to: base.apply(to),
                        stated: false,
                        middle: false,
                    });
                }
            }
        }
        let firsts = [0, 1, 2].map(|index| fields.list(index).first().copied().unwrap_or(0.0));
        for (index, list) in fields.lists.iter().take(3).enumerate() {
            for quantity in list.iter().filter(|quantity| quantity.base.abs() > 1e-9) {
                let mut end = firsts;
                let mut start = firsts;
                if let (Some(end), Some(start)) = (end.get_mut(index), start.get_mut(index)) {
                    *end = quantity.base;
                    *start = 0.0;
                }
                let [a, b, c] = start;
                let [x, y, z] = end;
                shifts.push(Shift {
                    name: NUMBERS.get(index).copied().unwrap_or("at"),
                    size: quantity.clone(),
                    from: seat.apply(order(a, b, c)),
                    to: seat.apply(order(x, y, z)),
                    stated: false,
                    middle: false,
                });
            }
        }
        let mover_name = things
            .get(mover.child)
            .map_or("", |(name, _)| name.as_str());
        let thing = thing_path(path, &host);
        let faced = path.text() != thing;
        let host_path = format!("{}.{thing}", scope.path);
        placed.push_meets(&mover_path, &fields.meets);
        placed.cove(&fields, &[*mover, host]);
        if fields.overlap {
            let host_name = things.get(host.child).map_or("", |(name, _)| name.as_str());
            placed.overlaps.push((
                format!("{}.{mover_name}", scope.path),
                format!("{}.{host_name}", scope.path),
            ));
        }
        if let Some(child) = placed
            .children
            .get_mut(mover.child)
            .filter(|child| child.host.is_none())
        {
            child.host = Some(host_path);
            let mut hosts: Vec<String> = faced.then(|| path.text()).into_iter().collect();
            if *place == Place::Through {
                if hosts.is_empty() {
                    hosts.push(path.text());
                }
                hosts.extend(join.also.iter().map(Path::text));
            }
            child.seat.hosts = hosts;
            child.seat.lifted = firsts[2].abs() > 1e-9;
            child.sunk = into.then_some(reach);
            child.loose = into && fields.loose(path, &host);
            if fields.flags.has(fields::JoinFlags::OPEN) {
                child.rim = Rim::Open;
            }
        }
        links.push(Link {
            mover: mover.child,
            host: host.child,
            host_label: Some(path.text()),
            poses,
            shifts,
            span: join.span,
        });
        Ok(())
    }

    pub(crate) fn place(&self, id: usize) -> Found<Rc<Placed>> {
        let scope = self.engine.scope(id)?;
        self.engine.read(|| step(&scope.path));
        if let Some(placed) = self.memo.borrow().get(&id) {
            return Ok(Rc::clone(placed));
        }
        self.engine.within(step(&scope.path), || self.arrange(id))
    }

    fn arrange(&self, id: usize) -> Found<Rc<Placed>> {
        let scope = self.engine.scope(id)?;
        let gone = self.gone(id)?;
        let mut things = Vec::new();
        for (name, child) in self.things(id)? {
            if !gone.contains(&name) && self.cuts(child)?.is_some() {
                things.push((name, child));
            }
        }
        let things = Things::new(things);
        let mut placed = Placed {
            children: things
                .rows
                .iter()
                .map(|(name, id)| Child {
                    name: name.clone(),
                    id: *id,
                    poses: Vec::new(),
                    host: None,
                    seat: Seat::default(),
                    sunk: None,
                    loose: false,
                    rim: Rim::Whole,
                    shifts: Vec::new(),
                    evens: Vec::new(),
                    rounds: Vec::new(),
                })
                .collect(),
            ..Placed::default()
        };
        for child in &mut placed.children {
            if matches!(self.engine.scope(child.id)?.of, Of::Solid(kind) if blends(kind.name)) {
                child.poses = vec![Pose::default()];
            }
        }
        let mut links = Vec::new();
        let mut broken = false;
        for member in self.engine.active_members(id, &scope)? {
            if let Member::Join(join) = member
                && !touches(join, &gone)
                && self.join_active(id, join)?
            {
                broken |= self
                    .link(id, join, &things, &mut links, &mut placed)
                    .is_err();
            }
        }
        placed.gone = gone;
        if broken {
            return Err(Halt);
        }
        self.settle(id, &mut placed, links)?;
        self.coved(id, &mut placed)?;
        self.blended(id, &mut placed, &things)?;
        placed.positions = things.positions;
        let placed = Rc::new(placed);
        self.memo.borrow_mut().insert(id, Rc::clone(&placed));
        Ok(placed)
    }
}

fn thing_path(path: &Path, spot: &Spot) -> String {
    let keep = path.names.len() - usize::from(spot.face);
    path.names
        .iter()
        .take(keep)
        .map(|name| name.text.as_str())
        .collect::<Vec<_>>()
        .join(".")
}
