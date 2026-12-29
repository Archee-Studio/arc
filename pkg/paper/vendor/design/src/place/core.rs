use arc_solid::Box3;

use super::Placer;
use super::spot::Spot;
use crate::eval::Found;
use crate::library::Of;

const NEAR: f64 = 0.01;

#[derive(Clone, Debug)]
pub(super) struct Core {
    path: String,
    pub(super) span: Box3,
}

impl Placer<'_, '_> {
    pub(super) fn core(&self, id: usize) -> Found<Vec<Core>> {
        let scope = self.engine.scope(id)?;
        let whole = |span: Option<Box3>| {
            let path = scope.path.clone();
            span.map(|span| Core { path, span }).into_iter().collect()
        };
        if matches!(scope.of, Of::Solid(_)) || self.cuts(id)? != Some(false) {
            return Ok(whole(self.bounds(id)?));
        }
        let placed = self.place(id)?;
        let mut first = None;
        let mut out = Vec::new();
        for child in &placed.children {
            if self.cuts(child.id)? != Some(false) {
                continue;
            }
            first = first.or(Some(child));
            let own = self.engine.scope(child.id)?;
            if let (Of::Solid(_), Some(span)) = (own.of, self.bounds(child.id)?) {
                out.extend(child.poses.iter().map(|pose| Core {
                    path: own.path.clone(),
                    span: span.moved(pose),
                }));
            }
        }
        if let (true, Some(first)) = (out.is_empty(), first) {
            let pose = first.poses.first().copied().unwrap_or_default();
            out = self.core(first.id)?;
            for core in &mut out {
                core.span = core.span.moved(&pose);
            }
        }
        Ok(out)
    }

    pub(super) fn basis(&self, spot: &Spot, side: &str) -> Found<Option<String>> {
        let scope = self.engine.scope(spot.id)?;
        let bought = self.engine.source(scope.file).name.starts_with("std/");
        if spot.face || bought || matches!(scope.of, Of::Solid(_)) {
            return Ok(None);
        }
        let end = side == "end";
        let station = |span: &Box3| if end { -span.high.x } else { span.low.x };
        let core = self.core(spot.id)?;
        let Some(first) = core.first() else {
            return Ok(None);
        };
        let least = |a: &&Core, b: &&Core| station(&a.span).total_cmp(&station(&b.span));
        let used = core.iter().min_by(least).unwrap_or(first);
        let at = station(&used.span);
        let say = |other: &str, size: f64, way: &str| {
            let size = crate::value::Quantity::length(size);
            format!(
                "placed by the {side} of {}; {other} {way} {size}",
                used.path
            )
        };
        let inner = station(&first.span) - at;
        if inner > NEAR && !end {
            return Ok(Some(say(&first.path, inner, "starts further in by")));
        }
        let wide = self.bounds(spot.id)?;
        let outer = at - wide.as_ref().map_or(at, station);
        Ok((outer > NEAR).then(|| say("something it carries", outer, "sticks out by")))
    }
}

pub(super) fn joined(core: &[Core]) -> Option<Box3> {
    let boxes = core.iter().map(|core| core.span);
    boxes.reduce(|a, b| a.joined(&b))
}
