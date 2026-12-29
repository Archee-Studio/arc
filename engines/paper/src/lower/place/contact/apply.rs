use crate::lower::kind::edge;
use crate::lower::value::Value;
use arc_kernel::solid::{Pose, V3};

use super::super::Placer;
use super::super::frame::Frame;
use super::super::matter::Face;
use super::super::stand::{Base, Look, Stand, seated};
use super::super::types::{Found, Placed, Wrong};
use super::super::way::Way;
use super::{Solve, Solved};

impl Placer<'_> {
    pub(super) fn bare(&self, base: &Base) -> Found<Pose> {
        let face = self.face(base.spot.id, &base.last)?.ok_or_else(|| {
            Wrong::new(
                format!("`{}` has no face `{}`", base.name, base.last),
                "check the face name",
            )
        })?;
        Ok(base.spot.pose.then(&face.inverse()))
    }

    pub(super) fn ends(&self, base: &Base) -> Found<Option<(V3, V3)>> {
        let sizes = self.sizes(base.spot.id)?;
        let find = |name: &str| sizes.iter().find(|(known, _)| known == name);
        let Some((_, Value::List(items))) = find("outline") else {
            return Ok(None);
        };
        let Some(((a, b), (c, d))) = edge(items, &base.last) else {
            return Ok(None);
        };
        let length = find("length").and_then(|(_, value)| value.number());
        let length = length.map_or(0.0, |size| size.base);
        Ok(Some((V3::new(0.0, a, b), V3::new(length, c, d))))
    }

    fn solve(&self, stand: &Stand, placed: &Placed) -> Found<Solved> {
        let pose = |base: &Base| {
            let child = placed.children.get(base.spot.child);
            child
                .and_then(|child| child.poses.first())
                .copied()
                .ok_or_else(|| {
                    Wrong::new(
                        format!("`{}` has no pose yet", base.name),
                        "join the host first",
                    )
                })
        };
        let mut frame = Frame::world();
        if let [only] = stand.hosts.as_slice()
            && matches!(only.look, Look::Face)
            && only.spot.hub.is_none()
        {
            let face = seated(only, &pose(only)?);
            if Way::facing(face.x).is_none() {
                frame = Frame::sloped(&face);
            }
        }
        let mut solve = Solve {
            placer: self,
            stand,
            frame,
            hosts: Vec::new(),
        };
        for base in &stand.hosts {
            let host = solve.host(base, &pose(base)?)?;
            solve.hosts.push(host);
        }
        let faces: Vec<Face> = solve.hosts.iter().filter_map(|host| host.face).collect();
        let pair = match faces.as_slice() {
            [one, two] => one.axis != two.axis,
            _ => true,
        };
        if stand.hosts.len() > 2 || (stand.hosts.len() == 2 && faces.len() < 2) || !pair {
            return Err(Wrong::new(
                "two faces hold a thing only when they meet in a corner",
                "name two faces such as `on wall.front, base.top`",
            ));
        }
        let mut host_poses = Vec::with_capacity(stand.hosts.len());
        for base in &stand.hosts {
            host_poses.push(pose(base)?);
        }
        if let Some(wrong) = self.met(stand, &host_poses)? {
            return Err(wrong);
        }
        let mut sources = Vec::new();
        for base in &stand.from {
            sources.push(solve.host(base, &pose(base)?)?);
        }
        solve.solved(&sources)
    }

    pub(in crate::lower::place) fn apply_stand(
        &self,
        placed: &mut Placed,
        stand: &Stand,
        prev_host: Option<&str>,
    ) -> Found<()> {
        let (poses, shifts, evens) = self.solve(stand, placed)?;
        let first_host = stand
            .hosts
            .first()
            .ok_or_else(|| Wrong::new("stand has no host", "name a host after `on`"))?;
        let host = first_host.spot.child;
        let hosts = &placed
            .children
            .get(host)
            .ok_or_else(|| Wrong::new("host child not found", "check the host name"))?
            .poses;
        let back = hosts
            .first()
            .ok_or_else(|| Wrong::new("host has no pose", "place the host first"))?
            .inverse();
        let twins: Vec<Pose> = hosts
            .iter()
            .flat_map(|host| {
                let by = host.then(&back);
                poses.iter().map(move |pose| by.then(pose))
            })
            .collect();
        let child = placed
            .children
            .get_mut(stand.mover.child)
            .ok_or_else(|| Wrong::new("mover child not found", "check the join target"))?;
        if let (Some(old), Some(new)) = (child.poses.first(), twins.first())
            && !old.same(new, 1e-3)
        {
            let gap = (old.at - new.at).size();
            return Err(Wrong::new(
                super::super::settle::disagree_message(
                    &stand.name,
                    gap,
                    prev_host,
                    child.host.as_deref(),
                    old.at,
                    &first_host.name,
                    new.at,
                ),
                "remove one join, or make the sizes agree",
            ));
        }
        child.poses = twins;
        child.shifts.extend(shifts);
        child.evens.extend(evens);
        Ok(())
    }
}
