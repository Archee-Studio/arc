use acadrust::CadDocument;
use acadrust::entities::Viewport;
use acadrust::types::{Handle, Transform, Vector3};
use arc_cad::{P2, Plot};

use super::{Laid, inked, laid, looking};
use crate::ring::Area;

const EDGE: f64 = 15.0;
const LEAST: f64 = 60.0;
const MOST: f64 = 260.0;

#[derive(Debug)]
pub struct CloseUp {
    pub plot: Plot,
    pub low: P2,
    pub high: P2,
}

fn put(area: Area, go: &Transform) -> Option<Area> {
    let corners = [
        (area.low.x, area.low.y),
        (area.high.x, area.low.y),
        (area.high.x, area.high.y),
        (area.low.x, area.high.y),
    ];
    Area::around(corners.map(|(x, y)| {
        let at = go.apply(Vector3::new(x, y, 0.0));
        P2::new(at.x, at.y)
    }))
}

fn window(port: &Viewport, go: &Transform) -> Option<Area> {
    let (x, y) = (port.width / 2.0, port.height / 2.0);
    let own = Area {
        low: P2::new(port.center.x - x, port.center.y - y),
        high: P2::new(port.center.x + x, port.center.y + y),
    };
    put(own, go)
}

fn found(doc: &CadDocument, own: &Laid, handles: &[Handle]) -> Result<Option<Area>, String> {
    let of = |all: &[Handle]| -> Vec<Handle> {
        let held = all.iter().filter(|handle| handles.contains(handle));
        held.copied().collect()
    };
    let go = own.place.go();
    let on_page = inked(doc, &of(&own.page.handles))?.and_then(|area| put(area, &go));
    let ports = super::ports(doc, &own.page);
    let in_model = if ports.is_empty() {
        None
    } else {
        inked(doc, &of(&own.model))?.and_then(|area| {
            ports.iter().find_map(|port| {
                let area = put(area, &looking(port).then(&go))?;
                window(port, &go)
                    .is_some_and(|window| window.holds(area.middle()))
                    .then_some(area)
            })
        })
    };
    Ok([on_page, in_model]
        .into_iter()
        .flatten()
        .reduce(Area::joined))
}

fn room(area: Area) -> Option<(P2, P2)> {
    let wide = (area.wide() + 2.0 * EDGE).max(LEAST);
    let high = (area.high() + 2.0 * EDGE).max(LEAST);
    let at = area.middle();
    (wide <= MOST && high <= MOST).then(|| {
        (
            P2::new(at.x - wide / 2.0, at.y - high / 2.0),
            P2::new(at.x + wide / 2.0, at.y + high / 2.0),
        )
    })
}

pub fn close_up(
    doc: &CadDocument,
    about: Option<&str>,
    names: &[String],
) -> Result<Option<CloseUp>, String> {
    let handles: Vec<Handle> = names
        .iter()
        .filter_map(|name| u64::from_str_radix(name, 16).ok())
        .map(Handle::new)
        .collect();
    let Some(own) = laid(doc, about)? else {
        return Ok(None);
    };
    let around = found(doc, &own, &handles)?.and_then(room);
    Ok(around.map(|(low, high)| CloseUp {
        plot: own.plotted.plot,
        low,
        high,
    }))
}
