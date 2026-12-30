use std::collections::BTreeMap;

use super::helpers::{along_to_view, validate_direction};
use crate::value::{Quantity, Value};
use arc_kernel::solid::Pose;

use super::fields::{Fields, LONG, parse_fields};
use super::reword::reword;
use super::spot::Spot;
use super::things::Things;
use super::types::{
    Found, NamedPath, PlaceKind, Placed, Join, Wrong, join_also, join_chain, join_host,
    parse_path, path_text,
};
use super::way::{WAYS, Way, listed};
use super::{Placer, thing_path};

const OWN: [&str; 3] = ["centred", "pitch", "from"];
const OLD: [&str; 5] = ["at", "across", "around", "centre", "flip"];
const RINGS: [&str; 5] = ["r", "grid", "step", "mirror", "gap"];

#[derive(Clone, Copy, Debug)]
pub(super) enum Look {
    Whole,
    Side(Way),
    Face,
}

#[derive(Clone, Debug)]
pub(super) struct Base {
    pub(super) spot: Spot,
    pub(super) look: Look,
    pub(super) name: String,
    pub(super) last: String,
}

#[derive(Clone, Debug)]
pub(super) struct Stand {
    pub(super) mover: Spot,
    pub(super) name: String,
    pub(super) hosts: Vec<Base>,
    pub(super) from: Vec<Base>,
    pub(super) place: PlaceKind,
    pub(super) asks: Vec<(Way, Quantity)>,
    pub(super) centred: bool,
    pub(super) pitch: Vec<Quantity>,
    pub(super) counts: Vec<i32>,
    pub(super) fields: Fields,
}

fn parse_lengths(name: &str, value: &Value) -> Found<Vec<Quantity>> {
    let items = match value {
        Value::List(items) => items.as_slice(),
        other => std::slice::from_ref(other),
    };
    let long = items.iter().map(|item| {
        let size = item.number()?;
        (size.dims == LONG || size.base.abs() < 1e-12).then(|| size.clone())
    });
    long.collect::<Option<Vec<_>>>().ok_or_else(|| {
        Wrong::new(
            format!("`{name}` needs a length or a list of lengths"),
            "write it as 20 mm or [20 mm, 80 mm]",
        )
    })
}

fn parse_counts(value: &Value) -> Found<Vec<i32>> {
    let items = match value {
        Value::List(items) => items.as_slice(),
        other => std::slice::from_ref(other),
    };
    let whole = items.iter().map(|item| {
        let size = item.number()?;
        (1..=720).find(|n| (f64::from(*n) - size.base).abs() < 1e-9)
    });
    whole.collect::<Option<Vec<_>>>().ok_or_else(|| {
        Wrong::new(
            "`count` needs a whole number from 1 to 720, or 0 to leave it out",
            "write it as 4, or [4, 2] beside `pitch = [30 mm, 40 mm]`",
        )
    })
}

