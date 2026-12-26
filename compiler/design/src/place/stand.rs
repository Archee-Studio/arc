use arc_solid::Pose;
use arc_syntax::{Expr, ExprKind, Field, Join, Path, Place, Span};

use super::fields::{Fields, LONG};
use super::spot::Spot;
use super::way::{WAYS, Way, listed};
use super::{Placed, Placer, Things, thing_path};
use crate::eval::{Found, Halt};
use crate::library::Of;
use crate::value::{Quantity, Value};

const OWN: [&str; 3] = ["centred", "pitch", "from"];
const OLD: [&str; 5] = ["at", "across", "around", "centre", "flip"];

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
    pub(super) span: Span,
}

#[derive(Clone, Debug)]
pub(super) struct Stand {
    pub(super) mover: Spot,
    pub(super) name: String,
    pub(super) hosts: Vec<Base>,
    pub(super) from: Vec<Base>,
    pub(super) place: Place,
    pub(super) asks: Vec<(Way, Quantity, Span)>,
    pub(super) centred: Option<Span>,
    pub(super) pitch: Vec<Quantity>,
    pub(super) counts: Vec<i32>,
    pub(super) fields: Fields,
    pub(super) span: Span,
}

impl Placer<'_, '_> {
    pub(super) fn view(&self, id: usize) -> Found<Option<Way>> {
        let scope = self.engine.scope(id)?;
        let Of::Solid(_) = scope.of else {
            return Ok(None);
        };
        if let Some(field) = scope.given("along") {
            let sizes = self.sizes(id)?;
            let raw = sizes
                .iter()
                .find(|(name, _)| name == "along")
                .and_then(|(_, value)| value.text())
                .unwrap_or("");
            let mapped = crate::infer::ports::along_to_view(raw).map_err(|msg| {
                self.engine
                    .fail::<()>(
                        scope.home_file(self.engine),
                        field.value.span,
                        msg,
                        "use \"x\", \"y\", or \"z\"",
                    )
                    .err()
                    .unwrap_or(Halt)
            })?;
            return Ok(Way::named(mapped));
        }
        let Some(field) = scope.given("view") else {
            return Ok(None);
        };
        let sizes = self.sizes(id)?;
        let name = sizes.iter().find(|(name, _)| name == "view");
        let name = name.and_then(|(_, value)| value.text()).unwrap_or("");
        if let Some(way) = Way::named(name) {
            return Ok(Some(way));
        }
        let fix = match crate::infer::ports::validate_direction(name) {
            Ok(_) => format!("write one of {}", listed(&WAYS)),
            Err(msg) => msg,
        };
        self.engine.fail(
            scope.home_file(self.engine),
            field.value.span,
            format!("`view` is a side of the part, got \"{name}\""),
            fix,
        )
    }

    fn base(&self, id: usize, path: &Path, things: &Things) -> Found<Base> {
        let last = path.names.last().map_or("", |name| name.text.as_str());
        let name = path.text();
        let done = |spot: Spot, look: Look| Base {
            spot,
            look,
            name: name.clone(),
            last: last.to_owned(),
            span: path.span,
        };
        if let (true, Some(way)) = (path.names.len() > 1, Way::named(last)) {
            let mut inner = path.clone();
            inner.names.pop();
            let spot = self.spot(id, &inner, things)?;
            let own = match self.engine.scope(spot.id)?.of {
                Of::Part(..) => {
                    let placed = self.place(spot.id)?;
                    placed.child(last).is_some()
                }
                Of::Solid(_) => false,
            };
            if !own && !spot.face {
                return Ok(done(spot, Look::Side(way)));
            }
        }
        let spot = self.spot(id, path, things)?;
        Ok(done(spot, if spot.face { Look::Face } else { Look::Whole }))
    }

    pub(super) fn stands(&self, id: usize, join: &Join, things: &Things) -> Found<bool> {
        let Some((_, path)) = &join.host else {
            return self.told(id, join, things);
        };
        let word = |field: &Field| {
            let name = field.name.text.as_str();
            OWN.contains(&name) || Way::named(name).is_some()
        };
        if !join.also.is_empty() || join.fields.iter().any(word) {
            return Ok(true);
        }
        if let Look::Side(way) = self.base(id, path, things)?.look {
            let local = self.spot_of(id, path, things)?;
            if self.face(local.id, way.name())?.is_none() {
                return Ok(true);
            }
        }
        self.told(id, join, things)
    }

