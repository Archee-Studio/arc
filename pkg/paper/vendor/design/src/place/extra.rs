use arc_solid::Pose;
use arc_syntax::{Name, Path};

use super::Placer;
use super::spot::Spot;
use crate::eval::{Found, Halt};
use crate::kind::{Raw, Sizes, build};
use crate::library::Of;
use crate::memo::cached_raws;
use crate::value::Value;

impl Placer<'_, '_> {
    pub(crate) fn raws(&self, id: usize) -> Found<Vec<Raw>> {
        let scope = self.engine.scope(id)?;
        let Of::Solid(kind) = scope.of else {
            return Ok(Vec::new());
        };
        let fields = self.sizes(id)?;
        let home = scope.home_file(self.engine);
        let mut raws = cached_raws(self.cache, kind.name, &fields, || {
            let built = build(kind, &Sizes { fields: &fields });
            self.engine.check(home, scope.span, built)
        })?;
        if let Some(refills) = self.refills.borrow().get(&id) {
            let cut = self.cuts(id)? == Some(true);
            let kept = raws.iter_mut().filter(|raw| !(cut && raw.hollow));
            for (raw, trims) in kept.zip(refills) {
                raw.trims.clone_from(trims);
            }
        }
        Ok(raws)
    }

    pub(crate) fn sizes(&self, id: usize) -> Found<Vec<(String, Value)>> {
        let scope = self.engine.scope(id)?;
        let Of::Solid(kind) = scope.of else {
            return Ok(Vec::new());
        };
        let mut fields = Vec::new();
        for slot in kind.slots {
            let name = Name {
                text: slot.name.to_owned(),
                span: scope.span,
            };
            let value = self.engine.get(id, &name, scope.home_file(self.engine))?;
            if slot.need || scope.given(slot.name).is_some() {
                fields.push((slot.name.to_owned(), value));
            }
        }
        Ok(fields)
    }

    pub(crate) fn cuts(&self, id: usize) -> Found<Option<bool>> {
        let scope = self.engine.scope(id)?;
        if let Of::Solid(_) = scope.of {
            let sizes = self.sizes(id)?;
            let cut = sizes.iter().find(|(name, _)| name == "cut");
            return Ok(Some(
                cut.and_then(|(_, value)| value.flag()).unwrap_or(false),
            ));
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
        file_idx: usize,
        part_idx: usize,
        name: &Name,
        mut pose: Pose,
    ) -> Found<Option<Result<Spot, (usize, Pose)>>> {
        let Some(part) = self.engine.library.part((file_idx, part_idx)) else {
            return Ok(None);
        };
        if part.exports.is_empty() {
            return Ok(None);
        }
        let pairs: Vec<(String, String)> = part
            .exports
            .iter()
            .map(|(a, p)| (a.text.clone(), p.text()))
            .collect();
        let Some(resolved) = crate::infer::ports::resolve_export_chain(&pairs, &name.text) else {
            return Ok(None);
        };
        let placed = self.place(id)?;
        let target_path = Path {
            names: resolved
                .split('.')
                .map(|s| Name {
                    text: s.to_owned(),
                    span: name.span,
                })
                .collect(),
            span: name.span,
        };
        let Some((first_seg, rest_segs)) = target_path.names.split_first() else {
            return Ok(None);
        };
        let Some(next) = placed.child(&first_seg.text) else {
            return Ok(None);
        };
        pose = pose.then(next.poses.first().ok_or(Halt)?);
        id = next.id;
        for seg in rest_segs {
            let sub_scope = self.engine.scope(id)?;
            if let Of::Part(..) = sub_scope.of {
                let sub_placed = self.place(id)?;
                if let Some(sub_next) = sub_placed.child(&seg.text) {
                    pose = pose.then(sub_next.poses.first().ok_or(Halt)?);
                    id = sub_next.id;
                    continue;
                }
            }
            if let Some(face) = self.face(id, &seg.text)? {
                let extrude = matches!(sub_scope.of, Of::Solid(kind) if kind.name == "extrude");
                let mirror = extrude && !matches!(seg.text.as_str(), "start" | "end");
                return Ok(Some(Ok(Spot {
                    child,
                    id,
                    pose: pose.then(&face),
                    face: true,
                    hub: (seg.text == "side").then_some(pose),
                    mirror,
                })));
            }
        }
        Ok(Some(Err((id, pose))))
    }

    pub(super) fn gear_mesh_distance(&self, mover_id: usize, host_id: usize) -> Found<Option<f64>> {
        let num = |node_id: usize, keys: &[&str]| -> Option<f64> {
            let scope = self.engine.scope(node_id).ok()?;
            for key in keys {
                let name = Name {
                    text: (*key).to_owned(),
                    span: scope.span,
                };
                if let Ok(val) = self.engine.peek(node_id, &name, scope.file)
                    && let Some(q) = val.number()
                {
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
            (Some(m), Some(z1), Some(z2)) => {
                Ok(crate::infer::mesh_center_distance(m, z1, z2, beta))
            }
            _ => Ok(None),
        }
    }
}