impl Placer<'_> {
    pub(super) fn view(&self, id: usize) -> Found<Option<Way>> {
        let entry = self.entry(id)?;
        if !entry.solid {
            return Ok(None);
        }
        if let Some(val) = entry.fact("along") {
            let raw = val.text().unwrap_or("");
            let mapped =
                along_to_view(raw).map_err(|msg| Wrong::new(msg, "use \"x\", \"y\", or \"z\""))?;
            return Ok(Way::named(mapped));
        }
        let Some(val) = entry.fact("view") else {
            return Ok(None);
        };
        let name = val.text().unwrap_or("");
        if let Some(way) = Way::named(name) {
            return Ok(Some(way));
        }
        let fix = match validate_direction(name) {
            Ok(_) => format!("write one of {}", listed(&WAYS)),
            Err(msg) => msg,
        };
        Err(Wrong::new(
            format!("`view` is a side of the part, got \"{name}\""),
            fix,
        ))
    }

    fn base(&self, id: usize, path: &[String], things: &Things) -> Found<Base> {
        let last = path.last().map_or("", String::as_str);
        let name = path_text(path);
        let done = |spot: Spot, look: Look| Base {
            spot,
            look,
            name: name.clone(),
            last: last.to_owned(),
        };
        if let (true, Some(way)) = (path.len() > 1, Way::named(last)) {
            let inner = path.get(..path.len() - 1).unwrap_or_default();
            let spot = self.spot(id, inner, things)?;
            let own = if self.entry(spot.id)?.solid {
                false
            } else {
                let placed = self.place(spot.id)?;
                placed.child(last).is_some()
            };
            if !own && !spot.face {
                return Ok(done(spot, Look::Side(way)));
            }
        }
        let spot = self.spot(id, path, things)?;
        Ok(done(spot, if spot.face { Look::Face } else { Look::Whole }))
    }

    pub(super) fn stands(&self, id: usize, join: &Join, things: &Things) -> Found<bool> {
        let Some((_, path)) = join_host(join) else {
            return self.told(join, things);
        };
        let also = join_also(join);
        let word = |name: &String| OWN.contains(&name.as_str()) || Way::named(name).is_some();
        if !also.is_empty() || join.options.keys().any(word) {
            return Ok(true);
        }
        if let Look::Side(way) = self.base(id, &path, things)?.look {
            let local = self.spot_of(id, &path, things)?;
            if self.face(local.id, way.name())?.is_none() {
                return Ok(true);
            }
        }
        self.told(join, things)
    }

    fn spot_of(&self, id: usize, path: &[String], things: &Things) -> Found<Spot> {
        let inner = path.get(..path.len().saturating_sub(1)).unwrap_or_default();
        self.spot(id, inner, things)
    }

    fn told(&self, join: &Join, things: &Things) -> Found<bool> {
        let has_host = join_host(join).is_some();
        for path in &join_chain(join) {
            let child = path.first().map_or("", String::as_str);
            let thing = things.position(child).and_then(|index| things.get(index));
            if let Some((_, thing)) = thing
                && has_host
                && self.view(*thing)?.is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn row_way(&self, placed: &Placed, first: usize) -> Found<Option<Way>> {
        let rows = placed.rows.iter().filter(|row| row.contains(&first));
        for child in std::iter::once(first).chain(rows.flatten().copied()) {
            if let Some(child) = placed.children.get(child)
                && let Some(way) = self.view(child.id)?
            {
                return Ok(Some(way));
            }
        }
        Ok(None)
    }

    pub(super) fn looks(&self, placed: &Placed) -> Found<()> {
        for child in placed.rows.iter().flatten().filter_map(|index| placed.children.get(*index)) {
            let (Some(way), Some(pose)) = (self.view(child.id)?, child.poses.first()) else {
                continue;
            };
            if pose.x.dot(way.out()) < 1.0 - 1e-6 {
                let has = Way::facing(pose.x).map_or_else(
                    || "lean".to_owned(),
                    |other| format!("run to the {}", other.name()),
                );
                return Err(Wrong::new(
                    format!("`{}` has `view = \"{}\"`, but the things it is in a row with {has}", child.name, way.name()),
                    "give the first of the row this `view` and leave it out in the others",
                ));
            }
        }
        Ok(())
    }

    fn sources(&self, id: usize, value: &Value, things: &Things) -> Found<Vec<Base>> {
        match value {
            Value::Text(raw) => Ok(vec![self.base(id, &parse_path(raw), things)?]),
            Value::List(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.extend(self.sources(id, item, things)?);
                }
                Ok(out)
            }
            _ => Err(Wrong::new(
                "`from` needs the solid or face to measure from",
                "name it, such as from = wall.back",
            )),
        }
    }

    pub(super) fn stand(
        &self,
        id: usize,
        join: &Join,
        things: &Things,
        placed: &mut Placed,
    ) -> Found<()> {
        let chain = join_chain(join);
        let (Some((place, path)), [mover]) = (join_host(join), chain.as_slice()) else {
            return Err(Wrong::new(
                "distances from the sides place one thing at a time",
                "write one join for each thing",
            ));
        };
        let spot = self.spot(id, mover, things)?;
        if spot.face {
            return Err(Wrong::new(
                format!(
                    "`{}` names a face, but with distances the whole thing is placed",
                    path_text(mover)
                ),
                "leave the face out, and say how the thing stands with `view`",
            ));
        }
        let name = mover.first().map_or("", String::as_str);
        let also = join_also(join);
        let paths: Vec<&NamedPath> = std::iter::once(&path).chain(also.iter()).collect();
        let mut hosts = Vec::with_capacity(paths.len());
        for p in paths {
            hosts.push(self.base(id, p, things)?);
        }
        if hosts.iter().any(|host| host.spot.child == spot.child) {
            return Err(Wrong::new(
                "a shape cannot be joined to itself",
                "name another shape after `on`",
            ));
        }
        let mut out = Stand {
            mover: spot,
            name: name.to_owned(),
            hosts,
            from: Vec::new(),
            place,
            asks: Vec::new(),
            centred: false,
            pitch: Vec::new(),
            counts: Vec::new(),
            fields: Fields::default(),
        };
        let mut rest: BTreeMap<String, Value> = BTreeMap::new();
        for (own, value) in &join.options {
            if let Some(way) = Way::named(own) {
                let found = parse_lengths(own, value)?;
                out.asks.extend(found.into_iter().map(|size| (way, size)));
                continue;
            }
            match own.as_str() {
                "pitch" => out.pitch = parse_lengths(own, value)?,
                "count" => out.counts = parse_counts(value)?,
                "from" => out.from = self.sources(id, value, things)?,
                "centred" => match value.flag() {
                    Some(flag) => out.centred |= flag,
                    None => {
                        return Err(Wrong::new(
                            "`centred` needs true or false",
                            "write centred = true",
                        ));
                    }
                },
                "when" => {}
                other if OLD.contains(&other) => {
                    return Err(Wrong::new(
                        format!(
                            "`{other}` does not go with a side, a `view` or a distance from a side"
                        ),
                        reword(join, &out.hosts),
                    ));
                }
                other if RINGS.contains(&other) => {
                    return Err(Wrong::new(
                        format!("`{other}` does nothing beside a side, a `view` or a distance from a side"),
                        "a list of distances, such as left = [20 mm, 80 mm], or `pitch` with `count` makes more of them",
                    ));
                }
                _ => {
                    let _ = rest.insert(own.clone(), value.clone());
                }
            }
        }
        let scope_path = self.entry(id)?.path.clone();
        out.fields = parse_fields(&scope_path, &rest)?;
        self.credit(id, &path, &out, things, placed)?;
        placed.stands.push(out);
        Ok(())
    }

    fn credit(
        &self,
        id: usize,
        path: &[String],
        stand: &Stand,
        things: &Things,
        placed: &mut Placed,
    ) -> Found<()> {
        let scope_path = &self.entry(id)?.path;
        let first = stand
            .hosts
            .first()
            .ok_or_else(|| Wrong::new("stand has no host", "name a host after `on`"))?;
        let mut keep = first.spot;
        keep.face = !matches!(first.look, Look::Whole);
        let host = format!("{scope_path}.{}", thing_path(path, &keep));
        let mover_path = format!("{scope_path}.{}", stand.name);
        placed.push_meets(&mover_path, &stand.fields.meets);
        for host in &stand.hosts {
            placed.cove(&stand.fields, &[stand.mover, host.spot]);
        }
        if stand.fields.overlap {
            let name = things.get(first.spot.child).map_or("", |(name, _)| name);
            placed
                .overlaps
                .push((format!("{scope_path}.{}", stand.name), format!("{scope_path}.{name}")));
        }
        let child = placed
            .children
            .get_mut(stand.mover.child)
            .filter(|child| child.host.is_none());
        if let Some(child) = child {
            child.host = Some(host);
            child.seat.hosts = stand.hosts.iter().map(|host| host.name.clone()).collect();
            child.seat.lifted = stand.fields.list(2).iter().any(|lift| lift.abs() > 1e-9);
        }
        Ok(())
    }

    pub(super) fn first(&self, placed: &mut Placed) -> Found<bool> {
        let mut blocked = vec![
            false;
            if placed.stands.is_empty() {
                0
            } else {
                placed.children.len()
            }
        ];
        for stand in &placed.stands {
            if let Some(slot) = blocked.get_mut(stand.mover.child) {
                *slot = true;
            }
        }
        let free = |index: &usize| !blocked.get(*index).copied().unwrap_or(false);
        let open = |index: &usize| {
            let child = placed.children.get(*index);
            free(index) && child.is_some_and(|child| child.poses.is_empty())
        };
        let Some(first) = (0..placed.children.len()).find(open) else {
            return Ok(placed.children.is_empty());
        };
        let way = self.row_way(placed, first)?;
        if let Some(child) = placed.children.get_mut(first) {
            let way = way.unwrap_or(Way::Right);
            child.poses = vec![way.pose()];
        }
        Ok(true)
    }
}

pub(super) fn seated(base: &Base, host: &Pose) -> Pose {
    host.then(&base.spot.pose)
}