    fn spot_of(&self, id: usize, path: &Path, things: &Things) -> Found<Spot> {
        let mut inner = path.clone();
        inner.names.pop();
        self.spot(id, &inner, things)
    }

    fn told(&self, id: usize, join: &Join, things: &Things) -> Found<bool> {
        let mut first_view: Option<(&str, Way)> = None;
        let mut unviewed: Option<&str> = None;
        for path in &join.chain {
            let child = path.names.first().map_or("", |name| name.text.as_str());
            let Some((_, thing)) = things.position(child).and_then(|index| things.get(index))
            else {
                continue;
            };
            let Some(way) = self.view(*thing)? else {
                if unviewed.is_none() {
                    unviewed = Some(child);
                }
                continue;
            };
            if join.host.is_some() {
                return Ok(true);
            }
            if let Some((prev_child, prev_way)) = first_view {
                if way != prev_way {
                    return self.engine.fail(
                        self.engine.scope(id)?.file,
                        join.span,
                        format!(
                            "`{prev_child}` has `view = \"{}\"`, but `{child}` has `view = \"{}\"`, so they cannot be stacked",
                            prev_way.name(),
                            way.name()
                        ),
                        format!(
                            "give every stacked solid the same `view`, or say where it goes: `join {child} on OTHER.top {{ centred = true }}`"
                        ),
                    );
                }
            } else {
                first_view = Some((child, way));
            }
        }
        if let (Some((child, _)), Some(_)) = (first_view, unviewed) {
            return self.engine.fail(
                self.engine.scope(id)?.file,
                join.span,
                format!("`{child}` says how it stands with `view`, so it cannot be stacked"),
                format!("say where it goes: `join {child} on OTHER.top {{ centred = true }}`"),
            );
        }
        Ok(false)
    }

    fn lengths(&self, id: usize, field: &Field) -> Found<Vec<Quantity>> {
        let file = self.engine.scope(id)?.file;
        let items = match self.engine.eval(id, file, &field.value)? {
            Value::List(items) => items,
            other => vec![other],
        };
        let long = items.iter().map(|item| {
            let size = item.number()?;
            (size.dims == LONG || size.base.abs() < 1e-12).then(|| size.clone())
        });
        long.collect::<Option<Vec<_>>>().map_or_else(
            || {
                self.engine.fail(
                    file,
                    field.value.span,
                    format!("`{}` needs a length or a list of lengths", field.name.text),
                    "write it as 20 mm or [20 mm, 80 mm]",
                )
            },
            Ok,
        )
    }

    fn counts(&self, id: usize, field: &Field) -> Found<Vec<i32>> {
        let file = self.engine.scope(id)?.file;
        let items = match self.engine.eval(id, file, &field.value)? {
            Value::List(items) => items,
            other => vec![other],
        };
        let whole = items.iter().map(|item| {
            let size = item.number()?;
            (1..=720).find(|n| (f64::from(*n) - size.base).abs() < 1e-9)
        });
        whole.collect::<Option<Vec<_>>>().map_or_else(
            || {
                self.engine.fail(
                    file,
                    field.value.span,
                    "`count` needs a whole number from 1 to 720, or 0 to leave it out",
                    "write it as 4, or [4, 2] beside `pitch = [30 mm, 40 mm]`",
                )
            },
            Ok,
        )
    }

    fn sources(&self, id: usize, value: &Expr, things: &Things) -> Found<Vec<Base>> {
        match &value.kind {
            ExprKind::Path(path) => Ok(vec![self.base(id, path, things)?]),
            ExprKind::List(items) => {
                let found = items.iter().map(|item| self.sources(id, item, things));
                Ok(found.collect::<Found<Vec<_>>>()?.concat())
            }
            _ => self.engine.fail(
                self.engine.scope(id)?.file,
                value.span,
                "`from` needs the solid or face to measure from",
                "name it, such as from = wall.back",
            ),
        }
    }

