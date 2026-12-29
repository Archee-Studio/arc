mod apply;

use crate::lower::model::{Even, Shift};
use arc_kernel::solid::{Box3, Pose, V3};

use super::Placer;
use super::frame::Frame;
use super::matter::{Face, Mass, corners};
use super::stand::{Base, Look, Stand, seated};
use super::types::{Found, PlaceKind, Wrong};
use super::way::{WAYS, Way, at, set};

pub(super) struct Host {
    mass: Mass,
    pub(super) face: Option<Face>,
}

pub(super) struct Thing {
    pub(super) span: Box3,
    pub(super) mid: V3,
    turn: Pose,
    pub(super) centres: [bool; 3],
    root: bool,
}

pub(super) struct Solve<'p, 'a> {
    pub(super) placer: &'p Placer<'a>,
    pub(super) stand: &'p Stand,
    pub(super) frame: Frame,
    pub(super) hosts: Vec<Host>,
}

pub(super) type Solved = (Vec<Pose>, Vec<Shift>, Vec<Even>);

impl Solve<'_, '_> {
    pub(super) fn host(&self, base: &Base, pose: &Pose) -> Found<Host> {
        let to = self.frame.back.inverse();
        let whole = to.then(&seated(base, pose));
        let Some(mut mass) = self.placer.mass(
            base.spot.id,
            &match base.look {
                Look::Face => to.then(pose).then(&self.placer.bare(base)?),
                _ => whole,
            },
        )?
        else {
            return Err(Wrong::new(
                format!("`{}` has no solid to measure from", base.name),
                "name a solid, or a part made of solids",
            ));
        };
        let face = match base.look {
            Look::Whole => None,
            Look::Side(way) => {
                let Some((axis, high)) = self.frame.find(way) else {
                    return Err(Wrong::new(
                        format!("`{}` does not meet the sloping face", base.name),
                        "measure from a side that lies along the slope",
                    ));
                };
                Some(Face {
                    axis,
                    high,
                    plane: None,
                })
            }
            Look::Face if base.spot.hub.is_some() => {
                let body = base.name.trim_end_matches(".side");
                return Err(Wrong::new(
                    format!("`{}` is round, so it has no left or top", base.name),
                    format!("name the side to enter from, such as `{body}.top`"),
                ));
            }
            Look::Face => {
                let Some(way) = Way::facing(whole.x) else {
                    return Err(Wrong::new(
                        format!(
                            "`{}` slopes, and only one sloping face can be named",
                            base.name
                        ),
                        "name a level or upright side here",
                    ));
                };
                Some(Face {
                    axis: way.axis(),
                    high: way.high(),
                    plane: Some(at(whole.at, way.axis())),
                })
            }
        };
        if !self.frame.straight
            && matches!(base.look, Look::Face)
            && let Some((a, b)) = self.placer.ends(base)?
        {
            let pose = to.then(pose).then(&self.placer.bare(base)?);
            let (a, b) = (pose.apply(a), pose.apply(b));
            mass.span = Box3::around([a, b]).unwrap_or(mass.span);
        }
        Ok(Host { mass, face })
    }

    fn thing(&self, faces: &[Face]) -> Found<Thing> {
        let placer = self.placer;
        let spot = self.stand.mover;
        let entry = placer.entry(spot.id)?;
        let cut = placer.cuts(spot.id)? == Some(true);
        let part = !entry.solid;
        let round = placer.round(spot.id)?;
        let kind = if entry.solid { entry.of.as_str() } else { "" };
        let face = match faces {
            [face] => Some(*face),
            _ => None,
        };
        let away = face.map(|face| {
            let (low, high) = match face.axis {
                0 => (Way::Left, Way::Right),
                1 => (Way::Front, Way::Back),
                _ => (Way::Bottom, Way::Top),
            };
            if face.high { high } else { low }
        });
        let view = placer.view(spot.id)?;
        if part && cut && face.is_none() {
            let body = self
                .stand
                .hosts
                .first()
                .map_or("", |host| host.name.as_str());
            return Err(Wrong::new(
                format!(
                    "`{}` does not say which side of `{body}` it enters",
                    self.stand.name
                ),
                format!(
                    "name it: `join {} in {body}.top {{ ... }}`",
                    self.stand.name
                ),
            ));
        }
        let follows = (part && cut) || (round && view.is_none());
        let stays = kind == "block" || (part && !follows);
        let way = match (view, away) {
            (Some(view), _) => view,
            (None, Some(away)) if follows && self.stand.place == PlaceKind::In => away.other(),
            (None, Some(away)) if !stays => away,
            _ => Way::Right,
        };
        if !self.frame.straight && (view.is_some() || stays) {
            return Err(Wrong::new(
                format!("`{}` stands straight, but the face slopes", self.stand.name),
                "leave `view` out, so that its length runs away from the face; a block becomes an extrude",
            ));
        }
        let turn = way.pose().then(&super::orient::of(&self.stand.fields));
        let Some(mass) = placer.mass(spot.id, &turn)? else {
            return Err(Wrong::new(
                format!("`{}` has no solid geometry", self.stand.name),
                "check its dimensions",
            ));
        };
        let middle = mass.span.middle();
        let axis = turn.x;
        let centres =
            [0, 1, 2].map(|index| (part && cut) || (round && at(axis, index).abs() < 0.5));
        Ok(Thing {
            mid: if part && cut { middle } else { V3::default() },
            span: mass.span,
            turn,
            centres,
            root: follows && face.is_some(),
        })
    }

