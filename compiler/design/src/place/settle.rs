use arc_solid::{Pose, V3};

use super::schedule::Schedule;
use super::{Link, Placed, Placer};
use crate::eval::{Found, Halt};
use crate::model::Shift;
use crate::value::{Quantity, Value};

const AGREE: f64 = 1e-3;

pub(super) fn coords(at: V3) -> String {
    format!("[{:.1}, {:.1}, {:.1}]", at.x, at.y, at.z)
}

fn short_host(raw: &str) -> &str {
    raw.split_once('.').map_or(raw, |(_, rest)| rest)
}

impl Placed {
    pub(super) fn push_meets(&mut self, mover: &str, meets: &[String]) {
        match meets {
            [] => {}
            [only] if only != mover => self.meets.push(vec![mover.to_owned(), only.clone()]),
            [_] => {}
            many => self.meets.push(many.to_vec()),
        }
    }
}

pub(super) fn disagree_message(
    name: &str,
    gap: f64,
    prev_host: Option<&str>,
    child_host: Option<&str>,
    old_at: V3,
    new_host: &str,
    new_at: V3,
) -> String {
    let old_host = prev_host
        .or_else(|| child_host.map(short_host))
        .unwrap_or("origin");
    let old_at = coords(old_at);
    let new_at = coords(new_at);
    if gap > AGREE {
        format!(
            "the joins disagree about `{name}` by {} mm (on `{old_host}` at {old_at}, on `{new_host}` at {new_at})",
            Value::Number(Quantity::plain(gap))
        )
    } else {
        format!(
            "the joins turn `{name}` in two ways (on `{old_host}` at {old_at}, on `{new_host}` at {new_at})"
        )
    }
}

impl Placer<'_, '_> {
    pub(super) fn settle(&self, id: usize, placed: &mut Placed, links: Vec<Link>) -> Found<()> {
        let scope = self.engine.scope(id)?;
        if !self.first(placed)? {
            return self.engine.fail(
                scope.file,
                scope.span,
                "every thing here is placed on another, so nothing stands still",
                "leave one thing without a join; the others are placed on it",
            );
        }
        let mut queue = Schedule::new(placed, &links);
        let stands = std::mem::take(&mut placed.stands);
        let mut placed_by: Vec<Option<String>> = vec![None; placed.children.len()];
        let mut links: Vec<_> = links.into_iter().map(Some).collect();
        while let Some(job) = queue.next() {
            if let Some(stand) = stands.get(job) {
                let prev = placed_by.get(stand.mover.child).and_then(Option::as_deref);
                self.apply_stand(id, placed, stand, prev)?;
                if let Some(slot) = placed_by.get_mut(stand.mover.child)
                    && slot.is_none()
                {
                    *slot = stand.hosts.first().map(|h| h.name.clone());
                }
                queue.placed(stand.mover.child);
                continue;
            }
            let link = links
                .get_mut(job - stands.len())
                .and_then(Option::take)
                .ok_or(Halt)?;
            let poses = |index: usize| {
                placed
                    .children
                    .get(index)
                    .map_or(&[][..], |child| child.poses.as_slice())
            };
            let (hosts, movers) = (poses(link.host), poses(link.mover));
            let mover = movers.first().copied();
            let Some(host) = hosts.first().copied() else {
                let (Some(mover), [only]) = (mover, link.poses.as_slice()) else {
                    return self.engine.fail(
                        scope.file,
                        link.span,
                        "this repeats a shape on something that has no place yet",
                        "join the other shape first",
                    );
                };
                let back = only.inverse();
                let found = mover.then(&back);
                let reversed = movers.iter().map(|pose| pose.then(&back)).collect();
                if let Some(child) = placed.children.get_mut(link.host) {
                    child.poses = reversed;
                    queue.placed(link.host);
                }
                if let Some(child) = placed.children.get_mut(link.mover) {
                    child.shifts.extend(moved(link.shifts, &found));
                }
                if let Some(slot) = placed_by.get_mut(link.host)
                    && slot.is_none()
                {
                    *slot = placed
                        .children
                        .get(link.mover)
                        .map(|child| child.name.clone());
                }
                continue;
            };
            let poses: Vec<Pose> = hosts
                .iter()
                .flat_map(|host| link.poses.iter().map(|pose| host.then(pose)))
                .collect();
            if let (Some(mover), Some(first)) = (mover, poses.first()) {
                if !mover.same(first, AGREE) {
                    let gap = (mover.at - first.at).size();
                    let name = placed
                        .children
                        .get(link.mover)
                        .map_or("", |child| child.name.as_str());
                    let prev = placed_by.get(link.mover).and_then(Option::as_deref);
                    let child_host = placed
                        .children
                        .get(link.mover)
                        .and_then(|c| c.host.as_deref());
                    let new_host = link.host_label.as_deref().unwrap_or_else(|| {
                        placed
                            .children
                            .get(link.host)
                            .map_or("", |child| child.name.as_str())
                    });
                    let message =
                        disagree_message(name, gap, prev, child_host, mover.at, new_host, first.at);
                    return self.engine.fail(
                        scope.file,
                        link.span,
                        message,
                        "remove one join, or make the sizes agree",
                    );
                }
                if let Some(child) = placed.children.get_mut(link.mover) {
                    child.shifts.extend(moved(link.shifts, &host));
                }
                continue;
            }
            let placed_any = !poses.is_empty();
            if let Some(child) = placed.children.get_mut(link.mover) {
                if placed_any {
                    queue.placed(link.mover);
                }
                child.poses = poses;
                child.shifts.extend(moved(link.shifts, &host));
            }
            if placed_any
                && let Some(slot) = placed_by.get_mut(link.mover)
                && slot.is_none()
            {
                *slot = link.host_label.or_else(|| {
                    placed
                        .children
                        .get(link.host)
                        .map(|child| child.name.clone())
                });
            }
        }
        let first = placed.children.first().map(|child| child.name.clone());
        let mut waiting = placed
            .children
            .iter()
            .filter(|child| child.poses.is_empty());
        if let Some(loose) = waiting.next() {
            let more: Vec<String> = waiting.map(|child| format!("`{}`", child.name)).collect();
            let span = self.engine.scope(loose.id)?.span;
            let name = &loose.name;
            if self.engine.lost(&scope, name) {
                return Err(Halt);
            }
            let mut fix = format!("add `join {name} on {}`", first.unwrap_or_default());
            if !more.is_empty() {
                fix = format!("{fix}; no join yet either: {}", more.join(", "));
            }
            return self.engine.fail(
                scope.file,
                span,
                format!("`{name}` has no place: nothing joins it"),
                fix,
            );
        }
        Ok(())
    }
}

fn moved(shifts: Vec<Shift>, pose: &Pose) -> impl Iterator<Item = Shift> {
    shifts.into_iter().map(move |shift| Shift {
        from: pose.apply(shift.from),
        to: pose.apply(shift.to),
        ..shift
    })
}

#[cfg(test)]
#[path = "settle.test.rs"]
mod tests;
