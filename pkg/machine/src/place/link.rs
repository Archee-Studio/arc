use crate::model::Shift;
use crate::value::Value;
use arc_kernel::solid::{Pose, V3};

use super::fields::{NUMBERS, parse_fields};
use super::orient;
use super::spot::axis;
use super::things::Things;
use super::types::{
    Found, Link, PlaceKind, Placed, Join, Wrong, join_also, join_chain, join_host, join_option,
    path_text,
};
use super::{Placer, thing_path};

impl Placer<'_> {
    pub(super) fn link(
        &self,
        id: usize,
        join: &Join,
        things: &Things,
        links: &mut Vec<Link>,
        placed: &mut Placed,
    ) -> Found<()> {
        if join_option(join, "mesh").and_then(Value::flag) == Some(true) {
            let fields = parse_fields(&self.entry(id)?.path, &join.options)?;
            return self.mesh(id, join, &fields, things, placed);
        }
        if self.stands(id, join, things)? {
            return self.stand(id, join, things, placed);
        }
        let scope_path = &self.entry(id)?.path;
        let chain = join_chain(join);
        let mut spots = Vec::with_capacity(chain.len());
        for path in &chain {
            spots.push(self.spot(id, path, things)?);
        }
        let fields = parse_fields(scope_path, &join.options)?;
        for (index, pair) in spots.windows(2).enumerate() {
            let [host, mover] = pair else { continue };
            if host.child == mover.child {
                return Err(Wrong::new(
                    "these two are already in one part",
                    "join two different shapes",
                ));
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
            });
        }
        let mut views = Vec::with_capacity(spots.len());
        for spot in &spots {
            let thing = things.get(spot.child).map_or(spot.id, |(_, thing)| *thing);
            views.push(self.view(thing)?);
        }
        if views.iter().any(|view| Some(view) != views.first()) {
            placed.rows.push(spots.iter().map(|spot| spot.child).collect());
        }
        for pair in spots.windows(2) {
            placed.cove(&fields, pair);
        }
        let (Some((place, path)), Some(mover)) = (join_host(join), spots.first()) else {
            return Ok(());
        };
        let host = self.spot(id, &path, things)?;
        if host.child == mover.child {
            return Err(Wrong::new(
                "a shape cannot be joined to itself",
                "name another shape after `on`",
            ));
        }
        if mover.face && !host.face {
            return Err(Wrong::new(
                "this names a shape, but the other side names a face",
                "name a face on both sides, such as box.top",
            ));
        }
        let mover_path = things
            .get(mover.child)
            .map_or_else(String::new, |(name, _)| format!("{scope_path}.{name}"));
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
        let into = host.face && place == PlaceKind::In;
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
                return Err(Wrong::new(
                    "`centre` needs a flat face to turn on",
                    "name one, such as plate.end; on a round side `around` turns about its axis",
                ));
            }
        };
        let hub = base.then(&Pose::shift(middle));
        let poses = orient::poses(&fields, &host, &hub, &mount, order);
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
        let label = path_text(&path);
        let thing = thing_path(&path, &host);
        let faced = label != thing;
        let host_path = format!("{scope_path}.{thing}");
        placed.push_meets(&mover_path, &fields.meets);
        placed.cove(&fields, &[*mover, host]);
        if fields.overlap {
            let host_name = things.get(host.child).map_or("", |(name, _)| name.as_str());
            placed.overlaps.push((
                format!("{scope_path}.{mover_name}"),
                format!("{scope_path}.{host_name}"),
            ));
        }
        if let Some(child) = placed
            .children
            .get_mut(mover.child)
            .filter(|child| child.host.is_none())
        {
            child.host = Some(host_path);
            let mut hosts: Vec<String> = faced.then(|| label.clone()).into_iter().collect();
            let also = join_also(join);
            if place == PlaceKind::In && !also.is_empty() {
                if hosts.is_empty() {
                    hosts.push(label.clone());
                }
                hosts.extend(also.iter().map(|p| path_text(p)));
            }
            let [_, _, lift_first] = firsts;
            child.seat.hosts = hosts;
            child.seat.lifted = lift_first.abs() > 1e-9;
            child.sunk = into.then_some(reach);
            child.loose = into && fields.loose(&path, &host);
        }
        links.push(Link {
            mover: mover.child,
            host: host.child,
            host_label: Some(label),
            poses,
            shifts,
        });
        Ok(())
    }
}
