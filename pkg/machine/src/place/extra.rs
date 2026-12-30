use super::helpers::resolve_export_chain;
use crate::value::Value;
use arc_kernel::solid::Pose;

use super::Placer;
use super::spot::Spot;
use super::store::RawPiece;
use super::types::{Found, Wrong, parse_path};

impl Placer<'_> {
    pub(super) fn raws(&self, id: usize) -> Found<Vec<RawPiece>> {
        let entry = self.entry(id)?;
        if !entry.solid {
            return Ok(Vec::new());
        }
        let mut raws = entry.raws();
        if let Some(refills) = self.refills.borrow().get(&id) {
            let cut = self.cuts(id)? == Some(true);
            let kept = raws.iter_mut().filter(|raw| !(cut && raw.hollow));
            for (raw, trims) in kept.zip(refills) {
                raw.trims.clone_from(trims);
            }
        }
        Ok(raws)
    }

    pub(super) fn sizes(&self, id: usize) -> Found<Vec<(String, Value)>> {
        let entry = self.entry(id)?;
        if !entry.solid {
            return Ok(Vec::new());
        }
        Ok(entry
            .facts
            .iter()
            .map(|fact| (fact.name.clone(), fact.value.clone()))
            .collect())
    }

    pub(super) fn melted(&self, id: usize) -> Found<bool> {
        let entry = self.entry(id)?;
        Ok(entry.solid || entry.fused || self.cuts(id)? == Some(true))
    }

    pub(super) fn cuts(&self, id: usize) -> Found<Option<bool>> {
        let entry = self.entry(id)?;
        if entry.solid {
            if let Some(flag) = entry.fact("cut").and_then(Value::flag) {
                return Ok(Some(flag));
            }
            return Ok(Some(entry.cut));
        }
        let mut found = None;
        for (_, child) in self.things(id)? {
            match self.cuts(child)? {
                Some(false) => return Ok(Some(false)),
                Some(true) => found = Some(true),
                None => {}
            }
        }
        Ok(found)
    }

    pub(super) fn resolve_exported_spot(
        &self,
        child: usize,
        mut id: usize,
        name: &str,
        mut pose: Pose,
    ) -> Found<Option<Result<Spot, (usize, Pose)>>> {
        let entry = self.entry(id)?;
        if entry.exports.is_empty() {
            return Ok(None);
        }
        let Some(resolved) = resolve_export_chain(&entry.exports, name) else {
            return Ok(None);
        };
        let placed = self.place(id)?;
        let target_path = parse_path(&resolved);
        let Some((first_seg, rest_segs)) = target_path.split_first() else {
            return Ok(None);
        };
        let Some(next) = placed.child(first_seg) else {
            return Ok(None);
        };
        let first_pose = next
            .poses
            .first()
            .ok_or_else(|| Wrong::new("exported part has no pose", "place the part first"))?;
        pose = pose.then(first_pose);
        id = next.id;
        for seg in rest_segs {
            let sub_entry = self.entry(id)?;
            if !sub_entry.solid {
                let sub_placed = self.place(id)?;
                if let Some(sub_next) = sub_placed.child(seg) {
                    let sub_pose = sub_next.poses.first().ok_or_else(|| {
                        Wrong::new("exported part has no pose", "place the part first")
                    })?;
                    pose = pose.then(sub_pose);
                    id = sub_next.id;
                    continue;
                }
            }
            if let Some(face) = self.face(id, seg)? {
                let extrude = sub_entry.solid && sub_entry.of == "extrude";
                let mirror = extrude && !matches!(seg.as_str(), "start" | "end");
                return Ok(Some(Ok(Spot {
                    child,
                    id,
                    pose: pose.then(&face),
                    face: true,
                    hub: (seg == "side").then_some(pose),
                    mirror,
                })));
            }
        }
        Ok(Some(Err((id, pose))))
    }
}
