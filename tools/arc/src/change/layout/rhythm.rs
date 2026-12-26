use std::collections::{BTreeMap, BTreeSet};

use acadrust::entities::{EntityType, Line};
use acadrust::{CadDocument, Handle};
use arc_drawing::Space;
use arc_geom::sheet::ops::{Act, SheetOp};

const FITS: f64 = 0.999;
const LEAST: f64 = 3.0 / 11.0;
const NEAR: f64 = 1e-4;

pub(in crate::change) struct Rhythm {
    held: BTreeMap<Handle, f64>,
    known: BTreeSet<Handle>,
}

impl Rhythm {
    pub(in crate::change) fn of(
        doc: &CadDocument,
        op: &SheetOp,
        names: &BTreeMap<String, String>,
        space: Option<&Space>,
    ) -> Option<Self> {
        let paced = doc.header.paper_space_linetype_scaling && space.is_some_and(|own| !own.model);
        if paced || !matches!(op.act, Act::Replace(_) | Act::Scale(_)) {
            return None;
        }
        let held: BTreeMap<Handle, f64> = op
            .handles
            .iter()
            .filter_map(|name| handle(names.get(name).unwrap_or(name)))
            .filter_map(|own| {
                let line = line(doc, own)?;
                let period = period(doc, line)?;
                let scale = line.common.linetype_scale;
                let due = fit(line.start.distance(&line.end), period);
                ((scale - due).abs() <= NEAR * due).then_some((own, scale))
            })
            .collect();
        (!held.is_empty()).then(|| Self {
            held,
            known: names.values().filter_map(|own| handle(own)).collect(),
        })
    }

    pub(in crate::change) fn keep(self, doc: &mut CadDocument, names: &BTreeMap<String, String>) {
        let made = names
            .values()
            .filter_map(|own| handle(own))
            .filter(|own| !self.known.contains(own));
        let all: BTreeSet<Handle> = self.held.keys().copied().chain(made).collect();
        for own in all {
            let Some(line) = line(doc, own) else {
                continue;
            };
            let scale = line.common.linetype_scale;
            let ours = self.held.get(&own).map_or_else(
                || self.held.values().any(|held| same(*held, scale)),
                |held| same(*held, scale),
            );
            let Some(period) = period(doc, line).filter(|_| ours) else {
                continue;
            };
            let due = fit(line.start.distance(&line.end), period);
            if !same(due, scale)
                && let Some(entity) = doc.get_entity_mut(own)
            {
                entity.common_mut().linetype_scale = due;
                entity.common_mut().raw_record = None;
            }
        }
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

fn handle(name: &str) -> Option<Handle> {
    u64::from_str_radix(name, 16).ok().map(Handle::new)
}

fn line(doc: &CadDocument, handle: Handle) -> Option<&Line> {
    match doc.get_entity(handle)? {
        EntityType::Line(own) => Some(own),
        _ => None,
    }
}

fn fit(length: f64, period: f64) -> f64 {
    if (LEAST * period..period).contains(&length) {
        FITS * length / period
    } else {
        1.0
    }
}

fn period(doc: &CadDocument, line: &Line) -> Option<f64> {
    let own = line.common.linetype.trim();
    let name = if own.is_empty() || own.eq_ignore_ascii_case("BYLAYER") {
        &doc.layers.get(&line.common.layer)?.line_type
    } else {
        own
    };
    let parts = &doc.line_types.get(name)?.elements;
    let chain = parts.len() == 4 && parts.iter().all(|part| part.length.abs() > 0.0);
    let whole = parts.iter().map(|part| part.length.abs()).sum::<f64>() * doc.header.linetype_scale;
    (chain && whole.is_finite() && whole > 0.0).then_some(whole)
}