    fn refs(&self, sources: &[Host], axis: usize) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        if let Some(host) = self.hosts.first() {
            out = (at(host.mass.span.low, axis), at(host.mass.span.high, axis));
        }
        for whole in sources.iter().filter(|host| host.face.is_none()) {
            out = (
                at(whole.mass.span.low, axis),
                at(whole.mass.span.high, axis),
            );
        }
        for source in sources {
            let own = source.face.filter(|face| face.axis == axis);
            if let Some(face) = own {
                let edge = at(face.outer(&source.mass.span), axis);
                let plane = face.plane.unwrap_or(edge);
                out = (plane, plane);
            }
        }
        out
    }

    fn touched(&self, thing: &Thing, faces: &[Face]) -> Found<()> {
        let placer = self.placer;
        let spot = self.stand.mover;
        let cut = placer.cuts(spot.id)? == Some(true);
        if thing.root || cut || self.stand.place == PlaceKind::In || placer.round(spot.id)? {
            return Ok(());
        }
        let lies = |turn: &Pose| -> Found<bool> {
            let Some(mass) = placer.mass(spot.id, turn)? else {
                return Ok(true);
            };
            Ok(faces.iter().all(|face| mass.flat(*face)))
        };
        if lies(&thing.turn)? {
            return Ok(());
        }
        let own = placer.view(spot.id)?.unwrap_or(Way::Right);
        let mut fix =
            "turn it with `view`, or draw its outline from the corner that touches".to_owned();
        for way in std::iter::once(own.other()).chain(WAYS) {
            if lies(&way.pose())? {
                fix = format!("write view = \"{}\" in `{}`", way.name(), self.stand.name);
                break;
            }
        }
        let names: Vec<&str> = self
            .stand
            .hosts
            .iter()
            .map(|host| host.name.as_str())
            .collect();
        Err(Wrong::new(
            format!(
                "`{}` seen from the {} meets `{}` with an edge, not with a flat side",
                self.stand.name,
                own.name(),
                names.join("` and `")
            ),
            fix,
        ))
    }

    fn missed(&self, base: &Base) -> Wrong {
        let host = base.name.trim_end_matches(&format!(".{}", base.last));
        Wrong::new(
            format!(
                "`{}` lands beside `{}`, where there is nothing to touch",
                self.stand.name, base.name
            ),
            format!("check the distances: they count inward from the sides of `{host}`"),
        )
    }

    pub(super) fn solved(&self, sources: &[Host]) -> Found<Solved> {
        let stand = self.stand;
        let faces: Vec<Face> = self.hosts.iter().filter_map(|host| host.face).collect();
        let thing = self.thing(&faces)?;
        self.touched(&thing, &faces)?;
        let free: Vec<usize> = (0..3)
            .filter(|axis| !faces.iter().any(|face| face.axis == *axis))
            .collect();
        for (way, _) in &stand.asks {
            if self.on(*way).is_none_or(|axis| !free.contains(&axis)) {
                let names: Vec<String> = free
                    .iter()
                    .map(|axis| {
                        let (low, high) = self.frame.words(*axis);
                        format!("{low}, {high}")
                    })
                    .collect();
                return Err(Wrong::new(
                    format!(
                        "`{}` is already settled by the face it is joined to",
                        way.name()
                    ),
                    format!("use {}; `lift` moves it off the face", names.join(", ")),
                ));
            }
        }
        let pitches = self.pitches(&free)?;
        let mut rows: [Vec<f64>; 3] = [vec![0.0], vec![0.0], vec![0.0]];
        let mut told = Vec::new();
        let mut evens = Vec::new();
        for axis in &free {
            let pitch = pitches.get(*axis).cloned().flatten();
            let refs = self.refs(sources, *axis);
            let row = self.row(*axis, &thing, refs, pitch)?;
            let middle = row.middle;
            told.extend(row.told.into_iter().map(|one| (*axis, middle, one)));
            evens.extend(row.even.map(|even| (*axis, refs, even)));
            if let Some(slot) = rows.get_mut(*axis) {
                *slot = row.spots;
            }
        }
        let mut poses = Vec::new();
        let lift = stand.fields.list(2).first().copied().unwrap_or(0.0);
        let [xs, ys, zs] = &rows;
        for x in xs {
            for y in ys {
                for z in zs {
                    let p = self.seat(&thing, V3::new(*x, *y, *z), lift)?;
                    poses.push(Pose {
                        at: p,
                        ..thing.turn
                    });
                }
            }
        }
        let first = poses
            .first()
            .ok_or_else(|| Wrong::new("no placement computed", "check the join options"))?
            .at;
        let spot = |axis: usize| {
            let own = if thing.centres.get(axis) == Some(&true) {
                at(thing.mid, axis)
            } else {
                at(thing.span.low, axis)
            };
            at(first, axis) + own
        };
        let home = V3::new(spot(0), spot(1), spot(2));
        let back = &self.frame.back;
        let shifts = told
            .into_iter()
            .map(|(axis, middle, (name, size, from, to))| Shift {
                name,
                size,
                from: back.apply(set(home, axis, from)),
                to: back.apply(set(home, axis, to)),
                stated: true,
                middle,
            });
        let host = self
            .hosts
            .first()
            .ok_or_else(|| Wrong::new("stand has no host", "name a host after `on`"))?
            .mass
            .span;
        let evens = evens.into_iter().map(|(axis, (low, high), to)| {
            let end = |value: f64| back.apply(set(home, axis, value));
            Even {
                from: end(low),
                to: end(to),
                middle: end(f64::midpoint(low, high)),
                host: host.moved(back),
            }
        });
        let inner = stand.mover.pose.inverse();
        let poses = poses.iter().map(|pose| back.then(pose).then(&inner));
        Ok((poses.collect(), shifts.collect(), evens.collect()))
    }

    fn seat(&self, thing: &Thing, p: V3, lift: f64) -> Found<V3> {
        let stand = self.stand;
        let own = thing.span.moved(&Pose::shift(p));
        let rest = |face: Face, plane: f64, p: V3| {
            let edge = if thing.root {
                let start = self.start(thing)?;
                at(start, face.axis)
            } else if stand.place == PlaceKind::In {
                at(face.outer(&thing.span), face.axis)
            } else {
                at(face.inner(&thing.span), face.axis)
            };
            Ok(set(p, face.axis, plane - edge) + face.out() * lift)
        };
        let pairs: Vec<(&Host, Face)> = self
            .hosts
            .iter()
            .filter_map(|host| Some((host, host.face?)))
            .collect();
        match pairs.as_slice() {
            [] => Ok(p),
            [(host, face)] => {
                let cut = self.placer.cuts(stand.mover.id)? == Some(true);
                let plane = if cut || thing.root {
                    host.mass.under(p + thing.mid, *face)
                } else {
                    host.mass.below(&own, *face)
                };
                let edge = at(face.outer(&host.mass.span), face.axis);
                let plane = match (plane, cut, stand.hosts.first()) {
                    (None, false, Some(base)) => return Err(self.missed(base)),
                    (plane, _, _) => plane.unwrap_or(edge),
                };
                rest(*face, plane, p)
            }
            [(one, first), (two, second)] => {
                let found = corners((&one.mass, *first), (&two.mass, *second), own.middle());
                let names: Vec<&str> = stand.hosts.iter().map(|host| host.name.as_str()).collect();
                match found.as_slice() {
                    [(a, b)] => rest(*second, *b, rest(*first, *a, p)?),
                    [] => Err(Wrong::new(
                        format!(
                            "`{}` do not meet in an inner corner there",
                            names.join("` and `")
                        ),
                        "name two faces that touch, or join it on one face and give a distance",
                    )),
                    _ => Err(Wrong::new(
                        format!("`{}` meet in more than one corner", names.join("` and `")),
                        "join it on one face and give the distance from the other with `from`",
                    )),
                }
            }
            _ => Err(Wrong::new(
                "too many host faces",
                "name at most two faces that meet in a corner",
            )),
        }
    }

    fn start(&self, thing: &Thing) -> Found<V3> {
        let face = self
            .placer
            .face(self.stand.mover.id, "start")?
            .ok_or_else(|| Wrong::new("part has no start face", "check the part geometry"))?;
        Ok(thing.turn.apply(face.at))
    }
}