    pub(super) fn stand(
        &self,
        id: usize,
        join: &Join,
        things: &Things,
        placed: &mut Placed,
    ) -> Found<()> {
        let scope = self.engine.scope(id)?;
        let file = scope.file;
        let (Some((place, path)), [mover]) = (&join.host, join.chain.as_slice()) else {
            return self.engine.fail(
                file,
                join.span,
                "distances from the sides place one thing at a time",
                "write one join for each thing",
            );
        };
        let spot = self.spot(id, mover, things)?;
        if spot.face {
            return self.engine.fail(
                file,
                mover.span,
                format!(
                    "`{}` names a face, but with distances the whole thing is placed",
                    mover.text()
                ),
                "leave the face out, and say how the thing stands with `view`",
            );
        }
        let name = mover.names.first().map_or("", |name| name.text.as_str());
        let paths = std::iter::once(path).chain(&join.also);
        let hosts = paths.map(|path| self.base(id, path, things));
        let hosts = hosts.collect::<Found<Vec<_>>>()?;
        if hosts.iter().any(|host| host.spot.child == spot.child) {
            return self.engine.fail(
                file,
                join.span,
                "a shape cannot be joined to itself",
                "name another shape after `on`",
            );
        }
        let mut rest = join.clone();
        rest.fields.clear();
        let mut out = Stand {
            mover: spot,
            name: name.to_owned(),
            hosts,
            from: Vec::new(),
            place: *place,
            asks: Vec::new(),
            centred: None,
            pitch: Vec::new(),
            counts: Vec::new(),
            fields: self.fields(id, &rest)?,
            span: join.span,
        };
        for field in &join.fields {
            let own = field.name.text.as_str();
            if let Some(way) = Way::named(own) {
                let found = self.lengths(id, field)?;
                let asks = found.into_iter().map(|size| (way, size, field.name.span));
                out.asks.extend(asks);
                continue;
            }
            match own {
                "pitch" => out.pitch = self.lengths(id, field)?,
                "count" => out.counts = self.counts(id, field)?,
                "from" => out.from = self.sources(id, &field.value, things)?,
                "centred" => match self.engine.eval(id, file, &field.value)?.flag() {
                    Some(true) => out.centred = Some(field.name.span),
                    Some(false) => {}
                    None => {
                        return self.engine.fail(
                            file,
                            field.value.span,
                            "`centred` needs true or false",
                            "write centred = true",
                        );
                    }
                },
                _ if OLD.contains(&own) => {
                    return self.engine.fail(
                        file,
                        field.name.span,
                        format!(
                            "`{own}` does not go with a side, a `view` or a distance from a side"
                        ),
                        self.reword(file, join, &out.hosts)?,
                    );
                }
                _ => rest.fields.push(field.clone()),
            }
        }
        out.fields = self.fields(id, &rest)?;
        self.credit(id, path, &out, things, placed)?;
        placed.stands.push(out);
        Ok(())
    }

    fn credit(
        &self,
        id: usize,
        path: &Path,
        stand: &Stand,
        things: &Things,
        placed: &mut Placed,
    ) -> Found<()> {
        let scope = self.engine.scope(id)?;
        let first = stand.hosts.first().ok_or(Halt)?;
        let mut keep = first.spot;
        keep.face = !matches!(first.look, Look::Whole);
        let host = format!("{}.{}", scope.path, thing_path(path, &keep));
        let mover_path = format!("{}.{}", scope.path, stand.name);
        placed.push_meets(&mover_path, &stand.fields.meets);
        for host in &stand.hosts {
            placed.cove(&stand.fields, &[stand.mover, host.spot]);
        }
        if stand.fields.overlap {
            let name = things.get(first.spot.child).map_or("", |(name, _)| name);
            placed.overlaps.push((
                format!("{}.{}", scope.path, stand.name),
                format!("{}.{name}", scope.path),
            ));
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
        if let Some(child) = placed.children.get_mut(first) {
            let way = self.view(child.id)?.unwrap_or(Way::Right);
            child.poses = vec![way.pose()];
        }
        Ok(true)
    }
}

pub(super) fn seated(base: &Base, host: &Pose) -> Pose {
    host.then(&base.spot.pose)
}
