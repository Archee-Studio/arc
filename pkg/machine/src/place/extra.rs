use super::helpers::{mesh_center_distance, resolve_export_chain};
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

    pub(super) fn gear_mesh_distance(&self, mover_id: usize, host_id: usize) -> Found<Option<f64>> {
        let num = |node_id: usize, keys: &[&str]| -> Option<f64> {
            let entry = self.store.get(node_id)?;
            for key in keys {
                if let Some(q) = entry.fact(key).and_then(Value::number) {
                    return Some(q.base);
                }
            }
            None
        };
        let m = num(mover_id, &["module", "m"]).or_else(|| num(host_id, &["module", "m"]));
        let z1 = num(mover_id, &["z", "teeth"]);
        let z2 = num(host_id, &["z", "teeth"]);
        let beta = num(mover_id, &["beta", "helix_angle"])
            .or_else(|| num(host_id, &["beta", "helix_angle"]))
            .unwrap_or(0.0);
        match (m, z1, z2) {
            (Some(m), Some(z1), Some(z2)) => Ok(mesh_center_distance(m, z1, z2, beta)),
            _ => Ok(None),
        }
    }
}
